mod layers;
mod state;

use crate::{RasterError, render};
use tiny_skia::Pixmap;
use vbie_draw::{
    DecodeError, Encoder, FillRule, GradientStop, Mat2D, Paint, Path, StrokeCap, StrokeJoin,
    StrokeStyle, Verb,
};

/// Premultiplied RGBA of one pixel.
fn px(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let c = p.pixel(x, y).unwrap();
    [c.red(), c.green(), c.blue(), c.alpha()]
}

fn blank(p: &Pixmap) -> bool {
    p.data().iter().all(|b| *b == 0)
}

fn draw(e: &Encoder, w: u32, h: u32) -> Pixmap {
    render(e.as_bytes(), w, h).unwrap()
}

/// `w` × `h` rectangle centered at (`cx`, `cy`).
fn rect_at(cx: f32, cy: f32, w: f32, h: f32) -> Path {
    let mut p = Path::rect(w, h);
    p.points
        .iter_mut()
        .for_each(|[x, y]| (*x, *y) = (*x + cx, *y + cy));
    p
}

fn stop(position: f32, argb: u32) -> GradientStop {
    GradientStop { position, argb }
}

fn style(thickness: f32, cap: StrokeCap) -> StrokeStyle {
    StrokeStyle {
        thickness,
        cap,
        join: StrokeJoin::Miter,
        miter_limit: 4.0,
    }
}

const BLUE: u32 = 0xff3b5bdb;

#[test]
fn fills_solid_rect() {
    let mut e = Encoder::new();
    e.define_path(1, &Path::rect(10.0, 10.0));
    e.save();
    e.transform(Mat2D([1.0, 0.0, 0.0, 1.0, 10.0, 10.0]));
    e.fill_solid(1, BLUE, FillRule::NonZero);
    e.restore();
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 10, 10), [0x3b, 0x5b, 0xdb, 0xff]);
    assert_eq!(px(&p, 1, 1), [0, 0, 0, 0]);
}

#[test]
fn evenodd_leaves_the_hole() {
    let mut path = rect_at(15.0, 15.0, 20.0, 20.0);
    let inner = rect_at(15.0, 15.0, 10.0, 10.0);
    path.verbs.extend(inner.verbs);
    path.points.extend(inner.points);
    for (rule, hole) in [(FillRule::EvenOdd, 0), (FillRule::NonZero, 255)] {
        let mut e = Encoder::new();
        e.define_path(1, &path);
        e.fill_solid(1, BLUE, rule);
        let p = draw(&e, 30, 30);
        assert_eq!(px(&p, 15, 15)[3], hole, "{rule:?}");
        assert_eq!(px(&p, 7, 15)[3], 255, "{rule:?}");
    }
}

fn linear_strip(stops: &[GradientStop]) -> Pixmap {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(50.0, 0.5, 100.0, 1.0));
    e.fill_linear(1, FillRule::NonZero, [25.0, 0.0], [75.0, 0.0], stops);
    draw(&e, 100, 1)
}

#[test]
fn linear_gradient_pads_and_interpolates_unpremultiplied() {
    let p = linear_strip(&[stop(0.0, 0x00ff0000), stop(1.0, 0xff0000ff)]);
    assert_eq!(px(&p, 10, 0), [0, 0, 0, 0]);
    assert_eq!(px(&p, 90, 0), [0, 0, 255, 255]);
    // t = 0.51: unpremultiplied (125, 0, 130, 130) → premultiplied red 64
    // (premultiplied interpolation would give 0).
    assert_eq!(px(&p, 50, 0), [64, 0, 67, 130]);
}

#[test]
fn radial_gradient_center_and_pad() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(20.0, 20.0, 40.0, 40.0));
    let stops = [stop(0.0, 0xffffffff), stop(1.0, 0xff000000)];
    e.fill_radial(1, FillRule::NonZero, [20.0, 20.0], 10.0, &stops);
    let p = draw(&e, 40, 40);
    // Pixel centers sample at +0.5: (20.5, 20.5) is √0.5 from the center,
    // t = 0.0707, 255 · (1 − t) = 237 (the brief's ≥ 240 is unreachable).
    assert_eq!(px(&p, 20, 20), [237, 237, 237, 255]);
    assert_eq!(px(&p, 19, 19), [237, 237, 237, 255]);
    assert_eq!(px(&p, 2, 2), [0, 0, 0, 255]);
}

