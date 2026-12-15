//! Read-only rig queries: `rig` (bones and skins with posed coordinates and weights).

use serde_json::{Value as Json, json};
use vbie_draw::Mat2D;
use vbie_format::Object;
use vbie_runtime::{Instance, NodeView};
use vbie_schema::{props, types};

use crate::EditDocument;
use crate::doc::float_or_default as float;
use crate::inspect::kids;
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
    doc: &'a EditDocument,
    parent: u32,
    depth: usize,
    out: &mut Vec<&'a Object>,
) {
    if depth > MAX_DEPTH {
        return;
    }
    for cid in doc.children(Some(parent)) {
        let Some(o) = doc.get(cid) else { continue };
        if o.type_key == types::BONE {
            out.push(o);
        }
        collect_bones_dfs(doc, cid, depth + 1, out);
    }
}

pub(crate) fn rig(doc: &EditDocument, nodes: &[NodeView], inst: Option<&Instance>) -> Json {
    let Some(board_id) = first_artboard(doc).map(Object::id) else {
        return json!({ "bones": [], "skins": [] });
    };
    let objects = &doc.document().objects;

    let mut bone_objs = Vec::new();
    collect_bones_dfs(doc, board_id, 0, &mut bone_objs);
    let bones: Vec<Json> = bone_objs
        .into_iter()
        .map(|b| {
            let len = bone_length(b, inst);
            let rot = posed_float(b, props::ROTATION, inst);
            let world = nodes
                .iter()
                .find(|n| n.id == b.id())
                .map_or(Mat2D::IDENTITY, |n| n.world);
            let start = map_point(world, [0.0, 0.0]);
            let tip = map_point(world, [f64::from(len), 0.0]);
            json!({
                "id": b.id(),
                "parentId": b.parent_id(),
                "name": value_json(b, props::NAME),
                "boneLength": len,
                "rotation": rot,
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
            let bone_ids: Vec<u32> = kids(doc, s.id(), &[types::SKIN_BONE])
                .into_iter()
                .filter_map(|sb| sb.reference(props::BONE_ID))
                .collect();
            let vertices: Vec<Json> = kids(doc, path_id, &[types::VERTEX])
                .into_iter()
                .map(|v| {
                    let weights: Vec<Json> = kids(doc, v.id(), &[types::VERTEX_WEIGHT])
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
