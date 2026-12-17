//! Layers (LAYER_BEGIN / LAYER_END) and images (DEFINE_IMAGE / IMAGE).

use super::*;
use vbie_draw::{BlendMode, ImageMime};

const RED: u32 = 0xffff0000;

fn full(e: &mut Encoder) {
    e.define_path(1, &rect_at(10.0, 10.0, 20.0, 20.0));
}

#[test]
fn layer_opacity_composites_once() {
    let mut e = Encoder::new();
    e.define_path(1, &rect_at(8.0, 10.0, 10.0, 10.0));
    e.define_path(2, &rect_at(12.0, 10.0, 10.0, 10.0));
    e.layer_begin(0.5, BlendMode::Normal);
    e.fill_solid(1, RED, FillRule::NonZero);
    e.fill_solid(2, RED, FillRule::NonZero);
    e.layer_end();
    let a = px(&draw(&e, 20, 20), 10, 10)[3];
    assert!((127..=128).contains(&a), "{a}");
}

#[test]
fn layer_multiply_blend() {
    let mut e = Encoder::new();
    full(&mut e);
    e.fill_solid(1, 0xff808080, FillRule::NonZero);
    e.layer_begin(1.0, BlendMode::Multiply);
    e.fill_solid(1, 0xff808080, FillRule::NonZero);
    e.layer_end();
    let p = px(&draw(&e, 20, 20), 10, 10);
    for c in &p[..3] {
        assert!((63..=65).contains(c), "{p:?}");
    }
}

#[test]
fn every_blend_mode_composites() {
    // Wire order is the tiny-skia order: each mode differs from its neighbor.
    let mut prev: Option<Vec<u8>> = None;
    for b in 0..12u8 {
        let mut e = Encoder::new();
        full(&mut e);
        e.fill_solid(1, 0xff4080c0, FillRule::NonZero);
        e.layer_begin(1.0, BlendMode::from_u8(b).unwrap());
        e.fill_solid(1, 0xffc08040, FillRule::NonZero);
        e.layer_end();
        let data = draw(&e, 20, 20).data().to_vec();
        assert_ne!(prev.as_ref(), Some(&data), "{b}");
        prev = Some(data);
    }
}

#[test]
fn layer_end_restores_transform_and_clip() {
    let mut e = Encoder::new();
    full(&mut e);
    e.define_path(2, &rect_at(0.5, 0.5, 1.0, 1.0));
    e.layer_begin(1.0, BlendMode::Normal);
    e.transform(Mat2D([1.0, 0.0, 0.0, 1.0, 100.0, 100.0]));
    e.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
    e.layer_end();
    e.fill_solid(1, BLUE, FillRule::NonZero);
    assert_eq!(px(&draw(&e, 20, 20), 10, 10)[3], 255);
}

#[test]
fn layer_composites_through_the_clip_at_begin() {
    let mut e = Encoder::new();
    full(&mut e);
    // Right edge at x = 10.5: pixel 10 is half covered.
    e.define_path(2, &rect_at(5.25, 10.0, 10.5, 20.0));
    e.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
    e.layer_begin(1.0, BlendMode::Normal);
    e.fill_solid(1, BLUE, FillRule::NonZero);
    // A RESTORE pops the layer like LAYER_END (one stack).
    e.restore();
    let p = draw(&e, 20, 20);
    assert_eq!(px(&p, 5, 10), BLUE_PX);
    assert_eq!(px(&p, 15, 10), [0, 0, 0, 0]);
    // The layer content is clipped (c = 1/2), then composited through the
    // clip at LAYER_BEGIN again: c² (ADR-0004 limitation; Canvas2D gives c).
    let a = px(&p, 10, 10)[3];
    assert!((63..=65).contains(&a), "{a}");
}

#[test]
fn layers_deeper_than_max_depth_act_as_save() {
    // `open` layers, then one at opacity 0: drawn only when it acts as SAVE.
    for (open, alpha) in [(31, 0), (32, 255)] {
        let mut e = Encoder::new();
        full(&mut e);
        for _ in 0..open {
            e.layer_begin(1.0, BlendMode::Normal);
        }
        e.layer_begin(0.0, BlendMode::Normal);
        e.fill_solid(1, RED, FillRule::NonZero);
        e.layer_end();
        assert_eq!(px(&draw(&e, 20, 20), 10, 10)[3], alpha, "{open}");
    }
}

