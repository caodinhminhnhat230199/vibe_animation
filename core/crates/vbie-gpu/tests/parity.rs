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

#[cfg(feature = "hardware")]
#[test]
fn hardware_replays_solid_fixtures_with_reference_coverage() {
    use vbie_gpu::{GpuError, WgpuBackend, render_with};

    let backend = match WgpuBackend::new() {
        Ok(backend) => backend,
        Err(GpuError::AdapterUnavailable(error))
            if std::env::var_os("VBIE_REQUIRE_GPU").is_none() =>
        {
            eprintln!("GPU adapter unavailable: {error}");
            return;
        }
        Err(error) => panic!("initialize hardware backend: {error}"),
    };
    eprintln!("GPU adapter: {:?}", backend.adapter_info());
    for fixture in ["bounce", "button"] {
        let (commands, w, h) = render_fixture_draw_list(fixture, 0.5);
        let actual = render_with(&backend, &commands, w, h).expect("hardware render");
        let expected = vbie_raster::render(&commands, w, h).expect("reference render");
        let outline_differences = actual
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(expected.data().as_chunks::<4>().0.iter())
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(&a, &b)| a.abs_diff(b) > 12))
            .count();
        assert!(
            outline_differences <= (w * h / 100) as usize,
            "{fixture}: {outline_differences} pixels outside coverage tolerance"
        );
        assert_eq!(actual.pixel(w / 2, h / 2), expected.pixel(w / 2, h / 2));
    }

    assert!(matches!(
        render_with(&backend, &vec![0xff; 4 * 1024 * 1024 + 1], 1, 1),
        Err(GpuError::Unsupported("draw list byte budget"))
    ));
    assert!(matches!(
        render_with(&backend, &[], 2049, 1),
        Err(GpuError::Unsupported(_))
    ));
    let (commands, w, h) = render_fixture_draw_list("multi-effects", 0.5);
    assert!(matches!(
        render_with(&backend, &commands, w, h),
        Err(GpuError::Unsupported(_))
    ));
}

#[cfg(feature = "hardware")]
#[test]
#[ignore = "release timing of complete frames on local graphics hardware"]
fn hardware_replay_timings() {
    use std::hint::black_box;
    use std::time::Instant;
    use vbie_gpu::{WgpuBackend, render_with};

    let hardware = WgpuBackend::new().expect("hardware adapter");
    eprintln!("GPU adapter: {:?}", hardware.adapter_info());
    for name in ["bounce", "button"] {
        let (commands, w, h) = render_fixture_draw_list(name, 0.5);
        let measure = |backend: &dyn GpuBackend| {
            let plan = compile(&commands).expect("compile fixture");
            let mut samples = Vec::new();
            for i in 0..110 {
                let start = Instant::now();
                black_box(
                    backend
                        .execute(&plan, &commands, w, h)
                        .expect("render frame"),
                );
                if i >= 10 {
                    samples.push(start.elapsed().as_secs_f64() * 1000.0);
                }
            }
            samples.sort_by(f64::total_cmp);
            eprintln!(
                "{name} {}: median {:.3} ms, p90 {:.3} ms",
                backend.name(),
                samples[49],
                samples[89],
            );
        };
        black_box(render_with(&hardware, &commands, w, h).expect("parity fixture"));
        measure(&ReferenceGpuBackend);
        measure(&hardware);
    }
}
