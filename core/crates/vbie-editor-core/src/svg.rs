//! SVG import (Call 13): a `usvg` tree becomes one nested `create` of Groups and Shapes
//! with explicit ids, depth-first from `first_id`. Structure and geometry live here; fills,
//! strokes and gradients in `svg_paint.rs`.

use crate::EditError;
use crate::command::{Command, Key, NewObject};
use crate::svg_bake::{Baked, Sub, V, bake};
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use usvg::tiny_skia_path::{self, PathSegment};
use usvg::{ClipPath, FillRule, Group, ImageHrefResolver, Node, Options, Path, Transform, Tree};
use vbie_format::MAX_OBJECTS;

/// Baked anchors per import, as the runtime's points-per-artboard limit.
const MAX_POINTS: usize = 2_000_000;
/// Dashes and gradient stops the runtime draws at most (its `MAX_DASHES`); a longer dash
/// array is skipped, more `<stop>` tags fail the import before parsing.
pub(crate) const MAX_DASHES: usize = 10_000;
const MAX_STOPS: u32 = 10_000;
/// Deeper SVGs overflow usvg's recursive converter on small (1 MiB) stacks.
const MAX_DEPTH: u32 = 128;

/// What an import made and skipped. `skipped` holds only non-zero counts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportReport {
    pub width: f32,
    pub height: f32,
    pub paths: u32,
    pub skipped: BTreeMap<&'static str, u32>,
}

/// One `create` command: a Group named `name` under `parent` holding the SVG's content,
/// at `at` (written only when non-zero). Reads no files and decodes no images.
pub fn svg_commands(
    svg: &str,
    name: &str,
    first_id: u32,
    parent: u32,
    at: [f32; 2],
) -> Result<(Vec<Command>, ImportReport), EditError> {
    if count_tags(svg, "<stop") > MAX_STOPS {
        return Err(EditError::BadSvg("too many gradient stops".into()));
    }
    let opt = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        max_depth: MAX_DEPTH,
        ..Options::default()
    };
    let tree = Tree::from_str(svg, &opt).map_err(|e| EditError::BadSvg(e.to_string()))?;
    let mut im = Import {
        next: first_id,
        made: 0,
        points: 0,
        over: None,
        report: ImportReport {
            width: tree.size().width(),
            height: tree.size().height(),
            paths: 0,
            skipped: BTreeMap::new(),
        },
    };
    // usvg without the text feature and without resolvers drops both silently.
    for (tag, key) in [("<image", "image"), ("<text", "text")] {
        im.skip_n(key, count_tags(svg, tag));
    }
    let id = im.id();
    let mut props = Map::new();
    props.insert("name".into(), json!(name));
    for (key, v) in [("x", at[0]), ("y", at[1])] {
        if v != 0.0 {
            props.insert(key.into(), num(f64::from(v)));
        }
    }
    let children = im.nodes(tree.root());
    if let Some(why) = im.over {
        return Err(EditError::BadSvg(why.into()));
    }
    let mut root = obj("Group", id, props, children);
    root.parent_id = Some(parent);
    let create = Command::Create {
        object: root,
        index: None,
    };
    Ok((vec![create], im.report))
}

