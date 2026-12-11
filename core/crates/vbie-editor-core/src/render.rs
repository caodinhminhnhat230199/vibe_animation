//! `render_frame` (P2c Call 13): a fresh instance at a pose, replayed by `vbie-raster`
//! and encoded as PNG.

use crate::preview::Preview;
use crate::{EditDocument, EditError};
use vbie_draw::Encoder;
use vbie_raster::MAX_SIDE;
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
    let pixmap = vbie_raster::render(out.as_bytes(), width, height).map_err(|e| render(&e))?;
    pixmap.encode_png().map_err(|e| render(&e))
}
