//! Read-only rig queries: `rig` (bones and skins with posed coordinates and weights).

use std::collections::HashMap;

use serde_json::{Value as Json, json};
use vbie_draw::Mat2D;
use vbie_format::{Object, Value};
use vbie_runtime::{Instance, NodeView};
use vbie_schema::{DefaultValue, DistanceMode, prop_def, props, types};

use crate::EditDocument;
use crate::constraints::is_constraint;
use crate::doc::float_or_default as float;
use crate::props::posed_json;
use crate::query::{MAX_DEPTH, active_artboard, value_json};
use crate::rig::{in_active_artboard, map_point};

fn bool_or_default(o: &Object, key: u16) -> bool {
    match o.get(key) {
        Some(Value::Bool(v)) => *v,
        _ => prop_def(key).is_some_and(|d| matches!(d.default, DefaultValue::Bool(true))),
    }
}

fn distance_mode_str(o: &Object) -> &'static str {
    match DistanceMode::from_u32(o.uint(props::DISTANCE_MODE)) {
        Some(DistanceMode::Min) => "min",
        Some(DistanceMode::Max) => "max",
        Some(DistanceMode::Limit) | None => "limit",
    }
}

fn finite_pt(p: [f64; 2]) -> [f32; 2] {
    let x = p[0] as f32;
    let y = p[1] as f32;
    if x.is_finite() && y.is_finite() {
        [x, y]
    } else {
        [0.0, 0.0]
    }
}

fn constraint_json(
    c: &Object,
    parent_pos: [f64; 2],
    target_id: u32,
    target_pos: [f64; 2],
    pole_pos: Option<[f64; 2]>,
    inst: Option<&Instance>,
) -> Option<Json> {
    let id = c.id();
    let parent_id = c.parent_id()?;
    let strength = posed_float(c, props::STRENGTH, inst).clamp(0.0, 1.0);
    let pp = finite_pt(parent_pos);
    let tp = finite_pt(target_pos);
    Some(match c.type_key {
        types::IKCONSTRAINT => json!({
            "id": id, "parentId": parent_id, "type": "ik", "targetId": target_id,
            "strength": strength, "parentPos": pp, "targetPos": tp,
            "chainCount": c.uint(props::CHAIN_COUNT).clamp(1, 16),
            "invertDirection": bool_or_default(c, props::INVERT_DIRECTION),
            "poleTargetId": value_json(c, props::POLE_TARGET_ID),
            "polePos": pole_pos.map(finite_pt),
        }),
        types::TRANSFORM_CONSTRAINT => json!({
            "id": id, "parentId": parent_id, "type": "transform", "targetId": target_id,
            "strength": strength, "parentPos": pp, "targetPos": tp,
            "copyX": bool_or_default(c, props::COPY_X),
            "copyY": bool_or_default(c, props::COPY_Y),
            "copyRotation": bool_or_default(c, props::COPY_ROTATION),
            "copyScale": bool_or_default(c, props::COPY_SCALE),
        }),
        types::ROTATION_CONSTRAINT => json!({
            "id": id, "parentId": parent_id, "type": "rotation", "targetId": target_id,
            "strength": strength, "parentPos": pp, "targetPos": tp,
            "offsetAngle": posed_float(c, props::OFFSET_ANGLE, inst),
        }),
        types::SCALE_CONSTRAINT => json!({
            "id": id, "parentId": parent_id, "type": "scale", "targetId": target_id,
            "strength": strength, "parentPos": pp, "targetPos": tp,
            "copyX": bool_or_default(c, props::COPY_X),
            "copyY": bool_or_default(c, props::COPY_Y),
        }),
        types::DISTANCE_CONSTRAINT => json!({
            "id": id, "parentId": parent_id, "type": "distance", "targetId": target_id,
            "strength": strength, "parentPos": pp, "targetPos": tp,
            "distance": posed_float(c, props::DISTANCE, inst).max(0.0),
            "distanceMode": distance_mode_str(c),
        }),
        types::FOLLOW_PATH_CONSTRAINT => json!({
            "id": id, "parentId": parent_id, "type": "followPath", "targetId": target_id,
            "strength": strength, "parentPos": pp, "targetPos": tp,
            "pathOffset": posed_float(c, props::PATH_OFFSET, inst),
            "orient": bool_or_default(c, props::ORIENT),
            "offsetAngle": posed_float(c, props::OFFSET_ANGLE, inst),
        }),
        _ => return None,
    })
}

/// Posed or stored length of a `Bone` (non-negative finite).
pub(crate) fn bone_length(bone: &Object, inst: Option<&Instance>) -> f32 {
    let raw = posed_float(bone, props::BONE_LENGTH, inst);
    if raw.is_finite() && raw > 0.0 {
        raw
    } else {
        0.0
    }
}

pub(crate) fn posed_float(o: &Object, key: u16, inst: Option<&Instance>) -> f32 {
    match posed_json(o, key, inst).as_f64() {
        Some(v) if v.is_finite() => v as f32,
        _ => float(o, key),
    }
}

