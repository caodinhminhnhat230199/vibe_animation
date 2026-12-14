//! Alpha & luminance mask conversion and masked compositing for `vbie-raster`.

use tiny_skia::{Color, Mask, MaskType, Pixmap, PixmapPaint, Transform};
use vbie_draw::DrawMaskMode;

/// Returns a transparent pixmap matching `pixmap`'s dimensions (infallible).
pub(crate) fn blank_like(pixmap: &Pixmap) -> Pixmap {
    let mut p = pixmap.clone();
    p.fill(Color::TRANSPARENT);
    p
}

/// Converts a premultiplied RGBA mask surface into a 1-channel coverage `Mask`
/// matching W3C CSS Masking (`alpha` or Rec.709 premultiplied `luminance`, plus optional invert).
pub(crate) fn into_mask(pixmap: Pixmap, mode: DrawMaskMode) -> Mask {
    let (luminance, invert) = match mode {
        DrawMaskMode::Alpha => (false, false),
        DrawMaskMode::Luminance => (true, false),
        DrawMaskMode::AlphaInverted => (false, true),
        DrawMaskMode::LuminanceInverted => (true, true),
    };
    let mut mask = Mask::from_pixmap(pixmap.as_ref(), MaskType::Alpha);
    for (px, dst) in pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(mask.data_mut().iter_mut())
    {
        let cov = if luminance {
            // Pixmap stores premultiplied RGB: (0.2126*r + 0.7152*g + 0.0722*b) * a automatically.
            (0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]))
                .round()
                .clamp(0.0, 255.0) as u8
        } else {
            px[3]
        };
        *dst = if invert { 255 - cov } else { cov };
    }
    mask
}

/// Composites `content` onto `parent` through `mask`, intersected with `clip` when active.
pub(crate) fn composite_masked(
    parent: &mut Pixmap,
    content: &Pixmap,
    mut mask: Mask,
    clip: Option<&Mask>,
) {
    if let Some(clip) = clip {
        for (m, &c) in mask.data_mut().iter_mut().zip(clip.data().iter()) {
            *m = ((u16::from(*m) * u16::from(c) + 127) / 255) as u8;
        }
    }
    parent.draw_pixmap(
        0,
        0,
        content.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&mask),
    );
}

#[cfg(test)]
mod tests {
    use crate::render;
    use vbie_draw::{DrawMaskMode, Encoder, FillRule, Mat2D, Path};

    fn px(pix: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 4] {
        let p = pix.pixel(x, y).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    }

    #[test]
    fn alpha_and_inverted_alpha_mask_pixels() {
        for (mode, inside_expect, outside_expect) in [
            (DrawMaskMode::Alpha, (128, 128), (0, 0)),
            (DrawMaskMode::AlphaInverted, (127, 127), (255, 255)),
        ] {
            let mut e = Encoder::new();
            e.define_path(1, &Path::rect(4.0, 4.0));
            e.define_path(2, &Path::rect(10.0, 10.0));
            e.mask_begin(mode);
            e.save();
            e.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
            e.fill_solid(1, 0x80ff_ffff, FillRule::NonZero);
            e.restore();
            e.mask_content();
            e.save();
            e.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
            e.fill_solid(2, 0xffff_0000, FillRule::NonZero);
            e.restore();
            e.mask_end();
            let pix = render(e.as_bytes(), 10, 10).unwrap();
            let inside = px(&pix, 5, 5);
            let outside = px(&pix, 1, 1);
            assert!(
                (inside[0] as i32 - inside_expect.0).abs() <= 1
                    && (inside[3] as i32 - inside_expect.1).abs() <= 1,
                "mode={mode:?} inside={inside:?}"
            );
            assert!(
                (outside[0] as i32 - outside_expect.0).abs() <= 1
                    && (outside[3] as i32 - outside_expect.1).abs() <= 1,
                "mode={mode:?} outside={outside:?}"
            );
        }
    }

    #[test]
    fn luminance_mask_preserves_alpha_on_translucent_and_colored_pixels() {
        for (mask_argb, mode, expect_alpha) in [
            (0xffff_ffff, DrawMaskMode::Luminance, 255),
            (0xff00_ff00, DrawMaskMode::Luminance, 182),
            (0x80ff_ffff, DrawMaskMode::Luminance, 128),
            (0x80ff_0000, DrawMaskMode::Luminance, 27),
            (0xff00_0000, DrawMaskMode::Luminance, 0),
            (0xff00_0000, DrawMaskMode::LuminanceInverted, 255),
        ] {
            let mut e = Encoder::new();
            e.define_path(1, &Path::rect(10.0, 10.0));
            e.mask_begin(mode);
            e.save();
            e.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
            e.fill_solid(1, mask_argb, FillRule::NonZero);
            e.restore();
            e.mask_content();
            e.save();
            e.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
            e.fill_solid(1, 0xffff_0000, FillRule::NonZero);
            e.restore();
            e.mask_end();
            let pix = render(e.as_bytes(), 10, 10).unwrap();
            let p = px(&pix, 5, 5);
            assert!(
                (p[3] as i32 - expect_alpha).abs() <= 1,
                "argb=0x{mask_argb:08x} mode={mode:?} got={p:?} want alpha={expect_alpha}"
            );
        }
    }

