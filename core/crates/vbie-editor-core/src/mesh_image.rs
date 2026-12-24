//! Builds format 1.7 `Mesh` + `Skin` commands on an `Image` node from its alpha silhouette (Q7).

use std::collections::HashSet;

use serde::Serialize;
use serde_json::json;
use vbie_draw::{ImageMime, Mat2D};
use vbie_format::Value;
use vbie_raster::{Pixmap, decode_image};
use vbie_runtime::Instance;
use vbie_schema::{props, types};

use crate::command::Command;
use crate::compound::node;
use crate::doc::float_or_default as float;
use crate::mesh_geom::{MeshDensity, build_mesh_from_pixmap};
use crate::mesh_weights::{MAX_MESH_BONES, compute_weights};
use crate::preview::Pose;
use crate::resolve::existing;
use crate::rig::{in_active_artboard, map_point};
use crate::rig_query::bone_length;
use crate::{EditDocument, EditError, Editor};

const MAX_DECODE_PIXELS: u32 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshSummary {
    pub mesh_id: u32,
    pub image_id: u32,
    pub vertices: usize,
    pub triangles: usize,
    pub bones: Vec<u32>,
}

pub(crate) struct BoneBind {
    pub id: u32,
    pub world: Mat2D,
    pub length: f64,
}

pub(crate) struct MeshBuildInput<'a> {
    pub image_id: u32,
    pub image_world: Mat2D,
    pub image_size: [f32; 2],
    pub pixmap: &'a Pixmap,
    pub bones: &'a [BoneBind],
    pub density: MeshDensity,
    pub falloff: Option<f32>,
}

fn bad(msg: impl Into<String>) -> EditError {
    EditError::BadCommand(msg.into())
}

fn bind_props(m: Mat2D, bone_id: Option<u32>) -> serde_json::Value {
    let [xx, xy, yx, yy, tx, ty] = m.0;
    let mut map = serde_json::Map::new();
    if let Some(id) = bone_id {
        map.insert("boneId".into(), json!(id));
    }
    map.insert("bindXX".into(), json!(xx));
    map.insert("bindXY".into(), json!(xy));
    map.insert("bindYX".into(), json!(yx));
    map.insert("bindYY".into(), json!(yy));
    map.insert("bindTX".into(), json!(tx));
    map.insert("bindTY".into(), json!(ty));
    serde_json::Value::Object(map)
}

fn alloc(next_id: &mut u32) -> Result<u32, EditError> {
    let id = *next_id;
    *next_id = next_id
        .checked_add(1)
        .ok_or_else(|| bad("object IDs exhausted"))?;
    Ok(id)
}