#[test]
fn open_entries_are_closed_at_end() {
    let mut e = Encoder::new();
    full(&mut e);
    e.layer_begin(0.5, BlendMode::Normal);
    e.fill_solid(1, RED, FillRule::NonZero);
    let a = px(&draw(&e, 20, 20), 10, 10)[3];
    assert!((127..=128).contains(&a), "{a}");
}

#[test]
fn layer_opacity_is_clamped() {
    for (opacity, alpha) in [(f32::NAN, 0), (-1.0, 0), (7.0, 255)] {
        let mut e = Encoder::new();
        full(&mut e);
        e.layer_begin(opacity, BlendMode::Normal);
        e.fill_solid(1, RED, FillRule::NonZero);
        e.layer_end();
        assert_eq!(px(&draw(&e, 20, 20), 10, 10)[3], alpha, "{opacity}");
    }
}

/// 2 × 1 PNG: red, blue.
fn red_blue_png() -> Vec<u8> {
    let mut p = Pixmap::new(2, 1).unwrap();
    p.data_mut()
        .copy_from_slice(&[255, 0, 0, 255, 0, 0, 255, 255]);
    p.encode_png().unwrap()
}

fn draw_png(png: &[u8], rect: [f32; 4], opacity: f32) -> Pixmap {
    let mut e = Encoder::new();
    e.define_image(1, ImageMime::Png, png);
    e.image(1, rect, opacity);
    draw(&e, 20, 10)
}

#[test]
fn png_image_draws_stretched_bilinear() {
    let png = red_blue_png();
    let p = draw_png(&png, [0.0, 0.0, 20.0, 10.0], 1.0);
    assert!(px(&p, 1, 5)[0] >= 200, "{:?}", px(&p, 1, 5));
    assert!(px(&p, 18, 5)[2] >= 200, "{:?}", px(&p, 18, 5));
    let mid = px(&p, 10, 5);
    assert!(mid[0] >= 60 && mid[2] >= 60, "{mid:?}");
    let a = px(&draw_png(&png, [0.0, 0.0, 20.0, 10.0], 0.5), 1, 5)[3];
    assert!((127..=128).contains(&a), "{a}");
}

#[test]
fn hostile_image_values_are_skipped_or_clamped() {
    let png = red_blue_png();
    for rect in [
        [0.0, 0.0, 0.0, 10.0],
        [0.0, 0.0, 20.0, -1.0],
        [0.0, 0.0, f32::NAN, 10.0],
        // A non-finite rect is skipped.
        [f32::NAN, 0.0, 20.0, 10.0],
        [0.0, f32::NEG_INFINITY, 20.0, 10.0],
        [f32::NEG_INFINITY, 0.0, f32::INFINITY, 10.0],
        [0.0, 0.0, 20.0, f32::INFINITY],
    ] {
        assert!(blank(&draw_png(&png, rect, 1.0)), "{rect:?}");
    }
    assert!(blank(&draw_png(&png, [0.0, 0.0, 20.0, 10.0], f32::NAN)));
    let over = draw_png(&png, [0.0, 0.0, 20.0, 10.0], 3.0);
    assert_eq!(
        over.data(),
        draw_png(&png, [0.0, 0.0, 20.0, 10.0], 1.0).data()
    );
    // Unknown id.
    let mut e = Encoder::new();
    e.image(9, [0.0, 0.0, 20.0, 10.0], 1.0);
    assert!(blank(&draw(&e, 20, 10)));
}

fn fixtures() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

#[test]
fn images_fixture_draws_png_and_jpeg() {
    let bin = std::fs::read(fixtures().join("golden/images/t0000.bin")).unwrap();
    let p = render(&bin, 320, 160).unwrap();
    let jpeg = px(&p, 230, 25);
    assert_eq!(jpeg[3], 255);
    assert!(jpeg[0].abs_diff(jpeg[2]) < 40, "{jpeg:?}");
    let png = px(&p, 25, 45);
    assert!((125..=130).contains(&png[3]), "{png:?}");
    assert!(png[0] > png[2], "{png:?}");
}

