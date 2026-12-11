//! Read-only queries: tree, artboard, props, copy, and geometry (bounds, hitTest, inRect)
//! on the preview; `shape`, `path` and `snapTargets` are in `inspect.rs`.

use crate::command::existing;
use crate::doc::float_or_default as float;
use crate::geom::{contains, distance, flatten, path_aabb};
use crate::preview::Preview;
use crate::props::props_of;
use crate::{EditDocument, EditError};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::collections::{HashMap, HashSet};
use vbie_draw::{FillRule, Mat2D};
use vbie_format::{Object, Value, value_to_json};
use vbie_runtime::NodeView;
use vbie_schema::{DefaultValue, PropDef, prop_def, props, type_def, types};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "query", rename_all = "camelCase", deny_unknown_fields)]
pub enum Query {
    Tree,
    Artboard,
    // Geometry and props queries take an optional pose: `animation` (an Animation id)
    // and `time`, ignored without `animation` (Call 1).
    Props {
        ids: Vec<u32>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    Bounds {
        ids: Vec<u32>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    HitTest {
        x: f32,
        y: f32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
        #[serde(default)]
        tolerance: f32,
    },
    InRect {
        rect: [f32; 4],
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// The clip of the nodes, in artboard space (Call 9); see `clip.rs`.
    Copy {
        ids: Vec<u32>,
    },
    /// A Shape's geometry, paints and effects (Call 11).
    Shape {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// A Shape's world matrix and PointsPaths.
    Path {
        id: u32,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
    /// The artboard rect, then the AABB of each top-level node not in or above `exclude`.
    SnapTargets {
        exclude: Vec<u32>,
        #[serde(default)]
        animation: Option<u32>,
        #[serde(default)]
        time: f32,
    },
}

impl Query {
    /// The pose the query asks for (Call 1); the base pose for the others (`copy` too).
    fn pose(&self) -> (Option<u32>, f32) {
        match *self {
            Query::Props {
                animation, time, ..
            }
            | Query::Bounds {
                animation, time, ..
            }
            | Query::HitTest {
                animation, time, ..
            }
            | Query::InRect {
                animation, time, ..
            }
            | Query::Shape {
                animation, time, ..
            }
            | Query::Path {
                animation, time, ..
            }
            | Query::SnapTargets {
                animation, time, ..
            } => (animation, time),
            _ => (None, 0.0),
        }
    }
}

pub fn parse_query(json: &str) -> Result<Query, EditError> {
    serde_json::from_str(json).map_err(|e| EditError::BadQuery(e.to_string()))
}

/// Same cap as the runtime's scene builder: deeper nodes are never drawn.
pub(crate) const MAX_DEPTH: usize = 256;

pub(crate) fn run(
    doc: &EditDocument,
    preview: &mut Preview,
    q: &Query,
    clip_source: &str,
) -> Result<Json, EditError> {
    let d = doc.document();
    let (animation, time) = q.pose();
    let pose = preview.pose(doc, animation, time)?;
    Ok(match q {
        Query::Tree => first_artboard(doc).map_or(Json::Null, |b| tree(&children(doc), b, 0)),
        Query::Artboard => first_artboard(doc).map_or(Json::Null, |b| {
            json!({"id": b.id(), "name": name(b), "width": float(b, props::WIDTH),
                "height": float(b, props::HEIGHT)})
        }),
        Query::Props { ids, .. } => {
            let inst = animation.and_then(|_| preview.instance(d, pose));
            props_of(doc, ids, animation, inst.as_deref())?
        }
        Query::Bounds { ids, .. } => {
            for &id in ids {
                existing(doc, id)?;
            }
            let set: HashSet<u32> = ids.iter().copied().collect();
            preview.instance(d, pose).map_or(Json::Null, |inst| {
                bounds(doc, &inst.nodes(), &set, (ids.len() == 1).then(|| ids[0]))
            })
        }
        Query::HitTest {
            x, y, tolerance, ..
        } => {
            let [_, _, w, h] = first_artboard(doc).map_or([0.0; 4], board_box);
            let inside = (0.0..=w).contains(x) && (0.0..=h).contains(y);
            match preview.instance(d, pose) {
                Some(inst) if inside => {
                    hit(doc, &inst.nodes(), [*x, *y], *tolerance).map_or(Json::Null, |c| json!(c))
                }
                _ => Json::Null,
            }
        }
        Query::InRect { rect, .. } => {
            let board = first_artboard(doc);
            match (board, preview.instance(d, pose)) {
                (Some(b), Some(inst)) => json!(in_rect(doc, &inst.nodes(), b, *rect)),
                _ => json!([]),
            }
        }
        Query::Shape { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            // Floats and colors are reported posed only at an animation's pose.
            let posed = inst.filter(|_| animation.is_some());
            crate::inspect::shape(doc, &nodes, *id, posed)?
        }
        Query::Path { id, .. } => {
            let inst = preview.instance(d, pose).map(|i| &*i);
            let nodes = inst.map(|i| i.nodes()).unwrap_or_default();
            let posed = inst.filter(|_| animation.is_some());
            crate::inspect::path(doc, &nodes, *id, posed)?
        }
        Query::SnapTargets { exclude, .. } => {
            let nodes = preview.instance(d, pose).map(|i| i.nodes());
            crate::inspect::snap_targets(doc, &nodes.unwrap_or_default(), exclude)
        }
        Query::Copy { ids } => {
            let nodes = preview.instance(d, pose).map(|i| i.nodes());
            let objects = crate::clip::copy(doc, &nodes.unwrap_or_default(), ids, true)?;
            json!({"vbie": "nodes", "version": 1, "source": clip_source, "objects": objects})
        }
    })
}

pub(crate) fn first_artboard(doc: &EditDocument) -> Option<&Object> {
    let objects = &doc.document().objects;
    objects.iter().find(|o| o.type_key == types::ARTBOARD)
}

/// `[0, 0, width, height]`.
pub(crate) fn board_box(b: &Object) -> Box4 {
    [0.0, 0.0, float(b, props::WIDTH), float(b, props::HEIGHT)]
}

fn is_node(o: &Object) -> bool {
    matches!(o.type_key, types::GROUP | types::SHAPE | types::IMAGE)
}

fn name(o: &Object) -> &str {
    match o.get(props::NAME) {
        Some(Value::String(s)) => s,
        _ => "",
    }
}

/// Node children per parent id, in file order.
fn children(doc: &EditDocument) -> HashMap<u32, Vec<&Object>> {
    let mut map: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in doc.document().objects.iter().filter(|o| is_node(o)) {
        if let Some(p) = o.parent_id() {
            map.entry(p).or_default().push(o);
        }
    }
    map
}

fn tree(kids: &HashMap<u32, Vec<&Object>>, o: &Object, depth: usize) -> Json {
    let children: Vec<Json> = match kids.get(&o.id()) {
        Some(list) if depth < MAX_DEPTH => list.iter().map(|c| tree(kids, c, depth + 1)).collect(),
        _ => Vec::new(),
    };
    let type_name = type_def(o.type_key).map_or("", |t| t.name);
    json!({"id": o.id(), "type": type_name, "name": name(o), "children": children})
}

fn default_value(def: &PropDef) -> Option<Value> {
    Some(match def.default {
        DefaultValue::None => return None,
        DefaultValue::Uint(n) => Value::Uint(n),
        DefaultValue::Float(v) => Value::Float(v),
        DefaultValue::Color(c) => Value::Color(c),
        DefaultValue::String(s) => Value::String(s.to_owned()),
        DefaultValue::Bool(b) => Value::Bool(b),
        DefaultValue::Enum(n) => Value::Enum(n),
    })
}

pub(crate) fn to_json(def: &PropDef, v: &Value) -> Json {
    serde_json::from_str(&value_to_json(def, v)).unwrap_or_default()
}

/// `o`'s value for `key` as `props` reports it: stored, else the registry default, else null.
pub(crate) fn value_json(o: &Object, key: u16) -> Json {
    let Some(def) = prop_def(key) else {
        return Json::Null;
    };
    o.get(key)
        .cloned()
        .or_else(|| default_value(def))
        .map_or(Json::Null, |v| to_json(def, &v))
}

/// `[leaf, …, top-level]` up to (excluding) the artboard.
pub(crate) fn chain(doc: &EditDocument, id: u32) -> Vec<u32> {
    let up = doc.ancestors(id).take_while(|o| is_node(o)).take(MAX_DEPTH);
    std::iter::once(id).chain(up.map(Object::id)).collect()
}

/// `[x0, y0, x1, y1]`.
pub(crate) type Box4 = [f32; 4];

fn union(a: Option<Box4>, b: Box4) -> Box4 {
    a.map_or(b, |a| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

/// The `bounds` of some nodes: `aabb` in artboard space, and the obb as `local`, a box in
/// `frame` space. `frame` is the single node's world matrix (else identity, `local` = `aabb`).
pub(crate) struct Measure {
    pub aabb: Box4,
    pub frame: Mat2D,
    pub local: Box4,
}

impl Measure {
    /// `frame` applied to `(x, y)`.
    pub(crate) fn at(&self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d, tx, ty] = self.frame.0;
        [a * x + c * y + tx, b * x + d * y + ty]
    }

    /// The obb's width and height in artboard units.
    pub(crate) fn size(&self) -> [f32; 2] {
        let [a, b, c, d, ..] = self.frame.0;
        let [x0, y0, x1, y1] = self.local;
        [(x1 - x0) * a.hypot(b), (y1 - y0) * c.hypot(d)]
    }
}

/// `None` when nothing under `ids` has geometry.
pub(crate) fn measure(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &HashSet<u32>,
    single: Option<u32>,
) -> Option<Measure> {
    let under: Vec<&NodeView> = nodes
        .iter()
        .filter(|n| chain(doc, n.id).iter().any(|c| ids.contains(c)))
        .collect();
    let union_in = |frame: Mat2D| -> Option<Option<Box4>> {
        let mut acc = None;
        for n in &under {
            if let Some(g) = &n.geometry {
                let m = frame.relative(n.world)?;
                acc = path_aabb(g, m).map(|b| union(acc, b)).or(acc);
            }
        }
        Some(acc)
    };
    let aabb = union_in(Mat2D::IDENTITY)??;
    let frame = single
        .and_then(|id| under.iter().find(|n| n.id == id))
        .map(|n| n.world);
    let local = frame.and_then(|f| Some((f, union_in(f)??)));
    let (frame, local) = local.unwrap_or((Mat2D::IDENTITY, aabb));
    Some(Measure { aabb, frame, local })
}

/// `rotation` is the angle of `corners[1] − corners[0]`; the box may be mirrored or skewed,
/// so consumers take the axes from the corners, not from `rotation`.
fn bounds(doc: &EditDocument, nodes: &[NodeView], ids: &HashSet<u32>, single: Option<u32>) -> Json {
    let Some(m) = measure(doc, nodes, ids, single) else {
        return Json::Null;
    };
    let ([x0, y0, x1, y1], [a, b, ..]) = (m.local, m.frame.0);
    let ([width, height], aabb) = (m.size(), m.aabb);
    json!({
        "aabb": [aabb[0], aabb[1], aabb[2] - aabb[0], aabb[3] - aabb[1]],
        "obb": {
            "corners": [m.at(x0, y0), m.at(x1, y0), m.at(x1, y1), m.at(x0, y1)],
            "width": width,
            "height": height,
            "rotation": b.atan2(a),
        }
    })
}

/// Topmost node under `p`: inside its first Fill (Image: its rect), or within half its
/// stroke (in artboard units) plus `tolerance` of its outline.
fn hit(doc: &EditDocument, nodes: &[NodeView], p: [f32; 2], tolerance: f32) -> Option<Vec<u32>> {
    let found = nodes.iter().rev().find(|n| {
        let Some(g) = &n.geometry else { return false };
        let polys = flatten(g, n.world);
        let image = doc.get(n.id).is_some_and(|o| o.type_key == types::IMAGE);
        let rule = n.fill.or(image.then_some(FillRule::NonZero));
        let [a, b, c, d, ..] = n.world.0;
        let reach = n.stroke / 2.0 * (a * d - b * c).abs().sqrt() + tolerance;
        rule.is_some_and(|r| contains(&polys, p, r)) || distance(&polys, p) <= reach
    })?;
    Some(chain(doc, found.id))
}

/// The artboard-space AABB of each top-level node that has geometry.
pub(crate) fn top_boxes(doc: &EditDocument, nodes: &[NodeView]) -> HashMap<u32, Box4> {
    let mut boxes: HashMap<u32, Box4> = HashMap::new();
    for n in nodes {
        let (Some(g), Some(&root)) = (&n.geometry, chain(doc, n.id).last()) else {
            continue;
        };
        if let Some(b) = path_aabb(g, n.world) {
            let prev = boxes.get(&root).copied();
            boxes.insert(root, union(prev, b));
        }
    }
    boxes
}

/// Top-level nodes whose box, clipped to the artboard, touches the rect. A box that only touches the artboard's
/// edge from outside is clipped away; a flat box (a line) inside it is kept.
fn in_rect(doc: &EditDocument, nodes: &[NodeView], board: &Object, [x, y, w, h]: Box4) -> Vec<u32> {
    let (rx0, rx1) = (x.min(x + w), x.max(x + w));
    let (ry0, ry1) = (y.min(y + h), y.max(y + h));
    let [_, _, bw, bh] = board_box(board);
    let boxes = top_boxes(doc, nodes);
    let touches = |b: &Box4| {
        let [x0, y0, x1, y1] = [b[0].max(0.0), b[1].max(0.0), b[2].min(bw), b[3].min(bh)];
        // Per axis: a positive overlap with the artboard, or a flat box lying within it.
        let kept = |lo: f32, hi: f32, flat: bool| lo < hi || (flat && lo == hi);
        kept(x0, x1, b[0] == b[2])
            && kept(y0, y1, b[1] == b[3])
            && x0 <= rx1
            && x1 >= rx0
            && y0 <= ry1
            && y1 >= ry0
    };
    let top = doc.children(Some(board.id()));
    top.into_iter()
        .filter(|id| boxes.get(id).is_some_and(touches))
        .collect()
}
