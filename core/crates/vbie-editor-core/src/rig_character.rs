//! One-call character rigging tool (`rig_character`, Q14): composes Q1 fit, matte, Q8 joint pivots,
//! Q6 seam feathering, underpaint, automatic 2-bone bend chains, and Q7 meshes in one undo step.

use serde::{Deserialize, Serialize};
use serde_json::json;
use vbie_draw::Mat2D;
use vbie_format::{Value, value_to_json};
use vbie_raster::Pixmap;
use vbie_schema::{prop_def, props, types};

use crate::command::Command;
use crate::compound::node;
use crate::mesh_geom::MeshDensity;
use crate::mesh_image::{BoneBind, MeshBuildInput, MeshSummary, build_image_mesh_commands};
use crate::raster_artwork::{
    MAX_SOURCE_BYTES, RasterFit, RasterRegion, asset_budget, bad, prepare_raster_parts,
};
use crate::{EditError, Editor};

const BEND_KEYWORDS: &[&str] = &[
    "limb", "arm", "leg", "tail", "ear", "hair", "wing", "tentacle", "fin", "ribbon", "cape",
    "scarf", "hand", "foot", "forearm", "thigh", "calf", "sleeve", "ponytail", "braid",
];
const AUTO_MESH_ASPECT: f32 = 2.5;
const ALPHA_THRESHOLD: u8 = 16;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum PartParent {
    Index(usize),
    Name(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RigMeshMode {
    #[default]
    Auto,
    None,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RigPart {
    pub name: String,
    pub outline: Vec<[f32; 2]>,
    #[serde(default)]
    pub pivot: Option<[f32; 2]>,
    #[serde(default)]
    pub parent: Option<PartParent>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RigBoneSummary {
    pub name: String,
    pub bone_id: u32,
    pub image_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_bone_id: Option<u32>,
    pub pivot_source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot_distance: Option<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bend_bone_ids: Vec<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedMesh {
    pub part: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterRigReport {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub bones: Vec<RigBoneSummary>,
    pub meshes: Vec<MeshSummary>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped_meshes: Vec<SkippedMesh>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

fn word_tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_ascii_uppercase() && prev_lower && !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
        cur.push(ch.to_ascii_lowercase());
        prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn should_auto_mesh(name: &str, w: f32, h: f32) -> bool {
    let aspect = w.max(h) / w.min(h).max(1.0);
    if aspect > AUTO_MESH_ASPECT {
        return true;
    }
    word_tokens(name)
        .iter()
        .any(|tok| BEND_KEYWORDS.contains(&tok.as_str()))
}

fn farthest_opaque_axis(
    image: &Pixmap,
    center: [f32; 2],
    pivot: [f32; 2],
    unit_scale: [f32; 2],
) -> (f32, f64) {
    let (iw, ih) = (image.width() as usize, image.height() as usize);
    let [ux, uy] = unit_scale;
    let [ox, oy] = [center[0] - (iw as f32 * 0.5), center[1] - (ih as f32 * 0.5)];
    let px = image.data().as_chunks::<4>().0;
    let mut best_d2 = -1.0_f64;
    let mut best = [
        f64::from((center[0] - pivot[0]) * ux),
        f64::from((center[1] - pivot[1]) * uy),
    ];
    for y in 0..ih {
        for x in 0..iw {
            if px[y * iw + x][3] < ALPHA_THRESHOLD {
                continue;
            }
            let wx = f64::from((ox + x as f32 + 0.5 - pivot[0]) * ux);
            let wy = f64::from((oy + y as f32 + 0.5 - pivot[1]) * uy);
            let d2 = wx * wx + wy * wy;
            if d2 > best_d2 {
                best_d2 = d2;
                best = [wx, wy];
            }
        }
    }
    let reach = best[0].hypot(best[1]).max(4.0);
    let angle = best[1].atan2(best[0]) as f32;
    (angle, reach)
}

fn alloc_id(next_id: &mut u32) -> Result<u32, EditError> {
    let id = *next_id;
    *next_id = next_id
        .checked_add(1)
        .ok_or_else(|| bad("object IDs exhausted"))?;
    Ok(id)
}

fn resolve_regions(parts: &[RigPart]) -> Result<Vec<RasterRegion>, EditError> {
    let mut out = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        let parent = match &part.parent {
            None => None,
            Some(PartParent::Index(i)) => {
                if *i >= index {
                    return Err(bad(&format!(
                        "part '{}' parent index {i} must refer to an earlier part",
                        part.name
                    )));
                }
                Some(*i)
            }
            Some(PartParent::Name(name)) => {
                let target = name.trim();
                let mut matches = parts[..index]
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.name.trim() == target)
                    .map(|(i, _)| i);
                let first = matches.next().ok_or_else(|| {
                    bad(&format!(
                        "part '{}' parent '{target}' must match an earlier part name",
                        part.name
                    ))
                })?;
                if matches.next().is_some() {
                    return Err(bad(&format!(
                        "part '{}' parent '{target}' matches multiple earlier parts; pass a numeric index or unique name",
                        part.name
                    )));
                }
                Some(first)
            }
        };
        out.push(RasterRegion {
            name: part.name.clone(),
            outline: part.outline.clone(),
            pivot: part.pivot,
            parent,
        });
    }
    Ok(out)
}

impl Editor {
    /// Composes fitted part import, joint pivots, seam feathering, auto 2-bone bend chains, and
    /// Q7 image meshes into one atomic undo step (Q14).
    pub fn rig_character(
        &mut self,
        bytes: &[u8],
        name: &str,
        at: [f32; 2],
        fit: RasterFit,
        parts: &[RigPart],
        mesh: RigMeshMode,
    ) -> Result<CharacterRigReport, EditError> {
        if !at.iter().all(|c| c.is_finite()) {
            return Err(EditError::NonFinite { key: "at" });
        }
        if parts.is_empty() || parts.len() > crate::raster_parts::MAX_PARTS {
            return Err(bad(&format!(
                "rig_character requires 1..={} parts",
                crate::raster_parts::MAX_PARTS
            )));
        }
        let budget = asset_budget(self.document());
        if budget == 0 {
            return Err(bad("the document has reached its 8 MiB asset budget"));
        }
        let regions = resolve_regions(parts)?;
        let artboard = self
            .document()
            .objects
            .iter()
            .find(|object| object.type_key == types::ARTBOARD)
            .ok_or(EditError::NoArtboard)?;
        let artboard_id = artboard.id();
        let prepared = prepare_raster_parts(bytes, Some(fit), artboard, &regions)?;

        let mut next_id = self
            .document()
            .objects
            .iter()
            .map(vbie_format::Object::id)
            .max()
            .unwrap_or_default()
            .checked_add(1)
            .ok_or_else(|| bad("object IDs exhausted"))?;
        let root_id = alloc_id(&mut next_id)?;
        let mut cmds = Vec::with_capacity(1 + prepared.parts.len() * 6);
        let mut group = node(
            "Group",
            json!({ "name": name, "x": at[0], "y": at[1] }),
            vec![],
        );
        group.id = Some(root_id);
        group.parent_id = Some(artboard_id);
        cmds.push(Command::Create {
            object: group,
            index: None,
        });

        let bytes_def = prop_def(props::BYTES).ok_or_else(|| bad("image bytes schema missing"))?;
        let mut remaining = budget.min(MAX_SOURCE_BYTES);
        let mut pivots: Vec<[f32; 2]> = Vec::with_capacity(prepared.parts.len());
        let mut bone_summaries: Vec<RigBoneSummary> = Vec::with_capacity(prepared.parts.len());
        let mut meshes = Vec::new();
        let mut skipped_meshes = Vec::new();
        let [ux, uy] = prepared.unit_scale;

        for part in prepared.parts {
            let png = part
                .image
                .encode_png()
                .map_err(|_| bad("could not write the layer PNG"))?;
            remaining = remaining
                .checked_sub(png.len())
                .ok_or_else(|| bad("encoded layers exceed the import or document asset budget"))?;
            let bytes_json = value_to_json(bytes_def, &Value::Bytes(png));
            let bytes_val: serde_json::Value = serde_json::from_str(&bytes_json)
                .map_err(|_| bad("could not store the layer PNG"))?;

            let asset_id = alloc_id(&mut next_id)?;
            let bone_id = alloc_id(&mut next_id)?;
            let image_id = alloc_id(&mut next_id)?;
            let parent_bone_id = part.parent.map(|pi| bone_summaries[pi].bone_id);
            let parent_id = parent_bone_id.unwrap_or(root_id);
            let parent_pivot = part.parent.map_or([0.0; 2], |pi| pivots[pi]);

            let [px, py] = [part.pivot[0] * ux, part.pivot[1] * uy];
            let [cx, cy] = [part.center[0] * ux, part.center[1] * uy];
            let w = part.image.width() as f32 * ux;
            let h = part.image.height() as f32 * uy;

            let mut asset = node(
                "ImageAsset",
                json!({ "mime": "png", "bytes": bytes_val }),
                vec![],
            );
            asset.id = Some(asset_id);
            let mut bone = node(
                "Bone",
                json!({
                    "name": format!("{} bone", part.name),
                    "x": px - parent_pivot[0],
                    "y": py - parent_pivot[1],
                    "boneLength": (w.min(h) / 3.0).max(1.0)
                }),
                vec![],
            );
            bone.id = Some(bone_id);
            bone.parent_id = Some(parent_id);
            let mut image = node(
                "Image",
                json!({
                    "name": part.name,
                    "assetId": asset_id,
                    "x": cx - px,
                    "y": cy - py,
                    "width": w,
                    "height": h
                }),
                vec![],
            );
            image.id = Some(image_id);
            image.parent_id = Some(bone_id);
            cmds.extend([asset, bone, image].map(|object| Command::Create {
                object,
                index: None,
            }));

            let mut bend_bone_ids = Vec::new();
            if mesh == RigMeshMode::Auto && should_auto_mesh(&part.name, w, h) {
                let (angle, reach) =
                    farthest_opaque_axis(&part.image, part.center, part.pivot, prepared.unit_scale);
                let half = (reach * 0.5).max(2.0);
                let (sin_a, cos_a) = f64::from(angle).sin_cos();
                let (sin_a, cos_a) = (sin_a as f32, cos_a as f32);
                let base_world = Mat2D([cos_a, sin_a, -sin_a, cos_a, at[0] + px, at[1] + py]);
                let tip_world = Mat2D([
                    cos_a,
                    sin_a,
                    -sin_a,
                    cos_a,
                    at[0] + px + cos_a * half as f32,
                    at[1] + py + sin_a * half as f32,
                ]);
                let image_world = Mat2D([1.0, 0.0, 0.0, 1.0, at[0] + cx, at[1] + cy]);
                let mut probe_id = next_id;
                let base_id = alloc_id(&mut probe_id)?;
                let tip_id = alloc_id(&mut probe_id)?;
                let bind_bones = [
                    BoneBind {
                        id: base_id,
                        world: base_world,
                        length: half,
                    },
                    BoneBind {
                        id: tip_id,
                        world: tip_world,
                        length: half,
                    },
                ];
                match build_image_mesh_commands(
                    MeshBuildInput {
                        image_id,
                        image_world,
                        image_size: [w, h],
                        pixmap: &part.image,
                        bones: &bind_bones,
                        density: MeshDensity::Medium,
                        falloff: None,
                    },
                    &mut probe_id,
                ) {
                    Ok((mesh_cmds, summary)) => {
                        let mut base_bone = node(
                            "Bone",
                            json!({
                                "name": format!("{} base", part.name),
                                "x": 0.0,
                                "y": 0.0,
                                "rotation": angle,
                                "boneLength": half as f32
                            }),
                            vec![],
                        );
                        base_bone.id = Some(base_id);
                        base_bone.parent_id = Some(bone_id);
                        let mut tip_bone = node(
                            "Bone",
                            json!({
                                "name": format!("{} tip", part.name),
                                "x": half as f32,
                                "y": 0.0,
                                "boneLength": half as f32
                            }),
                            vec![],
                        );
                        tip_bone.id = Some(tip_id);
                        tip_bone.parent_id = Some(base_id);
                        cmds.push(Command::Create {
                            object: base_bone,
                            index: None,
                        });
                        cmds.push(Command::Create {
                            object: tip_bone,
                            index: None,
                        });
                        cmds.extend(mesh_cmds);
                        next_id = probe_id;
                        bend_bone_ids = vec![base_id, tip_id];
                        meshes.push(summary);
                    }
                    Err(err) => {
                        skipped_meshes.push(SkippedMesh {
                            part: part.name.clone(),
                            reason: err.to_string(),
                        });
                    }
                }
            }

            bone_summaries.push(RigBoneSummary {
                name: part.name,
                bone_id,
                image_id,
                parent_bone_id,
                pivot_source: part.pivot_source,
                pivot_distance: part.pivot_delta.map(|[dx, dy]| (dx * ux).hypot(dy * uy)),
                bend_bone_ids,
            });
            pivots.push([px, py]);
        }

        self.apply(&cmds)?;
        Ok(CharacterRigReport {
            id: root_id,
            width: prepared.width,
            height: prepared.height,
            bones: bone_summaries,
            meshes,
            skipped_meshes,
            upscale: prepared.upscale,
            warning: prepared.warning,
        })
    }
}
