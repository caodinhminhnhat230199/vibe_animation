//! `render_frame` (P2c Call 13): a fresh instance at a pose, replayed by `vbie-raster`
//! and encoded as PNG.

use crate::preview::Preview;
use crate::{EditDocument, EditError};
use vbie_draw::Encoder;
use vbie_raster::MAX_SIDE;
use vbie_runtime::{Fit, Instance, Viewport};

pub(crate) fn frame(
    doc: &EditDocument,
    preview: &mut Preview,
    (animation, time): (Option<u32>, f32),
    width: u32,
    height: u32,
) -> Result<Vec<u8>, EditError> {
    let sides = 1..=MAX_SIDE;
    if !sides.contains(&width) || !sides.contains(&height) {
        let size = format!("size {width}x{height} is outside 1..={MAX_SIDE}");
        return Err(EditError::Render(size));
    }
    let pose = preview.pose(doc, animation, time)?;
    let file = preview.file(doc.document()).ok_or(EditError::NoArtboard)?;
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
