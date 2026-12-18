//! The `shape`, `path` and `snapTargets` queries (Call 11, Contracts).

use crate::measure::top_boxes;
use crate::props::posed_json;
use crate::query::{board_box, chain, first_artboard, value_json};
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use std::collections::HashSet;
use vbie_draw::Mat2D;
use vbie_format::Object;
use vbie_runtime::hit::path_aabb;
use vbie_runtime::{Instance, NodeView};
use vbie_schema::{prop_def, props as p, type_def, types as t};

pub(crate) const GEOMETRY: &[u16] = &[t::RECT, t::ELLIPSE, t::POLYGON, t::STAR, t::POINTS_PATH];
const PAINTS: &[u16] = &[t::SOLID_COLOR, t::LINEAR_GRADIENT, t::RADIAL_GRADIENT];

fn shape_obj(doc: &EditDocument, id: u32) -> Result<&Object, EditError> {
    let o = existing(doc, id)?;
    match o.type_key {
        t::SHAPE => Ok(o),
        _ => Err(EditError::NotShape(id)),
    }
}

/// Children of `id` of the given types, in file order.
// ponytail: one document scan per call (a few per Shape); index children if large files lag.
pub(crate) fn kids<'a>(doc: &'a EditDocument, id: u32, of: &[u16]) -> Vec<&'a Object> {
    let ids = doc.children(Some(id)).into_iter();
    let objs = ids.filter_map(|c| doc.get(c));
    objs.filter(|o| of.contains(&o.type_key)).collect()
}

fn type_name(o: &Object) -> &'static str {
    type_def(o.type_key).map_or("", |d| d.name)
}

/// `{"id", <key name>: value…}`, posed at `inst` when given.
fn fields(o: &Object, keys: &[u16], inst: Option<&Instance>) -> Map<String, Json> {
    let mut m = Map::new();
    m.insert("id".into(), json!(o.id()));
    for &key in keys {
        let name = prop_def(key).map_or("", |d| d.name);
        m.insert(name.into(), posed_json(o, key, inst));
    }
    m
}

/// The paint the runtime uses: the holder's last paint child.
fn paint(doc: &EditDocument, holder: u32, inst: Option<&Instance>) -> Json {
    let Some(&o) = kids(doc, holder, PAINTS).last() else {
        return Json::Null;
    };
    let keys: &[u16] = match o.type_key {
        t::SOLID_COLOR => &[p::COLOR],
        t::LINEAR_GRADIENT => &[p::START_X, p::START_Y, p::END_X, p::END_Y],
        _ => &[p::CENTER_X, p::CENTER_Y, p::RADIUS],
    };
    let mut m = fields(o, keys, inst);
    m.insert("type".into(), json!(type_name(o)));
    if o.type_key != t::SOLID_COLOR {
        let stops = kids(doc, o.id(), &[t::GRADIENT_STOP]).into_iter();
        let stops: Vec<_> = stops
            .map(|s| fields(s, &[p::POSITION, p::COLOR], inst))
            .collect();
        m.insert("stops".into(), json!(stops));
    }
    Json::Object(m)
}

fn stroke(doc: &EditDocument, s: &Object, index: Json, inst: Option<&Instance>) -> Json {
    let mut m = fields(s, &[p::THICKNESS, p::CAP, p::JOIN, p::MITER_LIMIT], inst);
    m.insert("index".into(), index);
    m.insert("paint".into(), paint(doc, s.id(), inst));
    let trim = kids(doc, s.id(), &[t::TRIM_PATH]).into_iter().next();
    let trim = trim.map(|o| fields(o, &[p::START, p::END, p::OFFSET, p::MODE], inst));
    m.insert("trim".into(), json!(trim));
    let dash = kids(doc, s.id(), &[t::DASH]).into_iter().next().map(|d| {
        let segments = kids(doc, d.id(), &[t::DASH_SEGMENT]).into_iter();
        let segments: Vec<_> = segments.map(|o| fields(o, &[p::LENGTH], inst)).collect();
        let mut m = fields(d, &[p::OFFSET], inst);
        m.insert("segments".into(), json!(segments));
        m
    });
    m.insert("dash".into(), json!(dash));
    Json::Object(m)
}

