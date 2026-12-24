//! Bone & skinning compound commands and `rig` query: `addBone`, `bindSkin`,
//! `setVertexWeights`, and `rig`.

use std::collections::HashSet;

use serde_json::{Map, Value as Json, json};
use vbie_draw::Mat2D;
use vbie_format::Object;
use vbie_runtime::NodeView;
use vbie_schema::{props, types};

use crate::command::{Command, WeightIn};
use crate::compound::{Expansion, flatten, next_name, node};
use crate::doc::float_or_default as float;
use crate::inspect::kids;
use crate::query::active_artboard;
use crate::resolve::existing;
use crate::rig_query::bone_length;
use crate::{EditDocument, EditError};

const MAX_BONES_PER_SKIN: usize = 64;
const MAX_WEIGHTS_PER_VERTEX: usize = 4;
const DEFAULT_BONE_LENGTH: f32 = 50.0;
const ZERO_DIST_EPS: f64 = 1e-6;

pub(crate) fn in_active_artboard(doc: &EditDocument, id: u32, board_id: u32) -> bool {
    id == board_id || doc.ancestors(id).any(|a| a.id() == board_id)
}

fn check_bone_in_board(doc: &EditDocument, id: u32, board_id: u32) -> Result<&Object, EditError> {
    let o = existing(doc, id)?;
    if o.type_key != types::BONE {
        return Err(EditError::BadCommand(format!("object {id} is not a Bone")));
    }
    if !in_active_artboard(doc, id, board_id) {
        return Err(EditError::BadCommand(format!(
            "bone {id} is not in the active artboard"
        )));
    }
    Ok(o)
}

fn active_board_id(doc: &EditDocument) -> Result<u32, EditError> {
    active_artboard(doc)
        .map(Object::id)
        .ok_or(EditError::NoArtboard)
}

pub(crate) fn map_point(m: Mat2D, [x, y]: [f64; 2]) -> [f64; 2] {
    let [a, b, c, d, tx, ty] = m.0.map(f64::from);
    [a * x + c * y + tx, b * x + d * y + ty]
}

