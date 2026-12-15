//! Geometry queries on the posed preview nodes: `bounds` (and the `Measure` that `setSize`
//! uses), `hitTest`, `inRect`, and the top-level boxes `snapTargets` uses (`inspect.rs`).

use crate::EditDocument;
use crate::query::{board_box, chain};
use serde_json::{Value as Json, json};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use vbie_draw::{Mat2D, Path, Verb};
use vbie_format::Object;
use vbie_runtime::hit::{node_hit, path_aabb};
use vbie_runtime::{Instance, NodeView};
use vbie_schema::types;

const BONE_HIT_STROKE: f32 = 8.0;

fn geometry_of<'a>(
    doc: &EditDocument,
    n: &'a NodeView<'a>,
    inst: Option<&Instance>,
) -> Option<(Cow<'a, Path>, f32)> {
    if let Some(g) = &n.geometry {
        return Some((Cow::Borrowed(g.as_ref()), n.stroke));
    }
    let bone = doc.get(n.id).filter(|o| o.type_key == types::BONE)?;
    let len = crate::rig_query::bone_length(bone, inst);
    Some((
        Cow::Owned(Path {
            verbs: vec![Verb::Move, Verb::Line],
            points: vec![[0.0, 0.0], [len, 0.0]],
        }),
        BONE_HIT_STROKE,
    ))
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
    inst: Option<&Instance>,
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
            if let Some((g, _)) = geometry_of(doc, n, inst) {
                let m = frame.relative(n.world)?;
                acc = path_aabb(&g, m).map(|b| union(acc, b)).or(acc);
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
pub(crate) fn bounds(
    doc: &EditDocument,
    nodes: &[NodeView],
    inst: Option<&Instance>,
    ids: &HashSet<u32>,
    single: Option<u32>,
) -> Json {
    let Some(m) = measure(doc, nodes, inst, ids, single) else {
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

/// Topmost node under `p` (`hit::node_hit`: inside its fill rule, an Image inside its
/// rect, a Bone within half its hit stroke, or within half a Shape's stroke plus `tolerance`),
/// as its `chain`.
pub(crate) fn hit(
    doc: &EditDocument,
    nodes: &[NodeView],
    inst: Option<&Instance>,
    p: [f32; 2],
    tolerance: f32,
) -> Option<Vec<u32>> {
    let found = nodes.iter().rev().find(|n| {
        if n.geometry.is_some() {
            return node_hit(n, p, tolerance);
        }
        let Some((geom, stroke)) = geometry_of(doc, n, inst) else {
            return false;
        };
        let bone_view = NodeView {
            id: n.id,
            world: n.world,
            geometry: Some(geom),
            fill: None,
            stroke,
        };
        node_hit(&bone_view, p, tolerance)
    })?;
    Some(chain(doc, found.id))
}

/// The artboard-space AABB of each top-level node that has geometry.
pub(crate) fn top_boxes(
    doc: &EditDocument,
    nodes: &[NodeView],
    inst: Option<&Instance>,
) -> HashMap<u32, Box4> {
    let mut boxes: HashMap<u32, Box4> = HashMap::new();
    for n in nodes {
        let (Some((g, _)), Some(&root)) = (geometry_of(doc, n, inst), chain(doc, n.id).last())
        else {
            continue;
        };
        if let Some(b) = path_aabb(&g, n.world) {
            let prev = boxes.get(&root).copied();
            boxes.insert(root, union(prev, b));
        }
    }
    boxes
}

/// Top-level nodes whose box, clipped to the artboard, touches the rect. A box that only touches the artboard's
/// edge from outside is clipped away; a flat box (a line) inside it is kept.
pub(crate) fn in_rect(
    doc: &EditDocument,
    nodes: &[NodeView],
    inst: Option<&Instance>,
    board: &Object,
    [x, y, w, h]: Box4,
) -> Vec<u32> {
    let (rx0, rx1) = (x.min(x + w), x.max(x + w));
    let (ry0, ry1) = (y.min(y + h), y.max(y + h));
    let [_, _, bw, bh] = board_box(board);
    let boxes = top_boxes(doc, nodes, inst);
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