/// Generates `Create` commands for a skinned `Mesh` under `input.image_id` using `next_id`.
/// Shared by `mesh_image_part` (Q7) and `rig_character` (Q14).
pub(crate) fn build_image_mesh_commands(
    input: MeshBuildInput<'_>,
    next_id: &mut u32,
) -> Result<(Vec<Command>, MeshSummary), EditError> {
    let generated = build_mesh_from_pixmap(input.pixmap, input.density)?;
    let (img_w, img_h) = (input.pixmap.width() as f32, input.pixmap.height() as f32);
    let [node_w, node_h] = input.image_size;
    if !(node_w.is_finite() && node_h.is_finite() && node_w > 0.0 && node_h > 0.0) {
        return Err(bad("image node has non-positive or non-finite size"));
    }
    let bone_segs: Vec<(u32, [f64; 2], [f64; 2])> = input
        .bones
        .iter()
        .map(|b| {
            (
                b.id,
                map_point(b.world, [0.0, 0.0]),
                map_point(b.world, [b.length.max(0.0), 0.0]),
            )
        })
        .collect();

    let mesh_id = alloc(next_id)?;
    let mut cmds = Vec::with_capacity(
        2 + generated.vertices.len() * 2 + generated.triangles.len() + input.bones.len(),
    );
    let mut mesh_obj = node("Mesh", json!({}), Vec::new());
    mesh_obj.id = Some(mesh_id);
    mesh_obj.parent_id = Some(input.image_id);
    cmds.push(Command::Create {
        object: mesh_obj,
        index: None,
    });

    for &[px, py] in &generated.vertices {
        let u = (px / img_w).clamp(0.0, 1.0);
        let v = (py / img_h).clamp(0.0, 1.0);
        let x = (u - 0.5) * node_w;
        let y = (v - 0.5) * node_h;
        let vert_id = alloc(next_id)?;
        let mut vert_obj = node(
            "MeshVertex",
            json!({ "x": x, "y": y, "u": u, "v": v }),
            Vec::new(),
        );
        vert_obj.id = Some(vert_id);
        vert_obj.parent_id = Some(mesh_id);
        cmds.push(Command::Create {
            object: vert_obj,
            index: None,
        });

        let world_pt = map_point(input.image_world, [f64::from(x), f64::from(y)]);
        for (bone_id, weight) in compute_weights(world_pt, &bone_segs, input.falloff) {
            let wid = alloc(next_id)?;
            let mut w_obj = node(
                "VertexWeight",
                json!({ "boneId": bone_id, "weight": weight }),
                Vec::new(),
            );
            w_obj.id = Some(wid);
            w_obj.parent_id = Some(vert_id);
            cmds.push(Command::Create {
                object: w_obj,
                index: None,
            });
        }
    }

    for &[i0, i1, i2] in &generated.triangles {
        let tid = alloc(next_id)?;
        let mut tri_obj = node(
            "MeshTriangle",
            json!({ "i0": i0, "i1": i1, "i2": i2 }),
            Vec::new(),
        );
        tri_obj.id = Some(tid);
        tri_obj.parent_id = Some(mesh_id);
        cmds.push(Command::Create {
            object: tri_obj,
            index: None,
        });
    }

    let skin_id = alloc(next_id)?;
    let mut skin_obj = node("Skin", bind_props(input.image_world, None), Vec::new());
    skin_obj.id = Some(skin_id);
    skin_obj.parent_id = Some(mesh_id);
    cmds.push(Command::Create {
        object: skin_obj,
        index: None,
    });
    for b in input.bones {
        let sb_id = alloc(next_id)?;
        let mut sb_obj = node("SkinBone", bind_props(b.world, Some(b.id)), Vec::new());
        sb_obj.id = Some(sb_id);
        sb_obj.parent_id = Some(skin_id);
        cmds.push(Command::Create {
            object: sb_obj,
            index: None,
        });
    }

    let summary = MeshSummary {
        mesh_id,
        image_id: input.image_id,
        vertices: generated.vertices.len(),
        triangles: generated.triangles.len(),
        bones: input.bones.iter().map(|b| b.id).collect(),
    };
    Ok((cmds, summary))
}

fn decode_asset(doc: &EditDocument, asset_id: u32) -> Result<Pixmap, EditError> {
    let asset = existing(doc, asset_id)?;
    if asset.type_key != types::IMAGE_ASSET {
        return Err(bad(format!("object {asset_id} is not an ImageAsset")));
    }
    let Some(Value::Bytes(bytes)) = asset.get(props::BYTES) else {
        return Err(bad("image asset has no bytes"));
    };
    let mime = match asset.get(props::MIME) {
        Some(Value::Uint(1)) => ImageMime::Jpeg,
        Some(Value::Uint(0)) => ImageMime::Png,
        _ if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => ImageMime::Png,
        _ if bytes.starts_with(b"\xff\xd8\xff") => ImageMime::Jpeg,
        _ => return Err(bad("unsupported image asset format")),
    };
    decode_image(mime, bytes, MAX_DECODE_PIXELS)
        .ok_or_else(|| bad("could not decode image asset within four megapixels"))
}

