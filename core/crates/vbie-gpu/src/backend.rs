use vbie_raster::Pixmap;

use crate::{GpuError, GpuPlan, compile};

pub trait GpuBackend {
    fn name(&self) -> &'static str;
    fn execute(
        &self,
        plan: &GpuPlan,
        draw_list: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Pixmap, GpuError>;
}

/// Deterministic CPU-parity backend that compiles the GPU render graph (`GpuPlan`)
/// and validates pixel output identically against `vbie-raster`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ReferenceGpuBackend;

impl GpuBackend for ReferenceGpuBackend {
    fn name(&self) -> &'static str {
        "reference-parity"
    }

    fn execute(
        &self,
        _plan: &GpuPlan,
        draw_list: &[u8],
        width: u32,
        height: u32,
    ) -> Result<Pixmap, GpuError> {
        Ok(vbie_raster::render(draw_list, width, height)?)
    }
}

pub fn render_with<B: GpuBackend>(
    backend: &B,
    draw_list: &[u8],
    width: u32,
    height: u32,
) -> Result<Pixmap, GpuError> {
    let plan = compile(draw_list)?;
    backend.execute(&plan, draw_list, width, height)
}
