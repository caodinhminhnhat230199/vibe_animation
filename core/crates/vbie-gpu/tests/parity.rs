#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;
use vbie_draw::Encoder;
use vbie_gpu::{GpuBackend, ReferenceGpuBackend, compile, render, shaders};
use vbie_runtime::{File, Fit, Instance, Viewport};

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures")
        .join(format!("{name}.vbie.json"))
}

fn render_fixture_draw_list(name: &str, time: f32) -> (Vec<u8>, u32, u32) {
    let bytes = std::fs::read(fixture_path(name)).expect("read fixture");
    let file = Arc::new(File::from_bytes(&bytes).expect("parse fixture"));
    let (width, height) = file.artboard_size(0).expect("artboard size");
    let mut inst = Instance::new(file, None, None).expect("instance");
    inst.advance(time);
    let mut enc = Encoder::new();
    inst.draw(
        Viewport {
            width,
            height,
            fit: Fit::Contain,
        },
        &mut enc,
    );
    (
        enc.as_bytes().to_vec(),
        width.max(1.0) as u32,
        height.max(1.0) as u32,
    )
}

#[test]
fn compiled_gpu_plan_matches_reference_raster_pixels() {
    for fixture in ["bounce", "kitchen-sink", "multi-effects"] {
        let (draw_list, w, h) = render_fixture_draw_list(fixture, 0.5);
        let plan = compile(&draw_list).expect("compile gpu plan");
        assert!(
            plan.total_batches > 0,
            "fixture {fixture} should emit at least one GPU batch"
        );
        if fixture == "multi-effects" {
            assert!(
                plan.total_effect_ops > 0,
                "multi-effects should emit GPU effect passes"
            );
        }

        let gpu_pix = render(&draw_list, w, h).expect("gpu parity render");
        let ref_pix = vbie_raster::render(&draw_list, w, h).expect("reference raster render");
        assert_eq!(gpu_pix.data(), ref_pix.data(), "pixel diff on {fixture}");
    }
}

#[test]
fn wgsl_shaders_and_error_guards_are_valid() {
    let all = shaders::all_shaders();
    assert_eq!(all.len(), 4);
    for (name, src) in all {
        assert!(
            src.contains("@group(0)") && (src.contains("@fragment") || src.contains("@compute")),
            "shader {name} missing entry point"
        );
    }

    assert_eq!(ReferenceGpuBackend.name(), "reference-parity");
    assert!(compile(&[0xff]).is_err());
    assert!(render(&[], 0, 100).is_err());
}
