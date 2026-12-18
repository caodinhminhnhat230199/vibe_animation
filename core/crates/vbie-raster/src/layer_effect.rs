//! Bounded approximation of Gaussian blur and multi-effect stacks in premultiplied RGBA.

use tiny_skia::Pixmap;
use vbie_draw::{
    DrawEffect, DrawEffectItem, DrawEffectKind, MAX_BLUR_RADIUS, MAX_EFFECT_OFFSET,
    MAX_EFFECT_SPREAD, MAX_EFFECTS_PER_NODE,
};

const MAX_EFFECT_PIXELS: usize = 4 * 1024 * 1024;

pub(crate) enum Effect {
    Single {
        kind: DrawEffect,
        sigma: f64,
        tint: u32,
    },
    Stack(Vec<DrawEffectItem>),
}

impl Effect {
    pub(crate) fn new(target: &Pixmap, kind: DrawEffect, sigma: f32, tint: u32) -> Option<Self> {
        let pixels = target.data().len() / 4;
        (pixels <= MAX_EFFECT_PIXELS && sigma.is_finite() && sigma > 0.0).then_some(Self::Single {
            kind,
            sigma: f64::from(sigma.min(32.0)),
            tint,
        })
    }

    pub(crate) fn stack(target: &Pixmap, items: &[DrawEffectItem]) -> Option<Self> {
        let pixels = target.data().len() / 4;
        if pixels == 0 || pixels > MAX_EFFECT_PIXELS || items.is_empty() {
            return None;
        }
        let cleaned: Vec<DrawEffectItem> = items
            .iter()
            .take(MAX_EFFECTS_PER_NODE)
            .map(|e| DrawEffectItem {
                kind: e.kind,
                sigma: if e.sigma.is_finite() {
                    e.sigma.clamp(0.0, MAX_BLUR_RADIUS)
                } else {
                    0.0
                },
                offset_x: if e.offset_x.is_finite() {
                    e.offset_x.clamp(-MAX_EFFECT_OFFSET, MAX_EFFECT_OFFSET)
                } else {
                    0.0
                },
                offset_y: if e.offset_y.is_finite() {
                    e.offset_y.clamp(-MAX_EFFECT_OFFSET, MAX_EFFECT_OFFSET)
                } else {
                    0.0
                },
                spread: if e.spread.is_finite() {
                    e.spread.clamp(0.0, MAX_EFFECT_SPREAD)
                } else {
                    0.0
                },
                color: e.color,
            })
            .collect();
        (!cleaned.is_empty()).then_some(Self::Stack(cleaned))
    }