fn stroked_line(style: &StrokeStyle, paint: &Paint) -> Pixmap {
    let line = Path {
        verbs: vec![Verb::Move, Verb::Line],
        points: vec![[5.0, 10.0], [15.0, 10.0]],
    };
    let mut e = Encoder::new();
    e.define_path(1, &line);
    e.stroke(1, style, paint);
    draw(&e, 20, 20)
}

#[test]
fn stroke_cap_and_zero_thickness() {
    let solid = Paint::Solid(BLUE);
    let butt = stroked_line(&style(4.0, StrokeCap::Butt), &solid);
    assert_eq!(px(&butt, 16, 10)[3], 0);
    assert_eq!(px(&butt, 10, 10)[3], 255);
    let square = stroked_line(&style(4.0, StrokeCap::Square), &solid);
    assert_eq!(px(&square, 16, 10)[3], 255);
    assert!(blank(&stroked_line(&style(0.0, StrokeCap::Square), &solid)));
}

#[test]
fn stroke_takes_gradient_paint() {
    let stops = vec![stop(0.0, 0xffff0000), stop(1.0, 0xff0000ff)];
    let linear = Paint::Linear {
        start: [5.0, 0.0],
        end: [15.0, 0.0],
        stops: stops.clone(),
    };
    let p = stroked_line(&style(4.0, StrokeCap::Butt), &linear);
    // x 5.5 → t 0.05, x 14.5 → t 0.95.
    assert_eq!(px(&p, 5, 10), [242, 0, 13, 255]);
    assert_eq!(px(&p, 14, 10), [13, 0, 242, 255]);
    let radial = Paint::Radial {
        center: [5.0, 10.0],
        radius: 10.0,
        stops,
    };
    let p = stroked_line(&style(4.0, StrokeCap::Butt), &radial);
    // (5.5, 10.5) → t 0.071, (14.5, 10.5) → t 0.951.
    assert_eq!(px(&p, 5, 10), [237, 0, 18, 255]);
    assert_eq!(px(&p, 14, 10), [12, 0, 243, 255]);
}

#[test]
fn clip_intersects_and_restore_drops_it() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    e.define_path(2, &rect_at(5.0, 10.0, 10.0, 20.0));
    e.save();
    e.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 15, 10)[3], 0);
    assert_eq!(px(&p, 5, 10)[3], 255);

    // A second clip (the left half rotated to the top half) intersects.
    let mut top = Encoder::new();
    top.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    top.define_path(2, &rect_at(5.0, 10.0, 10.0, 20.0));
    top.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
    top.clip_path(
        2,
        FillRule::NonZero,
        Mat2D([0.0, 1.0, -1.0, 0.0, 20.0, 0.0]),
    );
    top.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&top, 20, 20);
    assert_eq!(px(&p, 5, 15)[3], 0);
    assert_eq!(px(&p, 5, 5)[3], 255);
    assert_eq!(px(&p, 15, 5)[3], 0);

    e.restore();
    e.fill_solid(1, BLUE, FillRule::NonZero);
    assert_eq!(px(&draw(&e, 20, 20), 15, 10)[3], 255);
}

#[test]
fn path_lifecycle() {
    let mut e = Encoder::new();
    e.fill_solid(1, BLUE, FillRule::NonZero);
    assert!(blank(&draw(&e, 20, 20)));
    e.update_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    e.fill_solid(1, BLUE, FillRule::NonZero);
    assert_eq!(px(&draw(&e, 20, 20), 10, 10)[3], 255);
    e.clear();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    e.free_path(1);
    e.fill_solid(1, BLUE, FillRule::NonZero);
    e.clip_path(1, FillRule::NonZero, Mat2D::IDENTITY);
    e.stroke(1, &style(4.0, StrokeCap::Butt), &Paint::Solid(BLUE));
    assert!(blank(&draw(&e, 20, 20)));
}

