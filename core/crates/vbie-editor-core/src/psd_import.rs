//! Imports the layers of a PSD as images on their own bones, in one undo step.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::json;
use vbie_format::{Value, value_to_json};
use vbie_raster::Pixmap;
use vbie_schema::{prop_def, props};

use crate::compound::node;
use crate::psd::{self, bad};
use crate::raster_artwork::{
    RasterFit, RasterFitPreset, asset_budget, resample_smooth, resolve_fit,
};
use crate::{Command, EditError, Editor};

const MAX_LAYERS: usize = 64;
/// Pixels all layers may keep together after scaling.
const MAX_KEPT_PIXELS: u64 = 16 * 1024 * 1024;
/// Pixels per artboard unit: sharp on 2x screens.
const DENSITY: f32 = 2.0;
/// The import fails rather than shrink layers below this share of their planned side.
const MIN_SHRINK: f32 = 0.4;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PsdLayer {
    pub name: String,
    pub image_id: u32,
    pub bone_id: u32,
}

/// What a PSD import created, left out and simplified.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PsdImportReport {
    pub width: f32,
    pub height: f32,
    /// Bottom layer first, the order they draw in.
    pub layers: Vec<PsdLayer>,
    /// Layers left out: `hidden`, `empty`.
    pub skipped: BTreeMap<&'static str, u32>,
    /// Layers imported without a feature: `blendMode`, `clipping`, `effects`, `feather`, `folderMask`, or full
    /// `resolution` (image budget).
    pub simplified: BTreeMap<&'static str, u32>,
}

struct Placed {
    name: String,
    image: Pixmap,
    opacity: f32,
    /// Left, top, width and height in artboard units, from the canvas corner.
    rect: [f32; 4],
}

fn kept_pixels(layers: &[Placed]) -> u64 {
    layers
        .iter()
        .map(|layer| u64::from(layer.image.width()) * u64::from(layer.image.height()))
        .sum()
}

fn resize(layers: &mut [Placed], ratio: f32) -> Result<(), EditError> {
    let side = |pixels: u32| ((pixels as f32 * ratio) as u32).max(1);
    for layer in layers {
        let (w, h) = (side(layer.image.width()), side(layer.image.height()));
        layer.image = resample_smooth(layer.image.clone(), w, h)?;
    }
    Ok(())
}

/// The layers as PNGs of at most `budget` bytes together, and whether that took a lower resolution.
fn encode_within(layers: &mut [Placed], budget: usize) -> Result<(Vec<Vec<u8>>, bool), EditError> {
    let mut kept = 1.0;
    loop {
        let pngs = layers
            .iter()
            .map(|layer| layer.image.encode_png())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| bad("could not write the layer PNG"))?;
        let total: usize = pngs.iter().map(Vec::len).sum();
        if total <= budget {
            return Ok((pngs, kept < 1.0));
        }
        let ratio = (budget as f32 / total as f32).sqrt() * 0.95;
        kept *= ratio;
        if kept < MIN_SHRINK {
            return Err(bad(
                "its layers do not fit in what is left of the document's 8 MiB image budget",
            ));
        }
        resize(layers, ratio)?;
    }
}