    pub(super) fn apply(self, target: &mut Pixmap, backdrop: &Pixmap) {
        let width = target.width() as usize;
        let height = target.height() as usize;
        match self {
            Self::Single { kind, sigma, tint } => match kind {
                DrawEffect::Blur => blur(target.data_mut(), width, height, sigma),
                DrawEffect::Glow => apply_outer_alpha_effect(
                    target.data_mut(),
                    width,
                    height,
                    sigma,
                    0.0,
                    0.0,
                    0.0,
                    tint,
                ),
            },
            Self::Stack(items) => {
                for item in items {
                    let sigma = f64::from(item.sigma);
                    match item.kind {
                        DrawEffectKind::LayerBlur => {
                            if sigma > 0.0 {
                                blur(target.data_mut(), width, height, sigma);
                            }
                        }
                        DrawEffectKind::OuterGlow => {
                            apply_outer_alpha_effect(
                                target.data_mut(),
                                width,
                                height,
                                sigma,
                                0.0,
                                0.0,
                                item.spread,
                                item.color,
                            );
                        }
                        DrawEffectKind::DropShadow => {
                            apply_outer_alpha_effect(
                                target.data_mut(),
                                width,
                                height,
                                sigma,
                                item.offset_x,
                                item.offset_y,
                                item.spread,
                                item.color,
                            );
                        }
                        DrawEffectKind::InnerShadow => {
                            apply_inner_shadow(
                                target.data_mut(),
                                width,
                                height,
                                sigma,
                                item.offset_x,
                                item.offset_y,
                                item.spread,
                                item.color,
                            );
                        }
                        DrawEffectKind::BackgroundBlur => {
                            if sigma > 0.0 && backdrop.data().len() == target.data().len() {
                                apply_background_blur(
                                    target.data_mut(),
                                    backdrop.data(),
                                    width,
                                    height,
                                    sigma,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_outer_alpha_effect(
    data: &mut [u8],
    width: usize,
    height: usize,
    sigma: f64,
    offset_x: f32,
    offset_y: f32,
    spread: f32,
    tint: u32,
) {
    let ox = offset_x.round() as isize;
    let oy = offset_y.round() as isize;
    let mut alpha = vec![0u8; width * height];
    for y in 0..height {
        let sy = y as isize - oy;
        if sy < 0 || sy >= height as isize {
            continue;
        }
        let srow = sy as usize * width;
        let drow = y * width;
        for x in 0..width {
            let sx = x as isize - ox;
            if sx < 0 || sx >= width as isize {
                continue;
            }
            alpha[drow + x] = data[(srow + sx as usize) * 4 + 3];
        }
    }
    let spread_r = spread.round().max(0.0) as usize;
    if spread_r > 0 {
        dilate_alpha(&mut alpha, width, height, spread_r);
    }
    if sigma > 0.0 {
        blur(&mut alpha, width, height, sigma);
    }
    let [tint_alpha, r, g, b] = tint.to_be_bytes();
    for (pixel, a) in data.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
        let eff_alpha = multiply(a, tint_alpha);
        if eff_alpha == 0 {
            continue;
        }
        let behind = 255 - pixel[3];
        for (dst, ch) in pixel.iter_mut().zip([r, g, b, 255]) {
            *dst = dst.saturating_add(multiply(multiply(eff_alpha, ch), behind));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_inner_shadow(
    data: &mut [u8],
    width: usize,
    height: usize,
    sigma: f64,
    offset_x: f32,
    offset_y: f32,
    spread: f32,
    tint: u32,
) {
    let ox = offset_x.round() as isize;
    let oy = offset_y.round() as isize;
    // Inverted alpha shifted by (ox, oy); outside canvas is transparent -> inverted = 255.
    let mut inv = vec![255u8; width * height];
    for y in 0..height {
        let sy = y as isize - oy;
        if sy < 0 || sy >= height as isize {
            continue;
        }
        let srow = sy as usize * width;
        let drow = y * width;
        for x in 0..width {
            let sx = x as isize - ox;
            if sx < 0 || sx >= width as isize {
                continue;
            }
            inv[drow + x] = 255 - data[(srow + sx as usize) * 4 + 3];
        }
    }
    let spread_r = spread.round().max(0.0) as usize;
    if spread_r > 0 {
        dilate_alpha(&mut inv, width, height, spread_r);
    }
    if sigma > 0.0 {
        blur(&mut inv, width, height, sigma);
    }
    let [tint_alpha, r, g, b] = tint.to_be_bytes();
    for (pixel, ia) in data.as_chunks_mut::<4>().0.iter_mut().zip(inv) {
        let dst_a = pixel[3];
        if dst_a == 0 || ia == 0 {
            continue;
        }
        // Source-atop: inner shadow clipped to dst alpha, composited over dst RGB.
        let s_a = multiply(multiply(ia, tint_alpha), dst_a);
        let inv_sa = 255 - s_a;
        for (dst, ch) in pixel[..3].iter_mut().zip([r, g, b]) {
            *dst = multiply(s_a, ch).saturating_add(multiply(*dst, inv_sa));
        }
    }
}

fn apply_background_blur(
    data: &mut [u8],
    backdrop: &[u8],
    width: usize,
    height: usize,
    sigma: f64,
) {
    let mut bg = backdrop.to_vec();
    blur(&mut bg, width, height, sigma);
    for (pixel, bpx) in data
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(bg.as_chunks::<4>().0)
    {
        let src_a = pixel[3];
        if src_a == 0 {
            continue;
        }
        // Mask blurred backdrop by layer alpha, then composite layer over masked backdrop.
        let inv_a = 255 - src_a;
        for c in 0..4 {
            let masked_bg = multiply(bpx[c], src_a);
            pixel[c] = pixel[c].saturating_add(multiply(masked_bg, inv_a));
        }
    }
}

/// Separable max-filter dilation on an 8-bit alpha buffer (horizontal then vertical).
fn dilate_alpha(alpha: &mut [u8], width: usize, height: usize, radius: usize) {
    let mut tmp = vec![0u8; alpha.len()];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            let mut m = 0u8;
            for v in &alpha[row + lo..row + hi] {
                if *v > m {
                    m = *v;
                }
            }
            tmp[row + x] = m;
        }
    }
    for x in 0..width {
        for y in 0..height {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(height);
            let mut m = 0u8;
            for yy in lo..hi {
                let v = tmp[yy * width + x];
                if v > m {
                    m = v;
                }
            }
            alpha[y * width + x] = m;
        }
    }
}

fn multiply(a: u8, b: u8) -> u8 {
    ((u16::from(a) * u16::from(b) + 127) / 255) as u8
}

/// Choose three odd box widths whose combined variance is closest to sigma².
fn widths(sigma: f64) -> [usize; 3] {
    let ideal = (4.0 * sigma * sigma + 1.0).sqrt().floor() as usize;
    let lower = if ideal.is_multiple_of(2) {
        ideal - 1
    } else {
        ideal
    };
    let l = lower as f64;
    let count =
        ((12.0 * sigma * sigma - 3.0 * l * l - 12.0 * l - 9.0) / (-4.0 * l - 4.0)).round() as usize;
    std::array::from_fn(|i| lower + 2 * usize::from(i >= count))
}

fn blur(bytes: &mut [u8], width: usize, height: usize, sigma: f64) {
    let channels = bytes.len() / (width * height);
    let row_stride = width * channels;
    let mut scratch = vec![0; bytes.len()];
    for size in widths(sigma).into_iter().filter(|&size| size > 1) {
        for (src, dst) in bytes
            .chunks_exact(row_stride)
            .zip(scratch.chunks_exact_mut(row_stride))
        {
            for c in 0..channels {
                box_line(&src[c..], &mut dst[c..], width, channels, size);
            }
        }
        for c in 0..row_stride {
            box_line(&scratch[c..], &mut bytes[c..], height, row_stride, size);
        }
    }
}

/// A sliding sum with transparent samples beyond the target's bounds.
fn box_line(src: &[u8], dst: &mut [u8], count: usize, stride: usize, size: usize) {
    let radius = size / 2;
    let mut sum: usize = (0..count.min(radius + 1))
        .map(|i| usize::from(src[i * stride]))
        .sum();
    for i in 0..count {
        dst[i * stride] = ((sum + radius) / size) as u8;
        if i >= radius {
            sum -= usize::from(src[(i - radius) * stride]);
        }
        let next = i + radius + 1;
        if next < count {
            sum += usize::from(src[next * stride]);
        }
    }
}