/// `ShapeInfo`; `box` is the posed geometry's bounds in shape-local space. Floats and
/// colors are posed at `inst` when given.
pub(crate) fn shape(
    doc: &EditDocument,
    nodes: &[NodeView],
    id: u32,
    inst: Option<&Instance>,
) -> Result<Json, EditError> {
    shape_obj(doc, id)?;
    let node = nodes.iter().find(|n| n.id == id);
    let geom = node.and_then(|n| n.geometry.as_ref());
    let bx = geom.and_then(|g| path_aabb(g, Mat2D::IDENTITY));
    let geometry: Vec<Json> = kids(doc, id, GEOMETRY)
        .into_iter()
        .map(|g| json!({"id": g.id(), "type": type_name(g)}))
        .collect();
    // Sibling index among all the Shape's children: what `create`'s `index` counts.
    let siblings = doc.children(Some(id));
    let index = |o: &Object| json!(siblings.iter().position(|&c| c == o.id()));
    let fills: Vec<Json> = kids(doc, id, &[t::FILL])
        .into_iter()
        .map(|f| {
            let mut m = fields(f, &[p::FILL_RULE], inst);
            m.insert("index".into(), index(f));
            m.insert("paint".into(), paint(doc, f.id(), inst));
            Json::Object(m)
        })
        .collect();
    let strokes = kids(doc, id, &[t::STROKE]).into_iter();
    let strokes: Vec<Json> = strokes.map(|s| stroke(doc, s, index(s), inst)).collect();
    Ok(json!({"box": bx, "geometry": geometry, "fills": fills, "strokes": strokes}))
}

/// `PathInfo`: the Shape's world matrix (`null` when not posed) and its PointsPaths,
/// vertices posed at `inst` when given.
pub(crate) fn path(
    doc: &EditDocument,
    nodes: &[NodeView],
    id: u32,
    inst: Option<&Instance>,
) -> Result<Json, EditError> {
    shape_obj(doc, id)?;
    let world = nodes.iter().find(|n| n.id == id).map(|n| n.world.0);
    let vertex = |v: &Object| {
        let mut m = fields(v, &[p::X, p::Y, p::IN_X, p::IN_Y, p::OUT_X, p::OUT_Y], inst);
        let cubic = value_json(v, p::VERTEX_KIND) == "cubic";
        m.insert("cubic".into(), json!(cubic));
        Json::Object(m)
    };
    let paths: Vec<Json> = kids(doc, id, &[t::POINTS_PATH])
        .into_iter()
        .map(|pp| {
            let mut m = fields(pp, &[p::CLOSED], inst);
            let vs = kids(doc, pp.id(), &[t::VERTEX]).into_iter();
            m.insert("vertices".into(), vs.map(vertex).collect());
            Json::Object(m)
        })
        .collect();
    Ok(json!({"world": world, "paths": paths}))
}

/// `[[0, 0, w, h], [x, y, w, h]…]`: the first artboard, then the AABB of each top-level node
/// (file order) that is not excluded and has no excluded descendant; `[]` without an artboard.
pub(crate) fn snap_targets(
    doc: &EditDocument,
    nodes: &[NodeView],
    inst: Option<&Instance>,
    exclude: &[u32],
) -> Json {
    let Some(board) = first_artboard(doc) else {
        return json!([]);
    };
    let skip: HashSet<u32> = exclude
        .iter()
        .filter_map(|&id| chain(doc, id).last().copied())
        .collect();
    let boxes = top_boxes(doc, nodes, inst);
    let [_, _, w, h] = board_box(board);
    let mut out = vec![json!([0.0, 0.0, w, h])];
    for id in doc.children(Some(board.id())) {
        if let Some(b) = boxes.get(&id).filter(|_| !skip.contains(&id)) {
            out.push(json!([b[0], b[1], b[2] - b[0], b[3] - b[1]]));
        }
    }
    Json::Array(out)
}

const EFFECTS: &[u16] = &[
    t::DROP_SHADOW,
    t::INNER_SHADOW,
    t::LAYER_BLUR,
    t::OUTER_GLOW,
    t::BACKGROUND_BLUR,
];

/// `NodeEffectInfo[]`: ordered v1.6 child effect objects of `id`, posed when animated.
pub(crate) fn effects(
    doc: &EditDocument,
    id: u32,
    inst: Option<&Instance>,
) -> Result<Json, EditError> {
    existing(doc, id)?;
    let siblings = doc.children(Some(id));
    let out: Vec<Json> = kids(doc, id, EFFECTS)
        .into_iter()
        .map(|o| {
            let keys: &[u16] = match o.type_key {
                t::DROP_SHADOW | t::INNER_SHADOW => &[
                    p::ENABLED,
                    p::BLUR_RADIUS,
                    p::OFFSET_X,
                    p::OFFSET_Y,
                    p::SPREAD,
                    p::EFFECT_TINT,
                ],
                t::OUTER_GLOW => &[p::ENABLED, p::BLUR_RADIUS, p::SPREAD, p::EFFECT_TINT],
                _ => &[p::ENABLED, p::BLUR_RADIUS],
            };
            let mut m = fields(o, keys, inst);
            m.insert("type".into(), json!(type_name(o)));
            m.insert(
                "index".into(),
                json!(siblings.iter().position(|&c| c == o.id())),
            );
            Json::Object(m)
        })
        .collect();
    Ok(Json::Array(out))
}
