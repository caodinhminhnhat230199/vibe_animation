//! Bounded approximation of a Gaussian in premultiplied RGBA.

use tiny_skia::Pixmap;
use vbie_draw::DrawEffect;

const MAX_EFFECT_PIXELS: usize = 4 * 1024 * 1024;

pub(crate) struct Effect {
    kind: DrawEffect,
    sigma: f64,
    tint: u32,
}

impl Effect {
    pub(crate) fn new(target: &Pixmap, kind: DrawEffect, sigma: f32, tint: u32) -> Option<Self> {
        let pixels = target.data().len() / 4;
        (pixels <= MAX_EFFECT_PIXELS && sigma.is_finite() && sigma > 0.0).then_some(Self {
            kind,
            sigma: f64::from(sigma.min(32.0)),
            tint,
        })
    }

    pub(super) fn apply(self, target: &mut Pixmap) {
        let width = target.width() as usize;
        let height = target.height() as usize;
        match self.kind {
            DrawEffect::Blur => blur(target.data_mut(), width, height, self.sigma),
            DrawEffect::Glow => {
                let mut alpha = target
                    .data()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[3])
                    .collect::<Vec<_>>();
                blur(&mut alpha, width, height, self.sigma);
                let [tint_alpha, r, g, b] = self.tint.to_be_bytes();
                for (pixel, alpha) in target
                    .data_mut()
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(alpha)
                {
                    let glow_alpha = multiply(alpha, tint_alpha);
                    let behind = 255 - pixel[3];
                    for (dst, tint) in pixel.iter_mut().zip([r, g, b, 255]) {
                        *dst = dst.saturating_add(multiply(multiply(glow_alpha, tint), behind));
                    }
                }
            }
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