#[test]
fn bad_image_bytes_are_skipped() {
    let bin = std::fs::read(fixtures().join("golden/contract/drawlist.bin")).unwrap();
    assert!(render(&bin, 64, 64).is_ok());
    for mime in [ImageMime::Png, ImageMime::Jpeg] {
        let mut e = Encoder::new();
        e.define_image(1, mime, &[0xFF, 0xD8, 0x89, 0x50]);
        e.image(1, [0.0, 0.0, 20.0, 10.0], 1.0);
        assert!(blank(&draw(&e, 20, 10)));
    }
}

#[test]
fn identical_define_image_keeps_image() {
    let png = red_blue_png();
    let mut e = Encoder::new();
    e.define_image(1, ImageMime::Png, &png);
    e.define_image(1, ImageMime::Png, &png);
    e.image(1, [0.0, 0.0, 20.0, 10.0], 1.0);
    assert!(px(&draw(&e, 20, 10), 1, 5)[0] >= 200);
    // Different bytes replace it, here with a decode failure.
    let mut only_bad = Encoder::new();
    only_bad.define_image(1, ImageMime::Png, &png);
    only_bad.define_image(1, ImageMime::Png, &png[..20]);
    only_bad.image(1, [0.0, 0.0, 20.0, 10.0], 1.0);
    assert!(blank(&draw(&only_bad, 20, 10)));
}

#[test]
fn oversized_images_are_skipped() {
    for (w, h, drawn) in [(4096, 1, true), (4097, 1, false), (1, 4097, false)] {
        let mut big = Pixmap::new(w, h).unwrap();
        big.fill(tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let p = draw_png(&big.encode_png().unwrap(), [0.0, 0.0, 20.0, 10.0], 1.0);
        assert_eq!(!blank(&p), drawn, "{w}x{h}");
    }
}

#[test]
fn effect_layer_filters_content_and_glow_preserves_the_source() {
    for effect in [vbie_draw::DrawEffect::Blur, vbie_draw::DrawEffect::Glow] {
        let mut e = Encoder::new();
        e.define_path(1, &rect_at(20.0, 20.0, 8.0, 8.0));
        e.effect_begin(0.5, BlendMode::Normal, effect, 2.0, 0xff0000ff);
        e.fill_solid(1, RED, FillRule::NonZero);
        e.layer_end();
        let image = draw(&e, 40, 40);
        assert_eq!(px(&image, 10, 20), [0, 0, 0, 0]);
        if effect == vbie_draw::DrawEffect::Blur {
            assert_eq!(px(&image, 15, 20), [50, 0, 0, 50]);
            assert_eq!(px(&image, 20, 20), [122, 0, 0, 122]);
        } else {
            assert_eq!(px(&image, 15, 20), [0, 0, 50, 50]);
            assert_eq!(px(&image, 20, 20), [128, 0, 0, 128]);
        }
    }
}

#[test]
fn effects_capture_outside_ancestor_clip_then_composite_through_it() {
    use vbie_draw::DrawEffect;
    for (effect, spill) in [
        (DrawEffect::Blur, [100, 0, 0, 100]),
        (DrawEffect::Glow, [0, 0, 100, 100]),
    ] {
        let mut e = Encoder::new();
        e.define_path(1, &rect_at(24.0, 20.0, 8.0, 8.0));
        e.define_path(2, &rect_at(10.0, 20.0, 20.0, 40.0));
        e.define_path(3, &rect_at(30.0, 6.0, 4.0, 4.0));
        e.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
        e.effect_begin(1.0, BlendMode::Normal, effect, 2.0, 0xff0000ff);
        // The opaque source touches the outside edge of the inherited clip.
        e.fill_solid(1, RED, FillRule::NonZero);
        e.layer_end();
        // The inherited clip also applies to subsequent commands.
        e.fill_solid(3, RED, FillRule::NonZero);
        let image = draw(&e, 40, 40);
        assert_eq!(px(&image, 19, 20), spill, "{effect:?}");
        assert_eq!(px(&image, 20, 20), [0; 4], "{effect:?}");
        assert_eq!(px(&image, 30, 6), [0; 4], "{effect:?}");
    }
}
