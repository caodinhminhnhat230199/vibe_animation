//! Isolated GPU draw-list compiler, WGSL shader library, and reference-parity backend.
//!
//! No runtime crate may depend on `vbie-gpu` (`scripts/check-layers.sh` enforces this).

pub mod backend;
pub mod compiler;
pub mod shaders;

pub use backend::{GpuBackend, ReferenceGpuBackend, render_with};
pub use compiler::{GpuBatch, GpuEffectPass, GpuPass, GpuPlan, GpuShaderKind, compile};
pub use vbie_raster::Pixmap;

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error(transparent)]
    Decode(#[from] vbie_draw::DecodeError),
    #[error(transparent)]
    Raster(#[from] vbie_raster::RasterError),
}

/// Compiles the draw list to a GPU pass graph and renders it with `ReferenceGpuBackend`.
pub fn render(draw_list: &[u8], width: u32, height: u32) -> Result<Pixmap, GpuError> {
    render_with(&ReferenceGpuBackend, draw_list, width, height)
}
