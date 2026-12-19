//! Hardware wgpu backend: parity with the reference raster, bounded hostile input, timings.
#![cfg(feature = "hardware")]
#![allow(clippy::expect_used, clippy::panic)]

mod common;

use std::hint::black_box;
use std::time::{Duration, Instant};

use common::render_fixture_draw_list;
use vbie_draw::{Encoder, FillRule, Mat2D, Path, Verb};
use vbie_gpu::{
    GpuBackend, GpuError, Pixmap, ReferenceGpuBackend, WgpuBackend, compile, render_with,
};

/// MSAA 4x quantizes edge coverage in quarter steps, and on sharp tips all four samples can
/// miss a sliver; observed maximum is 80. A half-pixel shift of a straight edge differs by ~128.
const MAX_CHANNEL_DIFF: u8 = 96;

/// The backend, or `None` (test skipped) when no adapter exists and `VBIE_REQUIRE_GPU` is unset.
fn backend() -> Option<WgpuBackend> {
    match WgpuBackend::new() {
        Ok(backend) => {
            eprintln!("GPU adapter: {:?}", backend.adapter_info());
            Some(backend)
        }
        Err(GpuError::AdapterUnavailable(error))
            if std::env::var_os("VBIE_REQUIRE_GPU").is_none() =>
        {
            eprintln!("GPU adapter unavailable: {error}");
            None
        }
        Err(error) => panic!("initialize hardware backend: {error}"),
    }
}

fn pixels(pixmap: &Pixmap) -> &[[u8; 4]] {
    pixmap.data().as_chunks::<4>().0
}

/// Largest channel difference, pixels differing by more than 12, and the reference's edge
/// pixels (those differing from a right or lower neighbour).
fn compare(actual: &Pixmap, expected: &Pixmap, w: u32) -> (u8, usize, usize) {
    let (a, e) = (pixels(actual), pixels(expected));
    let diff = |p: &[u8; 4], q: &[u8; 4]| {
        p.iter()
            .zip(q)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0)
    };
    let max = a.iter().zip(e).map(|(p, q)| diff(p, q)).max().unwrap_or(0);
    let w = w as usize;
    let edges = (0..e.len())
        .filter(|&i| (i % w + 1 < w && e[i] != e[i + 1]) || (i + w < e.len() && e[i] != e[i + w]))
        .count();
    let over = a.iter().zip(e).filter(|(p, q)| diff(p, q) > 12).count();
    (max, over, edges)
}

/// Every channel within `MAX_CHANNEL_DIFF`, and differences over 12 only as many as edge pixels.
fn assert_parity(name: &str, backend: &WgpuBackend, commands: &[u8], w: u32, h: u32) {
    let actual = render_with(backend, commands, w, h).expect("hardware render");
    let expected = vbie_raster::render(commands, w, h).expect("reference render");
    let (max, over, edges) = compare(&actual, &expected, w);
    eprintln!("{name}: max channel diff {max}, {over} pixels over 12, {edges} edge pixels");
    assert!(max <= MAX_CHANNEL_DIFF, "{name}: max channel diff {max}");
    assert!(
        over <= edges,
        "{name}: {over} pixels over 12 > {edges} edge pixels"
    );
}

fn polygon(points: &[[f32; 2]]) -> Path {
    let mut verbs = vec![Verb::Move];
    verbs.extend(std::iter::repeat_n(Verb::Line, points.len() - 1));
    verbs.push(Verb::Close);
    Path {
        verbs,
        points: points.to_vec(),
    }
}