impl Editor {
    /// Generates and binds a skinned triangle `Mesh` on an `Image` node in one undo step (Q7).
    pub fn mesh_image_part(
        &mut self,
        image_id: u32,
        bone_ids: &[u32],
        density: MeshDensity,
        falloff: Option<f32>,
    ) -> Result<MeshSummary, EditError> {
        if let Some(f) = falloff
            && (!f.is_finite() || f <= 0.0)
        {
            return Err(bad("falloff must be finite and positive"));
        }
        let mut seen = HashSet::new();
        let unique_bones: Vec<u32> = bone_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect();
        if unique_bones.is_empty() || unique_bones.len() > MAX_MESH_BONES {
            return Err(bad(format!(
                "mesh_image_part requires 1..={MAX_MESH_BONES} unique bone IDs"
            )));
        }

        let board_id = crate::query::active_artboard(&self.doc)
            .map(vbie_format::Object::id)
            .ok_or(EditError::NoArtboard)?;
        let img_obj = existing(&self.doc, image_id)?;
        if img_obj.type_key != types::IMAGE {
            return Err(bad(format!("object {image_id} is not an Image")));
        }
        if !in_active_artboard(&self.doc, image_id, board_id) {
            return Err(bad(format!(
                "image {image_id} is not in the active artboard"
            )));
        }
        let asset_id = img_obj
            .reference(props::ASSET_ID)
            .ok_or_else(|| bad("image has no assetId"))?;
        let image_size = [float(img_obj, props::WIDTH), float(img_obj, props::HEIGHT)];

        let old_meshes: Vec<u32> = self
            .document()
            .objects
            .iter()
            .filter(|o| o.type_key == types::MESH && o.parent_id() == Some(image_id))
            .map(vbie_format::Object::id)
            .collect();

        let bone_lens: Vec<(u32, f64)> = unique_bones
            .iter()
            .map(|&bid| {
                let b = existing(&self.doc, bid)?;
                if b.type_key != types::BONE {
                    return Err(bad(format!("object {bid} is not a Bone")));
                }
                if !in_active_artboard(&self.doc, bid, board_id) {
                    return Err(bad(format!("bone {bid} is not in the active artboard")));
                }
                Ok((bid, f64::from(bone_length(b, None))))
            })
            .collect::<Result<Vec<_>, EditError>>()?;

        let pixmap = decode_asset(&self.doc, asset_id)?;

        let inst = self.preview.instance(self.doc.document(), Pose::BASE);
        let nodes = inst.as_deref().map(Instance::nodes).unwrap_or_default();
        let find_world = |id: u32, kind: &str| -> Result<Mat2D, EditError> {
            let view = nodes
                .iter()
                .find(|n| n.id == id)
                .ok_or_else(|| bad(format!("{kind} {id} has no posed world transform")))?;
            if !view.world.0.iter().all(|v| v.is_finite()) {
                return Err(EditError::NonFinite { key: "world" });
            }
            let [a, b, c, d, _, _] = view.world.0;
            if (f64::from(a) * f64::from(d) - f64::from(b) * f64::from(c)).abs() <= 1e-12 {
                return Err(bad(format!("{kind} {id} has a singular world transform")));
            }
            Ok(view.world)
        };
        let image_world = find_world(image_id, "image")?;
        let bones: Vec<BoneBind> = bone_lens
            .into_iter()
            .map(|(id, length)| {
                Ok(BoneBind {
                    id,
                    world: find_world(id, "bone")?,
                    length,
                })
            })
            .collect::<Result<Vec<_>, EditError>>()?;

        let mut next_id = self.doc.next_id();
        let (mesh_cmds, summary) = build_image_mesh_commands(
            MeshBuildInput {
                image_id,
                image_world,
                image_size,
                pixmap: &pixmap,
                bones: &bones,
                density,
                falloff,
            },
            &mut next_id,
        )?;
        let mut cmds: Vec<Command> = old_meshes
            .into_iter()
            .map(|id| Command::Delete { id })
            .collect();
        cmds.extend(mesh_cmds);
        self.apply(&cmds)?;
        Ok(summary)
    }
}