impl Editor {
    /// Imports every visible layer of an 8-bit RGB PSD as an Image on its own Bone, in one Group centered on the
    /// active artboard and scaled down to fit it. Returns the Group id. One undo step; joins an open transaction.
    pub fn import_psd(
        &mut self,
        bytes: &[u8],
        name: &str,
    ) -> Result<(u32, PsdImportReport), EditError> {
        let board_id = self.active_artboard().ok_or(EditError::NoArtboard)?;
        let board = self
            .document()
            .objects
            .iter()
            .find(|object| object.id() == board_id)
            .ok_or(EditError::NoArtboard)?;
        let [board_w, board_h] =
            [props::WIDTH, props::HEIGHT].map(|key| crate::doc::float_or_default(board, key));
        let (fit_w, fit_h) = resolve_fit(RasterFit::Preset(RasterFitPreset::Artboard), board)?;
        let budget = asset_budget(self.document());

        let file = psd::parse(bytes)?;
        let (canvas_w, canvas_h) = (file.width as f32, file.height as f32);
        let scale = (fit_w / canvas_w).min(fit_h / canvas_h).min(1.0);
        let mut skipped = BTreeMap::new();
        let mut simplified = BTreeMap::new();
        let visible: Vec<_> = file.layers.iter().filter(|layer| !layer.hidden).collect();
        if visible.len() < file.layers.len() {
            skipped.insert("hidden", (file.layers.len() - visible.len()) as u32);
        }
        let mut shrink = (scale * DENSITY).min(1.0);
        let mut capped = false;
        let mut placed = Vec::new();
        for layer in visible {
            let Some(decoded) = layer.decode([file.width, file.height])? else {
                *skipped.entry("empty").or_default() += 1;
                continue;
            };
            if placed.len() == MAX_LAYERS {
                return Err(bad("the PSD has more than 64 visible layers; merge some"));
            }
            for &key in &layer.dropped {
                *simplified.entry(key).or_default() += 1;
            }
            let (w, h) = (decoded.image.width(), decoded.image.height());
            let side = |pixels: u32| ((pixels as f32 * shrink).ceil() as u32).clamp(1, pixels);
            placed.push(Placed {
                name: if layer.name.is_empty() {
                    format!("Layer {}", placed.len() + 1)
                } else {
                    layer.name.clone()
                },
                image: resample_smooth(decoded.image, side(w), side(h))?,
                opacity: layer.opacity,
                rect: [decoded.x, decoded.y, w, h].map(|pixels| pixels as f32 * scale),
            });
            while kept_pixels(&placed) > MAX_KEPT_PIXELS {
                shrink *= 0.75;
                capped = true;
                resize(&mut placed, 0.75)?;
            }
        }
        if placed.is_empty() {
            return Err(bad("the PSD has no visible layers"));
        }
        let (pngs, reduced) = encode_within(&mut placed, budget)?;
        if reduced || capped {
            simplified.insert("resolution", placed.len() as u32);
        }

        let root_id = self
            .document()
            .objects
            .iter()
            .map(vbie_format::Object::id)
            .max()
            .unwrap_or_default()
            .checked_add(1)
            .filter(|id| *id < u32::MAX - 3 * MAX_LAYERS as u32)
            .ok_or_else(|| bad("object IDs exhausted"))?;
        let (width, height) = (canvas_w * scale, canvas_h * scale);
        let mut group = node(
            "Group",
            json!({
                "name": if name.is_empty() { "PSD" } else { name },
                "x": (board_w - width) / 2.0,
                "y": (board_h - height) / 2.0
            }),
            vec![],
        );
        group.id = Some(root_id);
        group.parent_id = Some(board_id);
        let mut commands = vec![Command::Create {
            object: group,
            index: None,
        }];
        let bytes_def = prop_def(props::BYTES).ok_or_else(|| bad("image bytes schema missing"))?;
        let mut layers = Vec::with_capacity(placed.len());
        for ((layer, png), asset_id) in placed.into_iter().zip(pngs).zip((root_id + 1..).step_by(3))
        {
            let (bone_id, image_id) = (asset_id + 1, asset_id + 2);
            let png: serde_json::Value =
                serde_json::from_str(&value_to_json(bytes_def, &Value::Bytes(png)))
                    .map_err(|_| bad("could not store the layer PNG"))?;
            let [x, y, w, h] = layer.rect;
            let mut asset = node("ImageAsset", json!({ "mime": "png", "bytes": png }), vec![]);
            asset.id = Some(asset_id);
            // The file holds no joints, so each bone starts at its layer's center.
            let mut bone = node(
                "Bone",
                json!({
                    "name": format!("{} bone", layer.name),
                    "x": x + w / 2.0,
                    "y": y + h / 2.0,
                    "boneLength": (w.min(h) / 3.0).max(1.0)
                }),
                vec![],
            );
            bone.id = Some(bone_id);
            bone.parent_id = Some(root_id);
            let mut image = node(
                "Image",
                json!({
                    "name": layer.name,
                    "assetId": asset_id,
                    "width": w,
                    "height": h,
                    "opacity": layer.opacity
                }),
                vec![],
            );
            image.id = Some(image_id);
            image.parent_id = Some(bone_id);
            commands.extend([asset, bone, image].map(|object| Command::Create {
                object,
                index: None,
            }));
            layers.push(PsdLayer {
                name: layer.name,
                image_id,
                bone_id,
            });
        }
        self.apply(&commands)?;
        Ok((
            root_id,
            PsdImportReport {
                width,
                height,
                layers,
                skipped,
                simplified,
            },
        ))
    }
}
