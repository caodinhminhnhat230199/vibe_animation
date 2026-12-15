//! Read-only rig queries: `rig` (bones and skins with posed coordinates and weights).

use std::collections::HashMap;

use serde_json::{Value as Json, json};
use vbie_draw::Mat2D;
use vbie_format::Object;
use vbie_runtime::{Instance, NodeView};
use vbie_schema::{props, types};

use crate::EditDocument;
use crate::doc::float_or_default as float;
use crate::props::posed_json;
use crate::query::{MAX_DEPTH, first_artboard, value_json};
use crate::rig::{in_first_artboard, map_point};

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
    let Some(board_id) = first_artboard(doc).map(Object::id) else {
        return json!({ "bones": [], "skins": [] });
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
        .filter(|o| o.type_key == types::SKIN && in_first_artboard(doc, o.id(), board_id))
        .filter_map(|s| {
            let path_id = s.parent_id()?;
            let shape_id = doc
                .ancestors(path_id)
                .find(|o| o.type_key == types::SHAPE)
                .map(Object::id)?;
            let bone_ids: Vec<u32> = kids_of(s.id(), types::SKIN_BONE)
                .into_iter()
                .filter_map(|sb| sb.reference(props::BONE_ID))
                .collect();
            let vertices: Vec<Json> = kids_of(path_id, types::VERTEX)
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

    json!({ "bones": bones, "skins": skins })
}