#[test]
fn unbalanced_restore_is_noop() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    e.restore();
    e.restore();
    e.fill_solid(1, BLUE, FillRule::NonZero);
    e.save();
    assert_eq!(px(&draw(&e, 20, 20), 10, 10)[3], 255);
}

#[test]
fn short_points_path_builds_prefix() {
    let path = Path {
        verbs: vec![Verb::Move, Verb::Line, Verb::Line, Verb::Cubic],
        points: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [1.0, 19.0]],
    };
    let mut e = Encoder::new();
    e.define_path(1, &path);
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 18, 5)[3], 255);
    assert_eq!(px(&p, 2, 17)[3], 0);

    // A path with no drawable geometry is defined but empty: paints skip it.
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    let moves_only = Path {
        verbs: vec![Verb::Move, Verb::Close, Verb::Line],
        points: vec![[0.0, 0.0]],
    };
    e.define_path(1, &moves_only);
    e.fill_solid(1, BLUE, FillRule::NonZero);
    assert!(blank(&draw(&e, 20, 20)));
}

#[test]
fn hostile_values_are_skipped_or_clamped() {
    let solid = Paint::Solid(BLUE);
    assert!(blank(&stroked_line(
        &style(f32::NAN, StrokeCap::Butt),
        &solid
    )));
    assert!(blank(&stroked_line(&style(-1.0, StrokeCap::Butt), &solid)));
    let inf = style(f32::INFINITY, StrokeCap::Butt);
    assert!(blank(&stroked_line(&inf, &solid)));
    assert!(blank(&linear_strip(&[stop(0.0, BLUE)])));

    let mut e = Encoder::new();
    e.define_path(1, &rect_at(20.0, 20.0, 40.0, 40.0));
    let stops = [stop(0.0, 0xffffffff), stop(1.0, 0xff000000)];
    e.fill_radial(1, FillRule::NonZero, [20.0, 20.0], -1.0, &stops);
    e.fill_radial(1, FillRule::NonZero, [20.0, 20.0], f32::NAN, &stops);
    e.fill_radial(1, FillRule::NonZero, [20.0, 20.0], 10.0, &stops[..1]);
    assert!(blank(&draw(&e, 40, 40)));

    let clamped = linear_strip(&[stop(f32::NAN, 0x00ff0000), stop(7.0, 0xff0000ff)]);
    let exact = linear_strip(&[stop(0.0, 0x00ff0000), stop(1.0, 0xff0000ff)]);
    assert_eq!(clamped.data(), exact.data());

    // miterLimit < 1 is 1 (a bevel), NaN is 4.
    let corner = Path {
        verbs: vec![Verb::Move, Verb::Line, Verb::Line],
        points: vec![[2.0, 18.0], [10.0, 2.0], [18.0, 18.0]],
    };
    let stroke_corner = |miter_limit: f32, join: StrokeJoin| {
        let mut e = Encoder::new();
        e.define_path(1, &corner);
        let s = StrokeStyle {
            thickness: 2.0,
            cap: StrokeCap::Butt,
            join,
            miter_limit,
        };
        e.stroke(1, &s, &solid);
        draw(&e, 20, 20)
    };
    let bevel = stroke_corner(4.0, StrokeJoin::Bevel);
    assert_eq!(stroke_corner(0.5, StrokeJoin::Miter).data(), bevel.data());
    let miter = stroke_corner(4.0, StrokeJoin::Miter);
    assert_ne!(miter.data(), bevel.data());
    for limit in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let data = stroke_corner(limit, StrokeJoin::Miter);
        assert_eq!(data.data(), miter.data(), "{limit}");
    }
    assert_ne!(stroke_corner(1.0, StrokeJoin::Round).data(), bevel.data());
}

#[test]
fn size_and_decode_errors() {
    assert!(matches!(render(&[], 0, 10), Err(RasterError::Size { .. })));
    assert!(matches!(
        render(&[], 8193, 1),
        Err(RasterError::Size { .. })
    ));
    assert!(render(&[], 8192, 1).is_ok());
    let err = render(&[0x7f], 1, 1).unwrap_err();
    assert!(matches!(
        err,
        RasterError::Decode(DecodeError::UnknownOpcode {
            offset: 0,
            opcode: 0x7f
        })
    ));
    assert_eq!(err.to_string(), "unknown opcode 0x7f at offset 0");
    assert_eq!(
        RasterError::Size {
            width: 0,
            height: 10
        }
        .to_string(),
        "size 0x10 is outside 1..=8192"
    );
}