fn collect_bones_dfs<'a>(
    children: &HashMap<u32, Vec<&'a Object>>,
    parent: u32,
    depth: usize,
    out: &mut Vec<&'a Object>,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let Some(list) = children.get(&parent) else {
        return;
    };
    for &o in list {
        if o.type_key == types::BONE {
            out.push(o);
        }
        if matches!(o.type_key, types::ARTBOARD | types::GROUP | types::BONE) {
            collect_bones_dfs(children, o.id(), depth + 1, out);
        }
    }
}

pub(crate) fn rig(doc: &EditDocument, nodes: &[NodeView], inst: Option<&Instance>) -> Json {
    let Some(board_id) = active_artboard(doc).map(Object::id) else {
        return json!({ "bones": [], "skins": [], "constraints": [] });
    };
    let objects = &doc.document().objects;
    let mut children: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in objects {
        if let Some(p) = o.parent_id() {
            children.entry(p).or_default().push(o);
        }
    }
    let kids_of = |id: u32, kind: u16| -> Vec<&Object> {
        children
            .get(&id)
            .map(|v| v.iter().copied().filter(|o| o.type_key == kind).collect())
            .unwrap_or_default()
    };
    let world_by_id: HashMap<u32, Mat2D> = nodes.iter().map(|n| (n.id, n.world)).collect();

    let mut bone_objs = Vec::new();
    collect_bones_dfs(&children, board_id, 0, &mut bone_objs);
    let bones: Vec<Json> = bone_objs
        .into_iter()
        .map(|b| {
            let len = bone_length(b, inst);
            let rot = posed_float(b, props::ROTATION, inst);
            let world = world_by_id.get(&b.id()).copied().unwrap_or(Mat2D::IDENTITY);
            let start = map_point(world, [0.0, 0.0]);
            let tip = map_point(world, [f64::from(len), 0.0]);
            json!({
                "id": b.id(),
                "parentId": b.parent_id(),
                "name": value_json(b, props::NAME),
                "boneLength": len,
                "rotation": rot,
                "world": world.0,
                "start": [start[0] as f32, start[1] as f32],
                "tip": [tip[0] as f32, tip[1] as f32],
            })
        })
        .collect();

    let skins: Vec<Json> = objects
        .iter()
        .filter(|o| o.type_key == types::SKIN && in_active_artboard(doc, o.id(), board_id))
        .filter_map(|s| {
            let path_id = s.parent_id()?;
            let shape_id = doc
                .ancestors(path_id)
                .find(|o| matches!(o.type_key, types::SHAPE | types::IMAGE))
                .map(Object::id)?;
            let bone_ids: Vec<u32> = kids_of(s.id(), types::SKIN_BONE)
                .into_iter()
                .filter_map(|sb| sb.reference(props::BONE_ID))
                .collect();
            let mut verts = kids_of(path_id, types::VERTEX);
            if verts.is_empty() {
                verts = kids_of(path_id, types::MESH_VERTEX);
            }
            let vertices: Vec<Json> = verts
                .into_iter()
                .map(|v| {
                    let weights: Vec<Json> = kids_of(v.id(), types::VERTEX_WEIGHT)
                        .into_iter()
                        .filter_map(|vw| {
                            let bid = vw.reference(props::BONE_ID)?;
                            Some(json!({
                                "boneId": bid,
                                "weight": posed_float(vw, props::WEIGHT, inst),
                            }))
                        })
                        .collect();
                    json!({ "id": v.id(), "weights": weights })
                })
                .collect();
            Some(json!({
                "id": s.id(),
                "pathId": path_id,
                "shapeId": shape_id,
                "boneIds": bone_ids,
                "vertices": vertices,
            }))
        })
        .collect();

    let constraints: Vec<Json> = objects
        .iter()
        .filter(|o| is_constraint(o.type_key) && in_active_artboard(doc, o.id(), board_id))
        .filter_map(|c| {
            let pid = c.parent_id()?;
            let tid = c.reference(props::CONSTRAINT_TARGET_ID)?;
            let pw = world_by_id.get(&pid).copied().unwrap_or(Mat2D::IDENTITY);
            let tw = world_by_id.get(&tid).copied().unwrap_or(Mat2D::IDENTITY);
            let parent_pos = if c.type_key == types::IKCONSTRAINT {
                let len = doc
                    .get(pid)
                    .map_or(0.0, |b| f64::from(bone_length(b, inst)));
                map_point(pw, [len, 0.0])
            } else {
                [f64::from(pw.0[4]), f64::from(pw.0[5])]
            };
            let target_pos = [f64::from(tw.0[4]), f64::from(tw.0[5])];
            let pole_pos = c
                .reference(props::POLE_TARGET_ID)
                .and_then(|pid2| world_by_id.get(&pid2))
                .map(|pw2| [f64::from(pw2.0[4]), f64::from(pw2.0[5])]);
            constraint_json(c, parent_pos, tid, target_pos, pole_pos, inst)
        })
        .collect();

    json!({ "bones": bones, "skins": skins, "constraints": constraints })
}