fn segment_distance([px, py]: [f64; 2], [ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

fn bind_props(m: Mat2D, extra: Option<u32>) -> Json {
    let [xx, xy, yx, yy, tx, ty] = m.0;
    let mut map = Map::new();
    if let Some(bone_id) = extra {
        map.insert("boneId".into(), json!(bone_id));
    }
    map.insert("bindXX".into(), json!(xx));
    map.insert("bindXY".into(), json!(xy));
    map.insert("bindYX".into(), json!(yx));
    map.insert("bindYY".into(), json!(yy));
    map.insert("bindTX".into(), json!(tx));
    map.insert("bindTY".into(), json!(ty));
    Json::Object(map)
}

fn check_world(nodes: &[NodeView], id: u32, kind: &str) -> Result<Mat2D, EditError> {
    let Some(view) = nodes.iter().find(|n| n.id == id) else {
        return Err(EditError::BadCommand(format!(
            "{kind} {id} has no posed world transform"
        )));
    };
    if !view.world.0.iter().all(|v| v.is_finite()) {
        return Err(EditError::NonFinite { key: "world" });
    }
    Ok(view.world)
}

fn auto_weights(v_world: [f64; 2], segs: &[(u32, [f64; 2], [f64; 2])]) -> Vec<(u32, f32)> {
    let mut zeros = Vec::new();
    let mut ranked: Vec<(u32, f64)> = Vec::with_capacity(segs.len());
    for &(bone_id, p0, p1) in segs {
        let d = segment_distance(v_world, p0, p1);
        if d <= ZERO_DIST_EPS {
            zeros.push(bone_id);
        } else {
            ranked.push((bone_id, 1.0 / (d * d)));
        }
    }
    if !zeros.is_empty() {
        let keep = zeros.len().min(2);
        let w = 1.0 / (keep as f32);
        return zeros.into_iter().take(keep).map(|id| (id, w)).collect();
    }
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.truncate(2);
    let sum: f64 = ranked.iter().map(|&(_, w)| w).sum();
    if !sum.is_finite() || sum <= 0.0 {
        return segs
            .first()
            .map_or_else(Vec::new, |&(id, _, _)| vec![(id, 1.0)]);
    }
    ranked
        .into_iter()
        .map(|(id, w)| (id, (w / sum) as f32))
        .collect()
}

#[expect(clippy::too_many_arguments)]
pub(crate) fn add_bone(
    doc: &EditDocument,
    parent_id: u32,
    x: f32,
    y: f32,
    bone_length: Option<f32>,
    rotation: Option<f32>,
    name: Option<&str>,
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    if !x.is_finite() {
        return Err(EditError::NonFinite { key: "x" });
    }
    if !y.is_finite() {
        return Err(EditError::NonFinite { key: "y" });
    }
    let len = match bone_length {
        None => DEFAULT_BONE_LENGTH,
        Some(l) if !l.is_finite() => return Err(EditError::NonFinite { key: "boneLength" }),
        Some(l) if l <= 0.0 => {
            return Err(EditError::BadCommand("boneLength must be positive".into()));
        }
        Some(l) => l,
    };
    let rot = match rotation {
        None => 0.0,
        Some(r) if !r.is_finite() => return Err(EditError::NonFinite { key: "rotation" }),
        Some(r) => r,
    };
    let board_id = active_board_id(doc)?;
    let parent = existing(doc, parent_id)?;
    if !matches!(
        parent.type_key,
        types::ARTBOARD | types::GROUP | types::BONE
    ) {
        return Err(EditError::WrongParent {
            type_name: "Bone",
            expected: "Artboard, Group or Bone",
        });
    }
    if !in_active_artboard(doc, parent_id, board_id) {
        return Err(EditError::BadCommand(format!(
            "parent {parent_id} is not in the active artboard"
        )));
    }
    let bone_name = name
        .filter(|s| !s.is_empty())
        .map_or_else(|| next_name(doc, "Bone"), str::to_owned);
    let mut props_map = Map::new();
    props_map.insert("name".into(), json!(bone_name));
    props_map.insert("x".into(), json!(x));
    props_map.insert("y".into(), json!(y));
    props_map.insert("boneLength".into(), json!(len));
    if rot != 0.0 {
        props_map.insert("rotation".into(), json!(rot));
    }
    let mut bone_obj = node("Bone", Json::Object(props_map), Vec::new());
    bone_obj.parent_id = Some(parent_id);
    flatten(doc, &bone_obj, index)
}

pub(crate) fn bind_skin(
    doc: &EditDocument,
    nodes: &[NodeView],
    path_id: u32,
    bone_ids: &[u32],
) -> Result<Expansion, EditError> {
    let board_id = active_board_id(doc)?;
    let path_obj = existing(doc, path_id)?;
    let is_mesh = path_obj.type_key == types::MESH;
    if path_obj.type_key != types::POINTS_PATH && !is_mesh {
        return Err(EditError::BadCommand(format!(
            "object {path_id} is not a PointsPath or Mesh"
        )));
    }
    let Some(shape_obj) = doc
        .ancestors(path_id)
        .find(|o| matches!(o.type_key, types::SHAPE | types::IMAGE))
    else {
        return Err(EditError::BadCommand(format!(
            "target {path_id} has no ancestor Shape or Image"
        )));
    };
    if !in_active_artboard(doc, shape_obj.id(), board_id) {
        return Err(EditError::BadCommand(format!(
            "target {path_id} is not in the active artboard"
        )));
    }

    let mut seen = HashSet::new();
    let unique_bones: Vec<u32> = bone_ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect();
    if unique_bones.is_empty() {
        return Err(EditError::BadCommand(
            "bindSkin requires at least 1 bone".into(),
        ));
    }
    if unique_bones.len() > MAX_BONES_PER_SKIN {
        return Err(EditError::BadCommand(format!(
            "bindSkin supports at most {MAX_BONES_PER_SKIN} bones"
        )));
    }

    let shape_world = check_world(nodes, shape_obj.id(), "shape")?;
    let mut segs = Vec::with_capacity(unique_bones.len());
    let mut skin_bone_nodes = Vec::with_capacity(unique_bones.len());
    for &bid in &unique_bones {
        let bone_obj = check_bone_in_board(doc, bid, board_id)?;
        let bw = check_world(nodes, bid, "bone")?;
        let len = f64::from(bone_length(bone_obj, None));
        segs.push((bid, map_point(bw, [0.0, 0.0]), map_point(bw, [len, 0.0])));
        skin_bone_nodes.push(node("SkinBone", bind_props(bw, Some(bid)), Vec::new()));
    }

    let mut cmds = Vec::new();
    let vert_type = if is_mesh {
        types::MESH_VERTEX
    } else {
        types::VERTEX
    };
    let vertices = kids(doc, path_id, &[vert_type]);
    let vertex_set: HashSet<u32> = vertices.iter().map(|v| v.id()).collect();
    let old_skins: Vec<u32> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::SKIN && o.parent_id() == Some(path_id))
        .map(Object::id)
        .collect();
    // Deleting a Skin removes this path's weights in one bulk edit. Only a malformed
    // orphan-weight path needs the legacy individual cleanup.
    for o in &doc.document().objects {
        let is_old_weight = old_skins.is_empty()
            && o.type_key == types::VERTEX_WEIGHT
            && o.parent_id().is_some_and(|p| vertex_set.contains(&p));
        if is_old_weight {
            cmds.push(Command::Delete { id: o.id() });
        }
    }
    cmds.extend(old_skins.into_iter().map(|id| Command::Delete { id }));

    let mut next = doc.next_id();
    let skin_id = next;
    next = next.saturating_add(1);
    let mut skin_obj = node("Skin", bind_props(shape_world, None), skin_bone_nodes);
    skin_obj.id = Some(skin_id);
    skin_obj.parent_id = Some(path_id);
    let skin_exp = flatten(doc, &skin_obj, None)?;
    // Assign non-overlapping ids manually after `skin_obj` expansion if needed:
    // Re-number created children so weight commands created afterwards do not collide.
    let mut max_used = next;
    for c in &skin_exp.cmds {
        if let Command::Create { object, .. } = c
            && let Some(cid) = object.id
        {
            max_used = max_used.max(cid.saturating_add(1));
        }
    }
    cmds.extend(skin_exp.cmds);

    for &v in &vertices {
        let vw = map_point(
            shape_world,
            [f64::from(float(v, props::X)), f64::from(float(v, props::Y))],
        );
        for (bone_id, weight) in auto_weights(vw, &segs) {
            let mut vw_obj = node(
                "VertexWeight",
                json!({ "boneId": bone_id, "weight": weight }),
                Vec::new(),
            );
            vw_obj.id = Some(max_used);
            max_used = max_used.saturating_add(1);
            vw_obj.parent_id = Some(v.id());
            cmds.push(Command::Create {
                object: vw_obj,
                index: None,
            });
        }
    }

    Ok(Expansion {
        cmds,
        roots: vec![skin_id],
    })
}

pub(crate) fn set_vertex_weights(
    doc: &EditDocument,
    vertex_id: u32,
    weights: &[WeightIn],
) -> Result<Expansion, EditError> {
    let board_id = active_board_id(doc)?;
    let v = existing(doc, vertex_id)?;
    if v.type_key != types::VERTEX && v.type_key != types::MESH_VERTEX {
        return Err(EditError::BadCommand(format!(
            "object {vertex_id} is not a Vertex or MeshVertex"
        )));
    }
    if !in_active_artboard(doc, vertex_id, board_id) {
        return Err(EditError::BadCommand(format!(
            "vertex {vertex_id} is not in the active artboard"
        )));
    }
    if weights.len() > MAX_WEIGHTS_PER_VERTEX {
        return Err(EditError::BadCommand(format!(
            "a vertex supports at most {MAX_WEIGHTS_PER_VERTEX} weights"
        )));
    }
    let mut seen = HashSet::new();
    for entry in weights {
        if !entry.weight.is_finite() {
            return Err(EditError::NonFinite { key: "weight" });
        }
        if entry.weight < 0.0 {
            return Err(EditError::BadCommand(
                "vertex weight must be non-negative".into(),
            ));
        }
        if !seen.insert(entry.bone_id) {
            return Err(EditError::BadCommand(format!(
                "duplicate bone {} in vertex weights",
                entry.bone_id
            )));
        }
        check_bone_in_board(doc, entry.bone_id, board_id)?;
    }
    let skin = v
        .parent_id()
        .and_then(|path_id| kids(doc, path_id, &[types::SKIN]).into_iter().next())
        .ok_or_else(|| EditError::BadCommand(format!("vertex {vertex_id} has no Skin")))?;
    let bound_bones: HashSet<u32> = kids(doc, skin.id(), &[types::SKIN_BONE])
        .into_iter()
        .filter_map(|bone| bone.reference(props::BONE_ID))
        .collect();
    for entry in weights {
        if !bound_bones.contains(&entry.bone_id) {
            return Err(EditError::BadCommand(format!(
                "bone {} is not bound to Skin {}",
                entry.bone_id,
                skin.id()
            )));
        }
    }

    let mut cmds = Vec::new();
    for old_vw in kids(doc, vertex_id, &[types::VERTEX_WEIGHT]) {
        cmds.push(Command::Delete { id: old_vw.id() });
    }
    let mut next = doc.next_id();
    let mut roots = Vec::with_capacity(weights.len());
    for entry in weights {
        let vw_id = next;
        next = next.saturating_add(1);
        let mut vw_obj = node(
            "VertexWeight",
            json!({ "boneId": entry.bone_id, "weight": entry.weight }),
            Vec::new(),
        );
        vw_obj.id = Some(vw_id);
        vw_obj.parent_id = Some(vertex_id);
        cmds.push(Command::Create {
            object: vw_obj,
            index: None,
        });
        roots.push(vw_id);
    }

    Ok(Expansion { cmds, roots })
}