    #[test]
    fn mask_isolates_internal_transform_and_inherits_outer_clip() {
        // (a) Outer clip [0..8, 0..8] clips mask [2..10, 2..10] + content [0..10, 0..10] at (9,9).
        let mut outer = Encoder::new();
        outer.define_path(1, &Path::rect(8.0, 8.0));
        outer.define_path(2, &Path::rect(10.0, 10.0));
        outer.save();
        outer.clip_path(1, FillRule::NonZero, Mat2D([1., 0., 0., 1., 4., 4.]));
        outer.mask_begin(DrawMaskMode::Alpha);
        outer.save();
        outer.transform(Mat2D([1., 0., 0., 1., 7., 7.]));
        outer.fill_solid(1, 0xffff_ffff, FillRule::NonZero); // spans [3..11, 3..11], past outer clip!
        outer.restore();
        outer.mask_content();
        outer.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        outer.fill_solid(2, 0xffff_0000, FillRule::NonZero);
        outer.mask_end();
        outer.restore();
        let pix = render(outer.as_bytes(), 10, 10).unwrap();
        assert_eq!(px(&pix, 5, 5), [255, 0, 0, 255]); // inside outer clip & mask
        assert_eq!(px(&pix, 1, 1), [0, 0, 0, 0]); // inside outer clip, outside mask
        assert_eq!(px(&pix, 9, 9), [0, 0, 0, 0]); // inside mask & content, outside outer clip

        // (b) Mask draws full [0..10, 0..10] first, then leaves un-restored transform(4,4) + clip([4..8]).
        let mut inner = Encoder::new();
        inner.define_path(1, &Path::rect(10.0, 10.0));
        inner.define_path(2, &Path::rect(4.0, 4.0));
        inner.mask_begin(DrawMaskMode::Alpha);
        inner.save();
        inner.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        inner.fill_solid(1, 0xffff_ffff, FillRule::NonZero);
        inner.restore();
        inner.transform(Mat2D([1., 0., 0., 1., 4., 4.]));
        inner.clip_path(2, FillRule::NonZero, Mat2D::IDENTITY);
        inner.mask_content();
        inner.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        inner.fill_solid(1, 0xffff_0000, FillRule::NonZero);
        inner.mask_end();
        let pix_inner = render(inner.as_bytes(), 10, 10).unwrap();
        assert_eq!(px(&pix_inner, 1, 1), [255, 0, 0, 255]);
    }

    #[test]
    fn hostile_depth_and_malformed_mask_streams_are_safe() {
        // 1) 20 nested MASK_BEGIN (exceeds MAX_LAYER_DEPTH = 32 at depth 17) must not panic.
        let mut deep = Encoder::new();
        deep.define_path(1, &Path::rect(10.0, 10.0));
        for _ in 0..20 {
            deep.mask_begin(DrawMaskMode::Alpha);
            deep.save();
            deep.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
            deep.fill_solid(1, 0xffff_ffff, FillRule::NonZero);
            deep.restore();
            deep.mask_content();
        }
        deep.save();
        deep.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        deep.fill_solid(1, 0xff00_ff00, FillRule::NonZero);
        deep.restore();
        for _ in 0..20 {
            deep.mask_end();
        }
        assert_eq!(
            px(&render(deep.as_bytes(), 10, 10).unwrap(), 5, 5),
            [0, 255, 0, 255]
        );

        // 2) Unmatched MASK_CONTENT/MASK_END, MASK_BEGIN+MASK_END without CONTENT, unclosed inner saves, EOF.
        let mut malformed = Encoder::new();
        malformed.define_path(1, &Path::rect(10.0, 10.0));
        malformed.mask_content();
        malformed.mask_end();
        malformed.mask_begin(DrawMaskMode::Alpha);
        malformed.save();
        malformed.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        malformed.fill_solid(1, 0xffff_0000, FillRule::NonZero);
        malformed.mask_end();
        // Extra MASK_CONTENT while inside another mask's content phase must be a no-op.
        malformed.mask_begin(DrawMaskMode::Alpha);
        malformed.mask_content();
        malformed.save();
        malformed.mask_content();
        malformed.mask_end();
        // Incomplete mask at EOF without CONTENT or END must discard cleanly.
        malformed.mask_begin(DrawMaskMode::Alpha);
        malformed.save();
        malformed.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        malformed.fill_solid(1, 0xffff_0000, FillRule::NonZero);
        let p = render(malformed.as_bytes(), 10, 10).unwrap();
        assert_eq!(px(&p, 5, 5), [0, 0, 0, 0]);

        // Unclosed SAVE/LAYER_BEGIN inside mask & content phases + unclosed mask at EOF.
        let mut eof = Encoder::new();
        eof.define_path(1, &Path::rect(10.0, 10.0));
        eof.mask_begin(DrawMaskMode::Alpha);
        eof.save();
        eof.layer_begin(0.5, vbie_draw::BlendMode::Normal);
        eof.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        eof.fill_solid(1, 0xffff_ffff, FillRule::NonZero);
        eof.mask_content();
        eof.save();
        eof.transform(Mat2D([1., 0., 0., 1., 5., 5.]));
        eof.fill_solid(1, 0xffff_0000, FillRule::NonZero);
        let p2 = render(eof.as_bytes(), 10, 10).unwrap();
        let got = px(&p2, 5, 5);
        assert!(
            (got[0] as i32 - 128).abs() <= 1 && (got[3] as i32 - 128).abs() <= 1,
            "got={got:?}"
        );
    }
}
