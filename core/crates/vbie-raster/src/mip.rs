//! Lazy premultiplied mip levels for the reference image sampler.

use std::cell::OnceCell;
use tiny_skia::{Pixmap, Transform};

pub(crate) struct Texture {
    base: Pixmap,
    levels: OnceCell<Vec<Pixmap>>,
}

impl Texture {
    pub(crate) fn new(base: Pixmap) -> Self {
        Self {
            base,
            levels: OnceCell::new(),
        }
    }

    pub(crate) fn base(&self) -> &Pixmap {
        &self.base
    }

    /// Choose a mip whose texels are no larger than one device pixel.
    pub(crate) fn sample(&self, device: Transform) -> &Pixmap {
        let scale = device.sx.hypot(device.ky).min(device.kx.hypot(device.sy));
        if scale == 0.0 || !(0.0..=0.5).contains(&scale) {
            return &self.base;
        }
        let level = (-scale.log2()).floor() as usize;
        let levels = self.levels.get_or_init(|| {
            let mut levels = Vec::new();
            let mut source = &self.base;
            while source.width() > 1 || source.height() > 1 {
                let Some(next) = half(source) else { break };
                levels.push(next);
                let Some(next) = levels.last() else { break };
                source = next;
            }
            levels
        });
        levels
            .get(level.min(levels.len()).saturating_sub(1))
            .unwrap_or(&self.base)
    }
}

fn half(source: &Pixmap) -> Option<Pixmap> {
    let (width, height) = (source.width(), source.height());
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = Pixmap::new(w, h)?;
    let src = source.data().as_chunks::<4>().0;
    let dst = out.data_mut().as_chunks_mut::<4>().0;
    for y in 0..h {
        for x in 0..w {
            let [left, right] = [x * width, (x + 1) * width];
            let [top, bottom] = [y * height, (y + 1) * height];
            let mut channels = [0; 4];
            for sy in top / h..bottom.div_ceil(h) {
                let weight_y = bottom.min((sy + 1) * h) - top.max(sy * h);
                for sx in left / w..right.div_ceil(w) {
                    let weight_x = right.min((sx + 1) * w) - left.max(sx * w);
                    let weight = weight_x * weight_y;
                    for (value, &pixel) in channels.iter_mut().zip(&src[(sy * width + sx) as usize])
                    {
                        *value += u32::from(pixel) * weight;
                    }
                }
            }
            let area = width * height;
            dst[(y * w + x) as usize] = channels.map(|sum| ((sum + area / 2) / area) as u8);
        }
    }
    Some(out)
}
