//! Reference renderer: replays a draw list v1 to RGBA with tiny-skia
//! following the ADR-0004 replay rules. Its pixels are the image goldens the
//! Web and Flutter replays are compared against.

mod image;
mod layer;
mod mask;
mod mesh;
mod mip;
mod paint;
mod replay;

pub use image::{MAX_IMAGE_SIDE, decode_image};
pub use tiny_skia::{IntRect, Pixmap};

/// Largest accepted width or height.
pub const MAX_SIDE: u32 = 8192;

#[derive(Debug, thiserror::Error)]
pub enum RasterError {
    #[error(transparent)]
    Decode(#[from] vbie_draw::DecodeError),
    #[error("size {width}x{height} is outside 1..={MAX_SIDE}")]
    Size { width: u32, height: u32 },
}

/// Replays a whole draw list (decoded first; Rust decoding is all-or-nothing) per ADR-0004.
pub fn render(draw_list: &[u8], width: u32, height: u32) -> Result<Pixmap, RasterError> {
    let size_err = RasterError::Size { width, height };
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return Err(size_err);
    }
    let commands = vbie_draw::decode(draw_list)?;
    let pixmap = Pixmap::new(width, height).ok_or(size_err)?;
    Ok(replay::replay(&commands, pixmap))
}
