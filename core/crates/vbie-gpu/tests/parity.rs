#![allow(clippy::expect_used)]

mod common;

use common::render_fixture_draw_list;
use vbie_gpu::{GpuBackend, ReferenceGpuBackend, compile, render, shaders};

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
