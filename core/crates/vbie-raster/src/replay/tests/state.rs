//! Transform, save stack, clip and path-map state.

use super::*;

/// The 0..4 square at the origin.
fn square() -> Path {
    rect_at(2.0, 2.0, 4.0, 4.0)
}

const fn translate(x: f32, y: f32) -> Mat2D {
    Mat2D([1.0, 0.0, 0.0, 1.0, x, y])
}

const fn scale(sx: f32, sy: f32) -> Mat2D {
    Mat2D([sx, 0.0, 0.0, sy, 0.0, 0.0])
}

#[test]
fn transforms_apply_last_first() {
    let mut e = Encoder::new();
    e.define_path(1, &square());
    e.transform(translate(10.0, 0.0));
    e.transform(scale(2.0, 2.0));
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 17, 7), BLUE_PX);
    assert_eq!(px(&p, 9, 1), [0, 0, 0, 0]);
}

#[test]
fn restore_restores_the_ctm() {
    let mut e = Encoder::new();
    e.define_path(1, &square());
    e.save();
    e.transform(translate(10.0, 0.0));
    e.restore();
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 1, 1), BLUE_PX);
    assert_eq!(px(&p, 11, 1), [0, 0, 0, 0]);
}

#[test]
fn gradient_geometry_is_in_ctm_space() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(5.0, 0.5, 10.0, 1.0));
    e.transform(scale(2.0, 1.0));
    let stops = [stop(0.0, 0xff0000ff), stop(1.0, 0xffff0000)];
    e.fill_linear(1, FillRule::NonZero, [0.0, 0.0], [10.0, 0.0], &stops);
    // Device x 10.5 is local 5.25: t = 0.525.
    assert_eq!(px(&draw(&e, 20, 1), 10, 0), [134, 0, 121, 255]);
}

#[test]
fn clip_matrix_composes_after_the_ctm() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(0.0, 0.0, 100.0, 100.0));
    e.define_path(2, &square());
    e.transform(scale(2.0, 2.0));
    // ctm · m puts the clip at device x 4..12 (m · ctm would be 2..10).
    e.clip_path(2, FillRule::NonZero, translate(2.0, 0.0));
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 11, 3), BLUE_PX);
    assert_eq!(px(&p, 3, 3), [0, 0, 0, 0]);
    assert_eq!(px(&p, 11, 9), [0, 0, 0, 0]);
}

#[test]
fn nested_clip_does_not_touch_the_saved_clip() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
    e.define_path(2, &rect_at(5.0, 10.0, 10.0, 20.0));
    e.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
    e.save();
    e.clip_path(
        2,
        FillRule::NonZero,
        Mat2D([0.0, 1.0, -1.0, 0.0, 20.0, 0.0]),
    );
    e.restore();
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 5, 15), BLUE_PX);
    assert_eq!(px(&p, 15, 5), [0, 0, 0, 0]);
}

#[test]
fn define_on_a_known_id_replaces_it() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(5.0, 10.0, 10.0, 20.0));
    e.define_path(1, &rect_at(15.0, 10.0, 10.0, 20.0));
    e.fill_solid(1, BLUE, FillRule::NonZero);
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 15, 10), BLUE_PX);
    assert_eq!(px(&p, 5, 10), [0, 0, 0, 0]);
}

#[test]
fn clip_with_a_non_finite_matrix_is_skipped() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for i in 0..6 {
            let mut m = Mat2D::IDENTITY;
            m.0[i] = bad;
            let mut e = Encoder::new();
            e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
            e.define_path(2, &square());
            e.clip_path(2, FillRule::NonZero, m);
            e.fill_solid(1, BLUE, FillRule::NonZero);
            let p = draw(&e, 20, 20);
            assert_eq!(px(&p, 15, 15), BLUE_PX, "{bad} at {i}");
        }
    }
}