const BLUE_PX: [u8; 4] = [0x3b, 0x5b, 0xdb, 0xff];

#[test]
fn empty_path_clips_everything() {
    let lone_move = Path {
        verbs: vec![Verb::Move, Verb::Line],
        points: vec![[0.0, 0.0]],
    };
    // Bounds wider than f32::MAX.
    let huge = Path {
        verbs: vec![Verb::Move, Verb::Line, Verb::Line, Verb::Close],
        points: vec![[-3e38, -3e38], [3e38, -3e38], [3e38, 3e38]],
    };
    for empty in [lone_move, huge] {
        for clip_first in [false, true] {
            let mut e = Encoder::new();
            e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
            e.define_path(2, &empty);
            e.save();
            if clip_first {
                e.clip_path(1, FillRule::NonZero, Mat2D::IDENTITY);
            }
            e.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
            e.fill_solid(1, BLUE, FillRule::NonZero);
            e.stroke(2, &style(4.0, StrokeCap::Butt), &Paint::Solid(BLUE));
            assert!(blank(&draw(&e, 20, 20)), "{empty:?} {clip_first}");
            e.restore();
            e.fill_solid(1, BLUE, FillRule::NonZero);
            assert_eq!(px(&draw(&e, 20, 20), 10, 10), BLUE_PX);
        }
    }
}

#[test]
fn degenerate_gradients_are_a_solid_of_the_last_stop() {
    // Unsorted on purpose: the last stop after sorting is blue.
    let stops = [stop(1.0, 0xff0000ff), stop(0.0, 0xffff0000)];
    for radius in [1.0 / 65536.0, 1.0 / 32768.0] {
        let mut e = Encoder::new();
        e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
        e.fill_radial(1, FillRule::NonZero, [10.0, 10.0], radius, &stops);
        let p = draw(&e, 20, 20);
        assert_eq!(px(&p, 10, 10), [0, 0, 255, 255], "{radius}");
        assert_eq!(px(&p, 0, 0), [0, 0, 255, 255], "{radius}");
    }
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    e.fill_linear(1, FillRule::NonZero, [5.0, 5.0], [5.0, 5.0], &stops);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 0, 0), [0, 0, 255, 255]);
    assert_eq!(px(&p, 19, 19), [0, 0, 255, 255]);
}

#[test]
fn stops_are_stable_sorted_by_clamped_position() {
    let (red, blue) = (0xffff0000, 0xff0000ff);
    let want = linear_strip(&[
        stop(0.0, red),
        stop(0.5, red),
        stop(0.5, blue),
        stop(1.0, blue),
    ]);
    let shuffled = [
        stop(1.0, blue),
        stop(0.5, red),
        stop(0.5, blue),
        stop(0.0, red),
    ];
    assert_eq!(linear_strip(&shuffled).data(), want.data());
    let clamped = linear_strip(&[stop(5.0, blue), stop(-1.0, red)]);
    assert_eq!(
        clamped.data(),
        linear_strip(&[stop(0.0, red), stop(1.0, blue)]).data()
    );
}

#[test]
fn non_finite_gradient_geometry_is_skipped() {
    let stops = [stop(0.0, 0xffff0000), stop(1.0, 0xff0000ff)];
    let (inf, nan) = (f32::INFINITY, f32::NAN);
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    for (start, end) in [
        ([inf, 0.0], [inf, 0.0]),
        ([nan, 0.0], [1.0, 0.0]),
        ([0.0, 0.0], [0.0, inf]),
    ] {
        e.fill_linear(1, FillRule::NonZero, start, end, &stops);
    }
    for (center, radius) in [([inf, 0.0], 1e-6), ([0.0, nan], 5.0), ([0.0, 0.0], inf)] {
        e.fill_radial(1, FillRule::NonZero, center, radius, &stops);
    }
    assert!(blank(&draw(&e, 20, 20)));
}
