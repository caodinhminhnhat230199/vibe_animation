//! `skinPoints`: where the vertices of a node's skins are drawn, for the weight brush of the editor.

use serde_json::{Value as Json, json};
use vbie_draw::Mat2D;
use vbie_format::Object;
use vbie_runtime::{Instance, NodeView};
use vbie_schema::{props as p, types as t};

use crate::EditDocument;
use crate::doc::float_or_default as float;
use crate::error::EditError;
use crate::resolve::existing;
use crate::rig::map_point;
use crate::rig_query::posed_float;
use crate::transform::{inverse, mul};

/// As in the runtime: later weights of a vertex are not used.
const MAX_WEIGHTS: usize = 4;

fn bind(o: &Object) -> [f64; 6] {
    [
        p::BIND_XX,
        p::BIND_XY,
        p::BIND_YX,
        p::BIND_YY,
        p::BIND_TX,
        p::BIND_TY,
    ]
    .map(|key| f64::from(float(o, key)))
}

fn kids<'a>(doc: &'a EditDocument, id: u32, kinds: &'a [u16]) -> impl Iterator<Item = &'a Object> {
    doc.document()
        .objects
        .iter()
        .filter(move |o| o.parent_id() == Some(id) && kinds.contains(&o.type_key))
}

/// `[[x, y], …]` in artboard space, in the order of the vertices of the skin in the `rig` query.
pub(crate) fn skin_points(
    doc: &EditDocument,
    nodes: &[NodeView],
    skin_id: u32,
    inst: Option<&Instance>,
) -> Result<Json, EditError> {
    let skin = existing(doc, skin_id)?;
    let bad = || EditError::BadQuery(format!("object {skin_id} is not a Skin"));
    let path_id = skin
        .parent_id()
        .filter(|_| skin.type_key == t::SKIN)
        .ok_or_else(bad)?;
    let world = |id: u32| nodes.iter().find(|n| n.id == id).map(|n| n.world);
    let owner = doc
        .ancestors(path_id)
        .find(|o| matches!(o.type_key, t::SHAPE | t::IMAGE))
        .ok_or_else(bad)?;
    let Some(owner_world) = world(owner.id()) else {
        return Ok(json!([])); // not on the active artboard
    };
    let owner_bind = bind(skin);
    // Per bone: from the rest position in the owner to the artboard.
    let bones: Vec<(u32, Mat2D)> = kids(doc, skin_id, &[t::SKIN_BONE])
        .filter_map(|sb| {
            let id = sb.reference(p::BONE_ID)?;
            let posed = world(id)?.0.map(f64::from);
            let m = mul(mul(posed, inverse(bind(sb))?), owner_bind);
            Some((id, Mat2D(m.map(|v| v as f32))))
        })
        .collect();
    // One pass over the document: a mesh may hold thousands of vertices.
    let mut weights: std::collections::HashMap<u32, Vec<(Mat2D, f64)>> = Default::default();
    for o in &doc.document().objects {
        if o.type_key != t::VERTEX_WEIGHT {
            continue;
        }
        let bone = o.reference(p::BONE_ID);
        let weight = f64::from(posed_float(o, p::WEIGHT, inst));
        if let (Some(vertex), Some(&(_, m)), true) = (
            o.parent_id(),
            bones.iter().find(|(id, _)| Some(*id) == bone),
            weight > 0.0,
        ) {
            let list = weights.entry(vertex).or_default();
            if list.len() < MAX_WEIGHTS {
                list.push((m, weight));
            }
        }
    }
    Ok(kids(doc, path_id, &[t::VERTEX, t::MESH_VERTEX])
        .map(|v| {
            let rest = [p::X, p::Y].map(|key| f64::from(posed_float(v, key, inst)));
            let [x, y] = match weights.get(&v.id()) {
                Some(list) => {
                    let total: f64 = list.iter().map(|(_, w)| w).sum();
                    list.iter().fold([0.0; 2], |[x, y], &(m, w)| {
                        let [px, py] = map_point(m, rest);
                        [x + px * w / total, y + py * w / total]
                    })
                }
                None => map_point(owner_world, rest),
            };
            json!([x as f32, y as f32])
        })
        .collect())
}
