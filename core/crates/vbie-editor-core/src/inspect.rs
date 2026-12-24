//! The `shape`, `path` and `snapTargets` queries (Call 11, Contracts).

use crate::measure::top_boxes;
use crate::props::posed_json;
use crate::query::{active_artboard, board_box, chain, value_json};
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

/// One scan of the document, where `shape` per node would scan it once per Shape.
pub(crate) fn geometry_shapes(doc: &EditDocument) -> Json {
    let objects = &doc.document().objects;
    let holders: HashSet<u32> = objects
        .iter()
        .filter(|o| GEOMETRY.contains(&o.type_key))
        .filter_map(Object::parent_id)
        .collect();
    let shapes = objects.iter().filter(|o| o.type_key == t::SHAPE);
    json!(
        shapes
            .map(Object::id)
            .filter(|id| holders.contains(id))
            .collect::<Vec<_>>()
    )
}

/// Steps between the points of `path_samples`.
const PATH_SAMPLES: u16 = 128;

/// `[[x, y], …]`: the Shape's outline in artboard space at the offsets `i / PATH_SAMPLES`; empty when not posed or
/// without a length.
pub(crate) fn path_samples(
    doc: &EditDocument,
    nodes: &[NodeView],
    id: u32,
) -> Result<Json, EditError> {
    shape_obj(doc, id)?;
    let node = nodes.iter().find(|n| n.id == id);
    let points = node
        .and_then(|n| n.geometry.as_deref())
        .map(|path| vbie_runtime::sample_points(path, PATH_SAMPLES))
        .unwrap_or_default();
    let Some(world) = node.map(|n| n.world.0) else {
        return Ok(json!([]));
    };
    let place = |[x, y]: [f32; 2]| {
        [
            world[0] * x + world[2] * y + world[4],
            world[1] * x + world[3] * y + world[5],
        ]
    };
    Ok(points.into_iter().map(place).collect())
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

/// `[[0, 0, w, h], [x, y, w, h]…]`: the active artboard, then the AABB of each top-level node
/// (file order) that is not excluded and has no excluded descendant; `[]` without an artboard.
pub(crate) fn snap_targets(
    doc: &EditDocument,
    nodes: &[NodeView],
    inst: Option<&Instance>,
    exclude: &[u32],
) -> Json {
    let Some(board) = active_artboard(doc) else {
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

/// Samples a node's artboard-space origin trajectory across `animation_id` plus its x/y keyframes.
pub(crate) fn motion_path(
    doc: &EditDocument,
    preview: &mut crate::preview::Preview,
    animation_id: u32,
    node_id: u32,
    samples: u32,
) -> Result<Json, EditError> {
    let anim = crate::keyframe::animation(doc, animation_id)?;
    let target = existing(doc, node_id)?;
    if !crate::query::is_node(target) {
        return Err(EditError::NotTransformable(node_id));
    }
    preview.pose(doc, Some(animation_id), 0.0)?;
    let duration = crate::doc::float_or_default(anim, p::DURATION).max(0.0);
    let count = samples.clamp(2, 120);
    let d = doc.document();

    let eval_pos = |prev: &mut crate::preview::Preview, time: f32| -> Option<[f32; 2]> {
        let pose = prev.pose(doc, Some(animation_id), time).ok()?;
        let inst = prev.instance(d, pose)?;
        inst.nodes()
            .iter()
            .find(|n| n.id == node_id)
            .map(|n| [n.world.0[4], n.world.0[5]])
    };

    let mut sampled = Vec::with_capacity(count as usize);
    for i in 0..count {
        let time = if count <= 1 {
            0.0
        } else {
            (f64::from(duration) * f64::from(i) / f64::from(count - 1)) as f32
        };
        if let Some([x, y]) = eval_pos(preview, time) {
            sampled.push(json!({ "time": time, "x": x, "y": y }));
        }
    }

    let mut key_entries: Vec<(f32, Option<u32>, Option<u32>)> = Vec::new();
    for kp_id in doc.children(Some(animation_id)) {
        let Some(kp) = doc.get(kp_id) else { continue };
        if kp.type_key != t::KEYED_PROPERTY || kp.reference(p::OBJECT_ID) != Some(node_id) {
            continue;
        }
        let Some(prop_val) = kp.get(p::PROPERTY) else {
            continue;
        };
        let is_x = *prop_val == vbie_format::Value::Uint(p::X.into());
        let is_y = *prop_val == vbie_format::Value::Uint(p::Y.into());
        if !is_x && !is_y {
            continue;
        }
        for kf_id in doc.children(Some(kp_id)) {
            let Some(kf) = doc.get(kf_id).filter(|k| crate::keyframe::is_keyframe(k)) else {
                continue;
            };
            let kt = crate::doc::float_or_default(kf, p::TIME);
            if let Some(slot) = key_entries
                .iter_mut()
                .find(|(t_old, _, _)| (kt - *t_old).abs() <= crate::keyframe::KEY_EPSILON)
            {
                if is_x {
                    slot.1 = Some(kf_id);
                } else {
                    slot.2 = Some(kf_id);
                }
            } else {
                key_entries.push((kt, is_x.then_some(kf_id), is_y.then_some(kf_id)));
            }
        }
    }
    key_entries.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut keyframes = Vec::with_capacity(key_entries.len());
    for (kt, key_x, key_y) in key_entries {
        if let Some([x, y]) = eval_pos(preview, kt) {
            keyframes.push(json!({
                "time": kt,
                "x": x,
                "y": y,
                "keyXId": key_x,
                "keyYId": key_y,
            }));
        }
    }

    Ok(json!({
        "animationId": animation_id,
        "nodeId": node_id,
        "duration": duration,
        "samples": sampled,
        "keyframes": keyframes,
    }))
}
