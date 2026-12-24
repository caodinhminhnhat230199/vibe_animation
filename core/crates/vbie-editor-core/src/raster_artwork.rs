//! Imports raster-derived vector geometry or rigged image layers through the editor's command bus.

use crate::compound::node;
use crate::raster_parts::{self, Part};
use crate::{Command, EditError, Editor, ImportReport};
use serde::{Deserialize, Serialize};
use serde_json::json;
use vbie_draw::ImageMime;
use vbie_format::{Value, value_to_json};
use vbie_raster::{Pixmap, decode_image};
use vbie_schema::{prop_def, props, types};

pub(crate) const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;
const MAX_SOURCE_PIXELS: u32 = 4 * 1024 * 1024;
const MAX_DOCUMENT_ASSET_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RasterFitPreset {
    Artboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RasterFitBox {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum RasterFit {
    Preset(RasterFitPreset),
    Box(RasterFitBox),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RasterRegion {
    pub name: String,
    /// Polygon vertices in image coordinates normalized to 0..=1.
    pub outline: Vec<[f32; 2]>,
    pub pivot: Option<[f32; 2]>,
    /// Optional zero-based index of an earlier region whose bone parents this part.
    pub parent: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RasterLayer {
    pub name: String,
    pub image_id: u32,
    pub bone_id: u32,
    pub pivot_source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot_distance: Option<f32>,
}

#[derive(Debug, Serialize)]
pub struct RasterImport {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub parts: Vec<RasterLayer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

pub(crate) fn bad(message: &str) -> EditError {
    EditError::BadCommand(message.into())
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Pixmap, EditError> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(bad("raster source exceeds 4 MiB"));
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ImageMime::Png
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        ImageMime::Jpeg
    } else {
        return Err(bad("choose a PNG or JPEG source"));
    };
    decode_image(mime, bytes, MAX_SOURCE_PIXELS)
        .ok_or_else(|| bad("could not decode the raster source within four megapixels"))
}

pub(crate) fn asset_budget(document: &vbie_format::Document) -> usize {
    document
        .objects
        .iter()
        .fold(MAX_DOCUMENT_ASSET_BYTES, |remaining, object| {
            match object.get(props::BYTES) {
                Some(Value::Bytes(bytes)) => remaining.saturating_sub(bytes.len()),
                _ => remaining,
            }
        })
}

pub(crate) fn fit_raster(image: Pixmap, max_side: u32) -> Result<Pixmap, EditError> {
    fit(image, max_side, |src, src_w, rows, columns| {
        // Tracing wants the source's own flat colors: one source pixel per output pixel, no blends.
        src[(rows.start + rows.len() / 2) * src_w + columns.start + columns.len() / 2]
    })
}

/// Like `fit_raster`, but each output pixel averages the source pixels it covers (premultiplied, so alpha edges stay
/// clean): artwork imported as images keeps smooth edges instead of aliased steps.
pub(crate) fn fit_raster_smooth(image: Pixmap, max_side: u32) -> Result<Pixmap, EditError> {
    fit(image, max_side, average_sample)
}

pub(crate) fn resample_smooth(image: Pixmap, dst_w: u32, dst_h: u32) -> Result<Pixmap, EditError> {
    if dst_w == image.width() && dst_h == image.height() {
        return Ok(image);
    }
    resample(image, dst_w, dst_h, average_sample)
}

fn average_sample(
    src: &[[u8; 4]],
    src_w: usize,
    rows: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
) -> [u8; 4] {
    let mut sum = [0u32; 4];
    for row in rows.clone() {
        for pixel in &src[row * src_w + columns.start..row * src_w + columns.end] {
            for (total, &channel) in sum.iter_mut().zip(pixel) {
                *total += u32::from(channel);
            }
        }
    }
    let count = (rows.len() * columns.len()) as u32;
    sum.map(|total| ((total + count / 2) / count) as u8)
}

type Sample = fn(&[[u8; 4]], usize, std::ops::Range<usize>, std::ops::Range<usize>) -> [u8; 4];

fn fit(image: Pixmap, max_side: u32, sample: Sample) -> Result<Pixmap, EditError> {
    let (src_w, src_h) = (image.width(), image.height());
    if src_w.max(src_h) <= max_side {
        return Ok(image);
    }
    let scale = max_side as f32 / src_w.max(src_h) as f32;
    let dst_w = ((src_w as f32 * scale).round() as u32).max(1);
    let dst_h = ((src_h as f32 * scale).round() as u32).max(1);
    resample(image, dst_w, dst_h, sample)
}

fn resample(image: Pixmap, dst_w: u32, dst_h: u32, sample: Sample) -> Result<Pixmap, EditError> {
    let (src_w, src_h) = (image.width(), image.height());
    let mut out = Pixmap::new(dst_w, dst_h).ok_or_else(|| bad("empty raster region"))?;
    let src = image.data().as_chunks::<4>().0;
    let dst = out.data_mut().as_chunks_mut::<4>().0;
    // The source pixels output pixel `i` covers along one axis.
    let span = |i: u32, src: u32, dst: u32| {
        let start = (u64::from(i) * u64::from(src) / u64::from(dst)) as usize;
        let end = (u64::from(i + 1) * u64::from(src) / u64::from(dst)) as usize;
        start..end.max(start + 1)
    };
    for y in 0..dst_h {
        let rows = span(y, src_h, dst_h);
        for x in 0..dst_w {
            dst[(y * dst_w + x) as usize] =
                sample(src, src_w as usize, rows.clone(), span(x, src_w, dst_w));
        }
    }
    Ok(out)
}

impl Editor {
    /// Traces flat colors into an editable vector group.
    pub fn trace_raster(
        &mut self,
        bytes: &[u8],
        name: &str,
        at: [f32; 2],
        colors: u8,
    ) -> Result<(u32, ImportReport), EditError> {
        self.trace_raster_with_style(bytes, name, at, colors, None)
    }

    pub(crate) fn trace_raster_curves(
        &mut self,
        bytes: &[u8],
        name: &str,
        at: [f32; 2],
        colors: u8,
        parts: &[crate::raster_semantics::TracePart],
    ) -> Result<(u32, ImportReport), EditError> {
        self.trace_raster_with_style(bytes, name, at, colors, Some(parts))
    }

    fn trace_raster_with_style(
        &mut self,
        bytes: &[u8],
        name: &str,
        at: [f32; 2],
        colors: u8,
        parts: Option<&[crate::raster_semantics::TracePart]>,
    ) -> Result<(u32, ImportReport), EditError> {
        let image = if parts.is_some() {
            crate::raster_analysis::prepared_reference(bytes)?
        } else {
            raster_parts::foreground(decode(bytes)?)
        };
        let scale = (512.0 / image.width().max(image.height()) as f32).min(1.0);
        let width = (image.width() as f32 * scale).round().max(1.0) as u32;
        let height = (image.height() as f32 * scale).round().max(1.0) as u32;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let row = ((2 * y + 1) * image.height() / (2 * height)) * image.width();
            for x in 0..width {
                let col = (2 * x + 1) * image.width() / (2 * width);
                let pixel = image.pixels()[(row + col) as usize].demultiply();
                rgba.extend([pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]);
            }
        }
        if let Some(parts) = parts {
            let svg = crate::raster_trace::trace_curves(width, height, &rgba, colors, parts)?;
            crate::raster_semantics::apply(self, &svg, name, at, parts)
        } else {
            let svg = crate::raster_trace::trace_rgba(width, height, &rgba, colors)?;
            self.apply_svg(&svg, name, at)
        }
    }

    /// Segments an image as separate transparent assets on bones. Joins an open draft.
    pub fn import_raster_parts(
        &mut self,
        bytes: &[u8],
        name: &str,
        at: [f32; 2],
        regions: &[RasterRegion],
    ) -> Result<RasterImport, EditError> {
        self.import_raster_parts_fitted(bytes, name, at, regions, None)
    }

    /// Like `import_raster_parts`, optionally resampling to fit an artboard box (at up to 2× retina resolution).
    pub fn import_raster_parts_fitted(
        &mut self,
        bytes: &[u8],
        name: &str,
        at: [f32; 2],
        regions: &[RasterRegion],
        fit: Option<RasterFit>,
    ) -> Result<RasterImport, EditError> {
        let budget = asset_budget(self.document());
        if budget == 0 {
            return Err(bad("the document has reached its 8 MiB asset budget"));
        }
        let artboard = self
            .document()
            .objects
            .iter()
            .find(|object| object.type_key == types::ARTBOARD)
            .ok_or(EditError::NoArtboard)?;
        let artboard_id = artboard.id();
        let prepared = prepare_raster_parts(bytes, fit, artboard, regions)?;
        let root_id = self
            .document()
            .objects
            .iter()
            .map(vbie_format::Object::id)
            .max()
            .unwrap_or_default()
            .checked_add(1)
            .ok_or_else(|| bad("object IDs exhausted"))?;
        let (commands, parts) = part_commands(
            prepared.parts,
            root_id,
            artboard_id,
            name,
            at,
            budget,
            prepared.unit_scale,
        )?;
        self.apply(&commands)?;
        Ok(RasterImport {
            id: root_id,
            width: prepared.width,
            height: prepared.height,
            parts,
            upscale: prepared.upscale,
            warning: prepared.warning,
        })
    }
}

pub(crate) struct PreparedParts {
    pub parts: Vec<Part>,
    pub width: u32,
    pub height: u32,
    pub unit_scale: [f32; 2],
    pub upscale: Option<f32>,
    pub warning: Option<String>,
}

pub(crate) fn prepare_raster_parts(
    bytes: &[u8],
    fit: Option<RasterFit>,
    artboard: &vbie_format::Object,
    regions: &[RasterRegion],
) -> Result<PreparedParts, EditError> {
    let (image, width, height, unit_scale, upscale, warning) = match fit {
        None => {
            let fitted = fit_raster_smooth(decode(bytes)?, 768)?;
            let background = raster_parts::flat_background(&fitted);
            let mut image = raster_parts::foreground(fitted);
            if let Some(background) = background {
                crate::raster_matte::soften(&mut image, background);
            }
            let (w, h) = (image.width(), image.height());
            (image, w, h, [1.0, 1.0], None, None)
        }
        Some(fit) => {
            let (fit_w, fit_h) = resolve_fit(fit, artboard)?;
            let decoded = decode(bytes)?;
            let (src_w, src_h) = (decoded.width(), decoded.height());
            let scale = (fit_w / src_w as f32).min(fit_h / src_h as f32);
            let display_w = src_w as f32 * scale;
            let display_h = src_h as f32 * scale;
            let background = raster_parts::flat_background(&decoded);
            let mut image = raster_parts::foreground(decoded);
            if let Some(background) = background {
                crate::raster_matte::soften(&mut image, background);
            }
            let dst_w = ((display_w * 2.0).floor() as u32).clamp(1, src_w);
            let dst_h = ((display_h * 2.0).floor() as u32).clamp(1, src_h);
            let image = resample_smooth(image, dst_w, dst_h)?;
            let unit_scale = [
                display_w / image.width() as f32,
                display_h / image.height() as f32,
            ];
            let warning = (scale > 1.25)
                .then(|| "reference is smaller than its display size; expect blur".to_owned());
            (
                image,
                display_w.round().max(1.0) as u32,
                display_h.round().max(1.0) as u32,
                unit_scale,
                Some(scale),
                warning,
            )
        }
    };
    let parts = if regions.is_empty() {
        raster_parts::components(image)?
    } else {
        raster_parts::outlined(&image, regions)?
    };
    Ok(PreparedParts {
        parts,
        width,
        height,
        unit_scale,
        upscale,
        warning,
    })
}

pub(crate) fn resolve_fit(
    fit: RasterFit,
    artboard: &vbie_format::Object,
) -> Result<(f32, f32), EditError> {
    let (w, h) = match fit {
        RasterFit::Preset(RasterFitPreset::Artboard) => (
            crate::doc::float_or_default(artboard, props::WIDTH) * 0.8,
            crate::doc::float_or_default(artboard, props::HEIGHT) * 0.8,
        ),
        RasterFit::Box(RasterFitBox { width, height }) => (width, height),
    };
    if !w.is_finite()
        || !h.is_finite()
        || !(1.0..=8192.0).contains(&w)
        || !(1.0..=8192.0).contains(&h)
    {
        return Err(bad("fit width and height must be within 1..=8192"));
    }
    Ok((w, h))
}

fn part_commands(
    parts: Vec<Part>,
    root_id: u32,
    artboard: u32,
    name: &str,
    at: [f32; 2],
    budget: usize,
    unit_scale: [f32; 2],
) -> Result<(Vec<Command>, Vec<RasterLayer>), EditError> {
    if !at.iter().all(|coordinate| coordinate.is_finite()) {
        return Err(EditError::NonFinite { key: "at" });
    }
    let mut commands = Vec::with_capacity(1 + 3 * parts.len());
    let mut layers: Vec<RasterLayer> = Vec::with_capacity(parts.len());
    let mut pivots: Vec<[f32; 2]> = Vec::with_capacity(parts.len());
    let mut group = node("Group", json!({"name":name,"x":at[0],"y":at[1]}), vec![]);
    group.id = Some(root_id);
    group.parent_id = Some(artboard);
    commands.push(Command::Create {
        object: group,
        index: None,
    });
    let bytes_def = prop_def(props::BYTES).ok_or_else(|| bad("image bytes schema missing"))?;
    let mut remaining = budget.min(MAX_SOURCE_BYTES);
    for (i, part) in parts.into_iter().enumerate() {
        let png = part
            .image
            .encode_png()
            .map_err(|_| bad("could not write the layer PNG"))?;
        remaining = remaining
            .checked_sub(png.len())
            .ok_or_else(|| bad("encoded layers exceed the import or document asset budget"))?;
        let bytes_json = value_to_json(bytes_def, &Value::Bytes(png));
        let bytes: serde_json::Value =
            serde_json::from_str(&bytes_json).map_err(|_| bad("could not store the layer PNG"))?;
        let asset_id = root_id
            .checked_add(1 + i as u32 * 3)
            .filter(|id| *id <= u32::MAX - 2)
            .ok_or_else(|| bad("object IDs exhausted"))?;
        let bone_id = asset_id + 1;
        let image_id = asset_id + 2;
        let parent = part.parent.map_or(root_id, |parent| layers[parent].bone_id);
        let parent_pivot = part.parent.map_or([0.0; 2], |parent| pivots[parent]);
        let [ux, uy] = unit_scale;
        let [px, py] = [part.pivot[0] * ux, part.pivot[1] * uy];
        let [cx, cy] = [part.center[0] * ux, part.center[1] * uy];
        let w = part.image.width() as f32 * ux;
        let h = part.image.height() as f32 * uy;
        let mut asset = node("ImageAsset", json!({"mime":"png","bytes":bytes}), vec![]);
        asset.id = Some(asset_id);
        let mut bone = node(
            "Bone",
            json!({"name":format!("{} bone", part.name),
            "x":px-parent_pivot[0],"y":py-parent_pivot[1],"boneLength":(w.min(h) / 3.0).max(1.0)}),
            vec![],
        );
        bone.id = Some(bone_id);
        bone.parent_id = Some(parent);
        let mut image = node(
            "Image",
            json!({"name":part.name,"assetId":asset_id,
            "x":cx-px,"y":cy-py,"width":w,"height":h}),
            vec![],
        );
        image.id = Some(image_id);
        image.parent_id = Some(bone_id);
        commands.extend([asset, bone, image].map(|object| Command::Create {
            object,
            index: None,
        }));
        layers.push(RasterLayer {
            name: part.name,
            image_id,
            bone_id,
            pivot_source: part.pivot_source,
            pivot_distance: part.pivot_delta.map(|[dx, dy]| (dx * ux).hypot(dy * uy)),
        });
        pivots.push([px, py]);
    }
    Ok((commands, layers))
}
