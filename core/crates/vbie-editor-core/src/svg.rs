//! SVG import (Call 13): a `usvg` tree becomes one nested `create` of Groups and Shapes
//! with explicit ids, depth-first from `first_id`. Structure and geometry live here; fills,
//! strokes and gradients in `svg_paint.rs`.

use crate::EditError;
use crate::command::{Command, Key, NewObject};
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use usvg::tiny_skia_path::{self, PathSegment, Point};
use usvg::{ClipPath, FillRule, Group, ImageHrefResolver, Node, Options, Path, Transform, Tree};
use vbie_format::MAX_OBJECTS;

/// Baked anchors per import, as the runtime's points-per-artboard limit.
const MAX_POINTS: usize = 2_000_000;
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

/// A path in root space: the anchors' AABB center and its subpaths with ≥ 2 vertices.
pub(crate) struct Baked {
    pub center: [f64; 2],
    pub ts: Transform,
    subs: Vec<Sub>,
}

struct Sub {
    closed: bool,
    verts: Vec<V>,
}

/// An anchor and its absolute handle points (equal to the anchor when straight).
struct V {
    at: [f64; 2],
    inh: [f64; 2],
    out: [f64; 2],
}

impl V {
    fn at(p: [f64; 2]) -> V {
        V {
            at: p,
            inh: p,
            out: p,
        }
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
        } else if self.made.saturating_add(n) > MAX_OBJECTS {
            self.over.get_or_insert("too many objects");
        }
        if self.over.is_some() {
            return None;
        }
        bake(data, ts)
    }
}

fn bake(data: &tiny_skia_path::Path, ts: Transform) -> Option<Baked> {
    let pt = |p: Point| map(ts, p.x, p.y);
    let mut subs: Vec<Sub> = Vec::new();
    for seg in data.segments() {
        if let PathSegment::MoveTo(p) = seg {
            let verts = vec![V::at(pt(p))];
            subs.push(Sub {
                closed: false,
                verts,
            });
            continue;
        }
        match (seg, subs.last_mut().filter(|s| !s.closed)) {
            (PathSegment::LineTo(p), Some(s)) => s.verts.push(V::at(pt(p))),
            (PathSegment::QuadTo(c, p), Some(s)) => {
                // Raised to a cubic: c1 = p0 + 2/3(c − p0), c2 = p + 2/3(c − p).
                let (c, p) = (pt(c), pt(p));
                let lerp = |a: [f64; 2]| {
                    [
                        a[0] + (c[0] - a[0]) * 2.0 / 3.0,
                        a[1] + (c[1] - a[1]) * 2.0 / 3.0,
                    ]
                };
                cubic(s, lerp(s.verts.last()?.at), lerp(p), p);
            }
            (PathSegment::CubicTo(c1, c2, p), Some(s)) => cubic(s, pt(c1), pt(c2), pt(p)),
            (PathSegment::Close, Some(s)) => {
                s.closed = true;
                let same = |a: [f64; 2], b: [f64; 2]| a.map(round) == b.map(round);
                if s.verts.len() > 1 && same(s.verts[0].at, s.verts[s.verts.len() - 1].at) {
                    let last = s.verts.pop()?;
                    s.verts[0].inh = last.inh;
                }
            }
            _ => {}
        }
    }
    subs.retain(|s| s.verts.len() >= 2);
    let anchors = || subs.iter().flat_map(|s| &s.verts).map(|v| v.at);
    let all = || {
        subs.iter()
            .flat_map(|s| &s.verts)
            .flat_map(|v| [v.at, v.inh, v.out])
    };
    // Documents store f32: anything beyond its range counts as not finite.
    if subs.is_empty() || !all().flatten().all(|v| (v as f32).is_finite()) {
        return None;
    }
    let fold = |i: usize, f: fn(f64, f64) -> f64| anchors().map(|a| a[i]).reduce(f);
    let mid = |i| Some(round((fold(i, f64::min)? + fold(i, f64::max)?) / 2.0));
    let center = [mid(0)?, mid(1)?];
    let fits = |v: &V| finite(v.at, center) && finite(v.inh, v.at) && finite(v.out, v.at);
    if !subs.iter().flat_map(|s| &s.verts).all(fits) {
        return None;
    }
    Some(Baked { center, ts, subs })
}

fn cubic(s: &mut Sub, c1: [f64; 2], c2: [f64; 2], p: [f64; 2]) {
    if let Some(last) = s.verts.last_mut() {
        last.out = c1;
    }
    s.verts.push(V {
        at: p,
        inh: c2,
        out: p,
    });
}

/// `p − c` fits f32 (documents store f32): vertices relative to the center, handles to
/// their anchor, gradient points to the center.
pub(crate) fn finite(p: [f64; 2], c: [f64; 2]) -> bool {
    ((p[0] - c[0]) as f32).is_finite() && ((p[1] - c[1]) as f32).is_finite()
}

/// `ts` applied to `(x, y)`, in f64.
pub(crate) fn map(ts: Transform, x: f32, y: f32) -> [f64; 2] {
    let [a, b, c, d, e, f] = [ts.sx, ts.ky, ts.kx, ts.sy, ts.tx, ts.ty].map(f64::from);
    let (x, y) = (f64::from(x), f64::from(y));
    [a * x + c * y + e, b * x + d * y + f]
}

/// `√|det|`: how lengths (stroke widths, dashes, radii) scale under `ts`.
pub(crate) fn scale(ts: Transform) -> f64 {
    let [a, b, c, d] = [ts.sx, ts.ky, ts.kx, ts.sy].map(f64::from);
    (a * d - b * c).abs().sqrt()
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