fn star(cx: f32, cy: f32, r: f32) -> Path {
    let points: Vec<_> = (0..5)
        .map(|i| {
            let a = (i * 2 % 5) as f32 * std::f32::consts::TAU / 5.0 - std::f32::consts::FRAC_PI_2;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect();
    polygon(&points)
}

fn fill_list(paths: &[(Path, u32, FillRule)]) -> Vec<u8> {
    shifted_fill_list(paths, 0.0)
}

fn shifted_fill_list(paths: &[(Path, u32, FillRule)], dx: f32) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.transform(Mat2D([1.0, 0.0, 0.0, 1.0, dx, 0.0]));
    for (id, (path, argb, rule)) in paths.iter().enumerate() {
        enc.define_path(id as u32, path);
        enc.fill_solid(id as u32, *argb, *rule);
    }
    enc.as_bytes().to_vec()
}

fn unsupported(backend: &WgpuBackend, commands: &[u8], w: u32, h: u32) -> &'static str {
    match render_with(backend, commands, w, h) {
        Err(GpuError::Unsupported(reason)) => reason,
        other => panic!("expected Unsupported, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn parity_check_rejects_a_half_pixel_shift() {
    let square = [(
        polygon(&[[50.0, 50.0], [150.0, 50.0], [150.0, 150.0], [50.0, 150.0]]),
        0xff000000,
        FillRule::NonZero,
    )];
    let render =
        |dx| vbie_raster::render(&shifted_fill_list(&square, dx), 200, 200).expect("render");
    let (max, _, _) = compare(&render(0.5), &render(0.0), 200);
    assert!(max > MAX_CHANNEL_DIFF, "shifted max channel diff {max}");
}

#[test]
fn hardware_matches_reference_within_msaa_tolerance() {
    let Some(backend) = backend() else { return };
    for (fixture, time) in [("bounce", 0.5), ("bounce", 0.3), ("button", 0.5)] {
        let (commands, w, h) = render_fixture_draw_list(fixture, time);
        assert_parity(&format!("{fixture}@{time}"), &backend, &commands, w, h);
    }
    let overlap = fill_list(&[
        (
            polygon(&[[20.0, 30.0], [170.0, 10.5], [120.0, 180.0]]),
            0x80ff0000,
            FillRule::NonZero,
        ),
        (
            polygon(&[[40.0, 160.0], [60.3, 20.0], [190.0, 120.0]]),
            0x800000ff,
            FillRule::NonZero,
        ),
    ]);
    assert_parity("overlap", &backend, &overlap, 200, 200);
    let stars = fill_list(&[
        (star(100.0, 100.0, 90.0), 0xff10a050, FillRule::EvenOdd),
        (star(100.0, 100.0, 40.0), 0xc0f0c000, FillRule::NonZero),
    ]);
    assert_parity("stars", &backend, &stars, 200, 200);

    // An unbalanced Restore keeps the current transform, as in vbie-raster.
    let mut enc = Encoder::new();
    enc.define_path(
        0,
        &polygon(&[[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]]),
    );
    enc.transform(Mat2D([1.0, 0.0, 0.0, 1.0, 100.0, 100.0]));
    enc.restore();
    enc.fill_solid(0, 0xff000000, FillRule::NonZero);
    assert_parity("unbalanced restore", &backend, enc.as_bytes(), 200, 200);
}

#[test]
fn hardware_rejects_hostile_input_quickly_with_exact_reasons() {
    let Some(backend) = backend() else { return };
    let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let one = |path: Path| fill_list(&[(path, 0xff000000, FillRule::NonZero)]);

    assert_eq!(
        unsupported(&backend, &vec![0xff; 4 * 1024 * 1024 + 1], 1, 1),
        "draw list byte budget"
    );
    for (w, h) in [(2049, 1), (1, 2049), (0, 10)] {
        assert_eq!(
            unsupported(&backend, &[], w, h),
            "surface size outside 1..=2048"
        );
    }
    let (effects, w, h) = render_fixture_draw_list("multi-effects", 0.5);
    assert_eq!(unsupported(&backend, &effects, w, h), "draw command");

    let ring: Vec<[f32; 2]> = (0..257)
        .map(|i| [i as f32 % 100.0, (i / 100) as f32])
        .collect();
    assert_eq!(
        unsupported(&backend, &one(polygon(&ring)), 200, 200),
        "solid fill point budget"
    );
    let many: Vec<_> = (0..300)
        .map(|_| (polygon(&ring[..250]), 0xff000000, FillRule::NonZero))
        .collect();
    assert_eq!(
        unsupported(&backend, &fill_list(&many), 200, 200),
        "solid fill point budget"
    );
    for bad in [20000.0, f32::NAN, f32::INFINITY] {
        let mut points = square;
        points[2] = [bad, 10.0];
        assert_eq!(
            unsupported(&backend, &one(polygon(&points)), 200, 200),
            "path coordinates"
        );
    }
    let line_first = Path {
        verbs: vec![Verb::Line, Verb::Close],
        points: vec![[1.0, 1.0]],
    };
    assert_eq!(
        unsupported(&backend, &one(line_first), 200, 200),
        "path contour"
    );
    let extra = Path {
        verbs: vec![Verb::Move, Verb::Line],
        points: square.to_vec(),
    };
    assert_eq!(
        unsupported(&backend, &one(extra), 200, 200),
        "path point count"
    );

    // The most self-intersecting path the budget allows still renders in bounded time.
    // A {256/127} star polygon: every edge crosses almost every other edge.
    let zigzag: Vec<[f32; 2]> = (0..256)
        .map(|i| {
            let a = (i * 127 % 256) as f32 * std::f32::consts::TAU / 256.0;
            [1024.0 + 1000.0 * a.cos(), 1024.0 + 1000.0 * a.sin()]
        })
        .collect();
    let start = Instant::now();
    let result = render_with(
        &backend,
        &fill_list(&[(polygon(&zigzag), 0xff000000, FillRule::EvenOdd)]),
        2048,
        2048,
    );
    let elapsed = start.elapsed();
    eprintln!("zigzag: {:?} in {elapsed:?}", result.as_ref().map(|_| ()));
    // About 0.09 s in release and 1.1 s in debug on an Apple M2 Pro; headroom for busy machines.
    let limit = Duration::from_secs(if cfg!(debug_assertions) { 6 } else { 1 });
    assert!(elapsed < limit, "zigzag took {elapsed:?}");
}

#[test]
#[ignore = "release timing of complete frames on local graphics hardware"]
fn hardware_replay_timings() {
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
