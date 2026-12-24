//! Unpacks one PSD layer's channels into a cropped, premultiplied image.

use super::{DecodedLayer, Layer, Reader, Rect, bad, truncated};
use crate::EditError;
use vbie_raster::Pixmap;

/// One channel as `rect.width × rect.height` bytes.
fn plane(data: &[u8], rect: Rect) -> Result<Vec<u8>, EditError> {
    let pixels = rect.pixels()?;
    let mut data = Reader(data);
    match data.u16()? {
        0 => Ok(data.take(pixels)?.to_vec()),
        1 => {
            let mut lengths = Reader(data.take(rect.height * 2)?);
            // Two packed bytes make at most 128 pixels: refuse a short plane before allocating a large one.
            if data.0.len().saturating_mul(64) < pixels {
                return Err(truncated());
            }
            let mut out = Vec::with_capacity(pixels);
            for _ in 0..rect.height {
                let len = usize::from(lengths.u16()?);
                unpack_row(data.take(len)?, rect.width, &mut out)?;
            }
            Ok(out)
        }
        _ => Err(bad(
            "a PSD layer uses ZIP compression, which is not supported",
        )),
    }
}

/// PackBits: appends exactly `width` bytes.
fn unpack_row(row: &[u8], width: usize, out: &mut Vec<u8>) -> Result<(), EditError> {
    let end = out.len() + width;
    let mut row = Reader(row);
    while out.len() < end {
        let control = row.u8()?;
        match control {
            0..=127 => out.extend_from_slice(row.take(usize::from(control) + 1)?),
            128 => {}
            129..=255 => {
                let value = row.u8()?;
                out.resize(out.len() + 257 - usize::from(control), value);
            }
        }
    }
    if out.len() == end {
        Ok(())
    } else {
        Err(truncated())
    }
}

impl Layer<'_> {
    /// The layer's visible pixels with its mask applied, cropped to them and to the canvas. `None` when it draws
    /// nothing (an adjustment, an empty layer, or art outside the canvas).
    pub fn decode(&self, canvas: [u32; 2]) -> Result<Option<DecodedLayer>, EditError> {
        let rect = self.rect;
        if rect.width == 0 || rect.height == 0 {
            return Ok(None);
        }
        let channel = |id: i16| {
            self.channels
                .iter()
                .find(|(channel, _)| *channel == id)
                .map(|(_, data)| plane(data, rect))
                .transpose()
        };
        let (Some(red), Some(green), Some(blue)) = (channel(0)?, channel(1)?, channel(2)?) else {
            return Ok(None);
        };
        let mut alpha = channel(-1)?.unwrap_or_else(|| vec![255; red.len()]);
        self.apply_mask(&mut alpha)?;

        let on_canvas = |start: i32, at: usize, side: u32| {
            u32::try_from(i64::from(start) + at as i64)
                .ok()
                .filter(|at| *at < side)
        };
        let mut bounds: Option<[u32; 4]> = None;
        for (row, line) in alpha.chunks_exact(rect.width).enumerate() {
            let Some(y) = on_canvas(rect.top, row, canvas[1]) else {
                continue;
            };
            for (column, _) in line.iter().enumerate().filter(|(_, a)| **a > 0) {
                let Some(x) = on_canvas(rect.left, column, canvas[0]) else {
                    continue;
                };
                let b = bounds.get_or_insert([x, y, x, y]);
                *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
        }
        let Some([left, top, right, bottom]) = bounds else {
            return Ok(None);
        };
        let (width, height) = (right - left + 1, bottom - top + 1);
        let mut image =
            Pixmap::new(width, height).ok_or_else(|| bad("a PSD layer has no pixels"))?;
        // Both offsets are inside the layer: the bounds came from its own pixels.
        let first_row = (i64::from(top) - i64::from(rect.top)) as usize;
        let first_column = (i64::from(left) - i64::from(rect.left)) as usize;
        let target = image.data_mut().as_chunks_mut::<4>().0;
        for (row, line) in target.chunks_exact_mut(width as usize).enumerate() {
            let start = (first_row + row) * rect.width + first_column;
            for (at, pixel) in (start..).zip(line) {
                let a = alpha[at];
                let premultiply = |c: u8| ((u32::from(c) * u32::from(a) + 127) / 255) as u8;
                *pixel = [
                    premultiply(red[at]),
                    premultiply(green[at]),
                    premultiply(blue[at]),
                    a,
                ];
            }
        }
        Ok(Some(DecodedLayer {
            image,
            x: left,
            y: top,
        }))
    }

    fn apply_mask(&self, alpha: &mut [u8]) -> Result<(), EditError> {
        let Some(mask) = &self.mask else {
            return Ok(());
        };
        let Some((_, data)) = self.channels.iter().find(|(id, _)| *id == -2) else {
            return Ok(());
        };
        let cover = if mask.rect.width == 0 || mask.rect.height == 0 {
            Vec::new()
        } else {
            plane(data, mask.rect)?
        };
        let offset = |layer: i32, mask: i32| i64::from(layer) - i64::from(mask);
        let (dy, dx) = (
            offset(self.rect.top, mask.rect.top),
            offset(self.rect.left, mask.rect.left),
        );
        let inside = |at: i64, side: usize| usize::try_from(at).ok().filter(|at| *at < side);
        for (row, line) in alpha.chunks_exact_mut(self.rect.width).enumerate() {
            let y = inside(row as i64 + dy, mask.rect.height);
            for (column, a) in line.iter_mut().enumerate() {
                let m = match (y, inside(column as i64 + dx, mask.rect.width)) {
                    (Some(y), Some(x)) => cover[y * mask.rect.width + x],
                    _ => mask.outside,
                };
                let m = 255 - (u32::from(255 - m) * u32::from(mask.density) + 127) / 255;
                *a = ((u32::from(*a) * m + 127) / 255) as u8;
            }
        }
        Ok(())
    }
}
