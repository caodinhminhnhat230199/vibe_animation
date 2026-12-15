//! `render_frame` (P2c Call 13): a fresh instance at a pose, replayed by `vbie-raster`
//! and encoded as PNG.

use crate::preview::Preview;
use crate::{EditDocument, EditError};
use vbie_draw::Encoder;
use vbie_raster::{MAX_SIDE, Pixmap};
use vbie_runtime::{Fit, Instance, Viewport};

/// Most pixels one frame may have (as a square side): 64 MiB of RGBA, so untrusted sizes
/// cannot exhaust memory (a failed allocation traps in WASM).
const BUDGET: u32 = 4096;

pub(crate) fn frame(
    doc: &EditDocument,
    preview: &mut Preview,
    (animation, time): (Option<u32>, f32),
    width: u32,
    height: u32,
) -> Result<Vec<u8>, EditError> {
    frame_pixmap(doc, preview, (animation, time), width, height)?
        .encode_png()
        .map_err(|error| EditError::Render(error.to_string()))
}

pub(crate) fn strip(
    doc: &EditDocument,
    preview: &mut Preview,
    (animation, from, to): (Option<u32>, f32, f32),
    count: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, EditError> {
    if !(1..=16).contains(&count) || !from.is_finite() || !to.is_finite() || from > to {
        return Err(EditError::Render(
            "strip requires 1..=16 frames and finite ordered times".into(),
        ));
    }
    let total_width = width
        .checked_mul(count)
        .and_then(|pixels| pixels.checked_add(count - 1))
        .ok_or_else(|| EditError::Render("strip width overflows".into()))?;
    if !(1..=MAX_SIDE).contains(&total_width)
        || !(1..=MAX_SIDE).contains(&height)
        || u64::from(total_width) * u64::from(height) > u64::from(BUDGET * BUDGET)
    {
        return Err(EditError::Render(format!(
            "strip {total_width}x{height} exceeds pixel budget"
        )));
    }
    if count == 1 {
        return frame(doc, preview, (animation, from), width, height);
    }
    // Reject a bad animation before reserving the strip's potentially large pixel buffer.
    preview.pose(doc, animation, from)?;
    let mut strip = Pixmap::new(total_width, height)
        .ok_or_else(|| EditError::Render("cannot allocate strip".into()))?;
    let stride = total_width as usize * 4;
    let frame_stride = width as usize * 4;
    let span = f64::from(to) - f64::from(from);
    for i in 0..count {
        let t = (f64::from(from) + span * f64::from(i) / f64::from(count - 1)) as f32;
        let image = frame_pixmap(doc, preview, (animation, t), width, height)?;
        let x = (i * (width + 1)) as usize * 4;
        for y in 0..height as usize {
            let dst = y * stride + x;
            let src = y * frame_stride;
            strip.data_mut()[dst..dst + frame_stride]
                .copy_from_slice(&image.data()[src..src + frame_stride]);
            if i + 1 < count {
                strip.data_mut()[dst + frame_stride..dst + frame_stride + 4]
                    .copy_from_slice(&[32, 32, 32, 255]);
            }
        }
    }
    strip
        .encode_png()
        .map_err(|error| EditError::Render(error.to_string()))
}

fn frame_pixmap(
    doc: &EditDocument,
    preview: &mut Preview,
    (animation, time): (Option<u32>, f32),
    width: u32,
    height: u32,
) -> Result<Pixmap, EditError> {
    let sides = 1..=MAX_SIDE;
    let fail = |text: String| Err(EditError::Render(text));
    if !sides.contains(&width) || !sides.contains(&height) {
        return fail(format!("size {width}x{height} is outside 1..={MAX_SIDE}"));
    }
    if u64::from(width) * u64::from(height) > u64::from(BUDGET * BUDGET) {
        return fail(format!(
            "size {width}x{height} is over the {BUDGET}x{BUDGET} pixel budget"
        ));
    }
    if !time.is_finite() {
        return fail(format!("time {time} is not finite"));
    }
    let pose = preview.pose(doc, animation, time)?;
    let file = preview.file(doc.document()).ok_or(EditError::NoArtboard)?;
    // `new(file, None, None)` fails only without an artboard (no state machine is asked
    // for, and no artboard by name), so every error is `NoArtboard`.
    let mut inst = Instance::new(file, None, None).map_err(|_| EditError::NoArtboard)?;
    inst.seek(pose.animation, pose.time);
    let mut out = Encoder::new();
    let view = Viewport {
        width: width as f32,
        height: height as f32,
        fit: Fit::Contain,
    };
    inst.draw(view, &mut out);
    let render = |e: &dyn std::fmt::Display| EditError::Render(e.to_string());
    vbie_raster::render(out.as_bytes(), width, height).map_err(|e| render(&e))
}
