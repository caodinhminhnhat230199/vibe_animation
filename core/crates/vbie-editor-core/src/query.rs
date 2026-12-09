//! Read-only queries: tree, artboard, props, and geometry (bounds, hitTest, inRect) on the preview.

use crate::geom::{contains, distance, flatten, path_aabb};
use crate::preview::Preview;
use crate::{EditDocument, EditError};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};
use std::collections::{HashMap, HashSet};
use vbie_draw::{FillRule, Mat2D};
use vbie_format::{Object, Value, value_to_json};
use vbie_runtime::NodeView;
use vbie_schema::{DefaultValue, PROPS, PropDef, props, type_def, types};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "query", rename_all = "camelCase")]
pub enum Query {
    Tree,
    Artboard,
    Props {
        ids: Vec<u32>,
    },
    Bounds {
        ids: Vec<u32>,
        #[serde(default)]
        time: f32,
    },
    HitTest {
        x: f32,
        y: f32,
        #[serde(default)]
        time: f32,
        #[serde(default)]
        tolerance: f32,
    },
    InRect {
        rect: [f32; 4],
        #[serde(default)]
        time: f32,
    },
}

pub fn parse_query(json: &str) -> Result<Query, EditError> {
    serde_json::from_str(json).map_err(|e| EditError::BadQuery(e.to_string()))
}

/// Same cap as the runtime's scene builder: deeper nodes are never drawn.
const MAX_DEPTH: usize = 256;

pub(crate) fn run(doc: &EditDocument, preview: &mut Preview, q: &Query) -> Result<Json, EditError> {
    let d = doc.document();
    Ok(match q {
        Query::Tree => first_artboard(doc).map_or(Json::Null, |b| tree(&children(doc), b, 0)),
        Query::Artboard => first_artboard(doc).map_or(Json::Null, |b| {
            json!({"id": b.id(), "name": name(b), "width": float(b, props::WIDTH),
                "height": float(b, props::HEIGHT)})
        }),
        Query::Props { ids } => props_of(doc, ids)?,
        Query::Bounds { ids, time } => {
            existing(doc, ids)?;
            let set: HashSet<u32> = ids.iter().copied().collect();
            preview.instance(d, *time).map_or(Json::Null, |inst| {
                bounds(doc, &inst.nodes(), &set, (ids.len() == 1).then(|| ids[0]))
            })
        }
        Query::HitTest {
            x,
            y,
            time,
            tolerance,
        } => preview.instance(d, *time).map_or(Json::Null, |inst| {
            hit(doc, &inst.nodes(), [*x, *y], *tolerance).map_or(Json::Null, |c| json!(c))
        }),
        Query::InRect { rect, time } => {
            let top = first_artboard(doc).map(|b| nodes_under(doc, b.id()));
            match (top, preview.instance(d, *time)) {
                (Some(top), Some(inst)) => json!(in_rect(doc, &inst.nodes(), &top, *rect)),
                _ => json!([]),
            }
        }
    })
}

fn first_artboard(doc: &EditDocument) -> Option<&Object> {
    let objects = &doc.document().objects;
    objects.iter().find(|o| o.type_key == types::ARTBOARD)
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

fn float(o: &Object, key: u16) -> f32 {
    match o.get(key) {
        Some(Value::Float(v)) => *v,
        _ => 0.0,
    }
}

fn existing<'a>(doc: &'a EditDocument, ids: &[u32]) -> Result<Vec<&'a Object>, EditError> {
    ids.iter()
        .map(|&id| doc.get(id).ok_or(EditError::UnknownId(id)))
        .collect()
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

fn nodes_under(doc: &EditDocument, parent: u32) -> Vec<u32> {
    let objects = &doc.document().objects;
    let top = objects
        .iter()
        .filter(|o| is_node(o) && o.parent_id() == Some(parent));
    top.map(Object::id).collect()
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

fn props_of(doc: &EditDocument, ids: &[u32]) -> Result<Json, EditError> {
    let objs = existing(doc, ids)?;
    let keyed: HashSet<(u32, u32)> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::KEYED_PROPERTY)
        .filter_map(|o| match o.get(props::PROPERTY) {
            Some(Value::Uint(p)) => Some((o.reference(props::OBJECT_ID)?, *p)),
            _ => None,
        })
        .collect();
    let mut out = Map::new();
    let Some(first) = objs.first() else {
        return Ok(Json::Object(out));
    };
    let owned = |d: &&PropDef| objs.iter().all(|o| d.owned_by(o.type_key));
    for def in PROPS.iter().filter(owned) {
        if def.key == props::ID || def.key == props::PARENT_ID {
            continue;
        }
        let value_of = |o: &Object| o.get(def.key).cloned().or_else(|| default_value(def));
        let value = value_of(first);
        let mixed = objs.iter().any(|o| value_of(o) != value);
        let value = match value {
            Some(v) if !mixed => serde_json::from_str(&value_to_json(def, &v)).unwrap_or_default(),
            _ => Json::Null,
        };
        let key = u32::from(def.key);
        let animated = objs.iter().any(|o| keyed.contains(&(o.id(), key)));
        out.insert(
            def.name.to_owned(),
            json!({"value": value, "mixed": mixed, "animated": animated}),
        );
    }
    Ok(Json::Object(out))
}

/// `[leaf, …, top-level]` up to (excluding) the artboard.
fn chain(doc: &EditDocument, id: u32) -> Vec<u32> {
    let mut out = vec![id];
    let mut at = doc.get(id).and_then(Object::parent_id);
    while let Some(p) = at.filter(|_| out.len() <= MAX_DEPTH) {
        match doc.get(p) {
            Some(o) if is_node(o) => out.push(p),
            _ => break,
        }
        at = doc.get(p).and_then(Object::parent_id);
    }
    out
}

type Box4 = [f32; 4];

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

/// `aabb` in artboard space, and `obb`: the single node's local box mapped by its world
/// matrix (else the AABB with rotation 0). `rotation` is the angle of `corners[1] −
/// corners[0]`; the box may be mirrored or skewed, so consumers take the axes from the
/// corners, not from `rotation`.
fn bounds(doc: &EditDocument, nodes: &[NodeView], ids: &HashSet<u32>, single: Option<u32>) -> Json {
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
    let Some(Some(aabb)) = union_in(Mat2D::IDENTITY) else {
        return Json::Null;
    };
    let frame = single
        .and_then(|id| under.iter().find(|n| n.id == id))
        .map(|n| n.world);
    let local = frame.and_then(|f| Some((f, union_in(f)??)));
    let (m, [x0, y0, x1, y1]) = local.unwrap_or((Mat2D::IDENTITY, aabb));
    let [a, b, c, d, tx, ty] = m.0;
    let at = |x: f32, y: f32| [a * x + c * y + tx, b * x + d * y + ty];
    json!({
        "aabb": [aabb[0], aabb[1], aabb[2] - aabb[0], aabb[3] - aabb[1]],
        "obb": {
            "corners": [at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)],
            "width": (x1 - x0) * a.hypot(b),
            "height": (y1 - y0) * c.hypot(d),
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

fn in_rect(doc: &EditDocument, nodes: &[NodeView], top: &[u32], [x, y, w, h]: Box4) -> Vec<u32> {
    let (rx0, rx1) = (x.min(x + w), x.max(x + w));
    let (ry0, ry1) = (y.min(y + h), y.max(y + h));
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
    let touches = |b: &Box4| b[0] <= rx1 && b[2] >= rx0 && b[1] <= ry1 && b[3] >= ry0;
    top.iter()
        .copied()
        .filter(|id| boxes.get(id).is_some_and(touches))
        .collect()
}