/// Occurrences of `tag` followed by whitespace, `>` or `/` anywhere in the text, including
/// inside `<defs>`, comments and CDATA (an estimate of what usvg dropped).
fn count_tags(svg: &str, tag: &str) -> u32 {
    let n = svg
        .match_indices(tag)
        .filter(|(i, _)| {
            svg[i + tag.len()..].starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/')
        })
        .count();
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Id allocation in creation order (= depth-first file order) and the running report.
pub(crate) struct Import {
    next: u32,
    /// Objects and baked anchors so far; `over` is set once a budget is exceeded, which
    /// stops the walk and fails the import.
    made: usize,
    points: usize,
    over: Option<&'static str>,
    report: ImportReport,
}

impl Import {
    pub(crate) fn id(&mut self) -> u32 {
        self.made += 1;
        let id = self.next;
        self.next = self.next.saturating_add(1);
        id
    }

    pub(crate) fn skip(&mut self, key: &'static str) {
        self.skip_n(key, 1);
    }

    fn skip_n(&mut self, key: &'static str, n: u32) {
        if n > 0 {
            let count = self.report.skipped.entry(key).or_default();
            *count = count.saturating_add(n);
        }
    }

    fn nodes(&mut self, g: &Group) -> Vec<NewObject> {
        let mut out = Vec::new();
        for n in g.children() {
            if self.made > MAX_OBJECTS {
                self.over.get_or_insert("too many objects");
            }
            if self.over.is_some() {
                break;
            }
            match n {
                Node::Group(g) => out.push(self.group(g)),
                Node::Path(p) if p.is_visible() => {
                    let Some(b) = self.bake(p.data(), p.abs_transform()) else {
                        continue;
                    };
                    self.report.paths = self.report.paths.saturating_add(1);
                    let name = if p.id().is_empty() { "Vector" } else { p.id() };
                    out.push(self.shape(name, &b, Some(p)));
                }
                _ => {} // hidden paths; images and text are counted from the source
            }
        }
        out
    }

    /// Identity transform: the paths below are baked in root space.
    fn group(&mut self, g: &Group) -> NewObject {
        let id = self.id();
        let mut props = Map::new();
        if !g.id().is_empty() {
            props.insert("name".into(), json!(g.id()));
        }
        let opacity = g.opacity().get();
        if opacity < 1.0 {
            props.insert("opacity".into(), num(f64::from(opacity)));
        }
        if g.mask().is_some() {
            self.skip("mask");
        }
        if !g.filters().is_empty() {
            self.skip("filter");
        }
        let mut children = match g.clip_path() {
            Some(c) => self.clip(g, c),
            None => Vec::new(),
        };
        children.extend(self.nodes(g));
        obj("Group", id, props, children)
    }

    /// A clip whose root is exactly one Path: a paintless Shape `Clip` plus a ClipPath on it.
    fn clip(&mut self, g: &Group, c: &ClipPath) -> Vec<NewObject> {
        let baked = match c.root().children() {
            [Node::Path(p)] if c.clip_path().is_none() => {
                let ts = g.abs_transform().pre_concat(c.transform());
                self.bake(p.data(), ts.pre_concat(p.abs_transform()))
                    .map(|b| (b, p))
            }
            _ => None,
        };
        let Some((b, p)) = baked else {
            if self.over.is_none() {
                self.skip("clipPath");
            }
            return Vec::new();
        };
        let shape = self.shape("Clip", &b, None);
        let source = shape.id.unwrap_or_default();
        let mut props = Map::new();
        props.insert("sourceId".into(), json!(source));
        if p.fill().is_some_and(|f| f.rule() == FillRule::EvenOdd) {
            props.insert("fillRule".into(), json!("evenodd"));
        }
        let clip = obj("ClipPath", self.id(), props, Vec::new());
        vec![shape, clip]
    }

    /// A Shape at the center of `b`'s anchors, one PointsPath per subpath, then the paints of
    /// `paint` (none for a clip source).
    fn shape(&mut self, name: &str, b: &Baked, paint: Option<&Path>) -> NewObject {
        let id = self.id();
        let mut children: Vec<NewObject> =
            b.subs.iter().map(|s| self.points(s, b.center)).collect();
        if let Some(p) = paint {
            children.extend(self.paints(p, b));
        }
        let mut props = Map::new();
        props.insert("name".into(), json!(name));
        props.insert("x".into(), num(b.center[0]));
        props.insert("y".into(), num(b.center[1]));
        obj("Shape", id, props, children)
    }

    fn points(&mut self, s: &Sub, c: [f64; 2]) -> NewObject {
        let id = self.id();
        let vertices = s.verts.iter().map(|v| self.vertex(v, c)).collect();
        let mut props = Map::new();
        if s.closed {
            props.insert("closed".into(), json!(true));
        }
        obj("PointsPath", id, props, vertices)
    }

    fn vertex(&mut self, v: &V, c: [f64; 2]) -> NewObject {
        let mut props = Map::new();
        props.insert("x".into(), num(v.at[0] - c[0]));
        props.insert("y".into(), num(v.at[1] - c[1]));
        let handles = [
            ("inX", v.inh[0] - v.at[0]),
            ("inY", v.inh[1] - v.at[1]),
            ("outX", v.out[0] - v.at[0]),
            ("outY", v.out[1] - v.at[1]),
        ]
        .map(|(k, d)| (k, round(d)));
        if handles.iter().any(|(_, d)| *d != 0.0) {
            props.insert("vertexKind".into(), json!("cubic"));
            for (k, d) in handles.into_iter().filter(|(_, d)| *d != 0.0) {
                props.insert(k.into(), json!(d));
            }
        }
        obj("Vertex", self.id(), props, Vec::new())
    }
}

impl Import {
    /// `None` when nothing drawable is left, a coordinate (also relative to the center) is
    /// not finite as f32, or the anchors would exceed `MAX_POINTS` or, as Vertices, `MAX_OBJECTS`
    /// (then `over` is set).
    fn bake(&mut self, data: &tiny_skia_path::Path, ts: Transform) -> Option<Baked> {
        let n = data.segments().filter(|s| *s != PathSegment::Close).count();
        self.points = self.points.saturating_add(n);
        if self.points > MAX_POINTS {
            self.over.get_or_insert("too many points");
        }
        (self.over.is_none() && self.fits(n)).then(|| bake(data, ts))?
    }

    /// Whether `n` more objects stay within `MAX_OBJECTS`; else `over` is set. Checked
    /// before creating vertices, dash segments and gradient stops.
    pub(crate) fn fits(&mut self, n: usize) -> bool {
        if self.made.saturating_add(n) > MAX_OBJECTS {
            self.over.get_or_insert("too many objects");
        }
        self.over.is_none()
    }
}

/// Rounded to 1/1000 (and `-0` to `0`), so goldens are stable.
pub(crate) fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}

pub(crate) fn num(v: f64) -> Json {
    json!(round(v))
}

pub(crate) fn obj(
    type_name: &str,
    id: u32,
    props: Map<String, Json>,
    children: Vec<NewObject>,
) -> NewObject {
    NewObject {
        type_name: Key::Name(type_name.into()),
        id: Some(id),
        parent_id: None,
        props,
        children,
    }
}
