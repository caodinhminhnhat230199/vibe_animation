//! Bounded palette and connected-region analysis for attached still images.

use crate::EditError;
use crate::raster_artwork::{decode, fit_raster};
use crate::raster_parts::foreground;
use crate::raster_trace::{Color, TRANSPARENT, quantize_rgba};
use serde_json::{Value, json};
use std::cmp::Reverse;

const MAX_REGIONS: usize = 32;

pub(crate) struct Region {
    pub(crate) label: u8,
    pub(crate) pixels: usize,
    pub(crate) bounds: [usize; 4],
}

/// Flood a four-connected color component and leave its pixel indices in queue.
pub(crate) fn region(
    labels: &mut [u8],
    width: usize,
    start: usize,
    queue: &mut Vec<usize>,
) -> Region {
    let label = labels[start];
    let (mut left, mut top) = (start % width, start / width);
    let (mut right, mut bottom) = (left, top);
    labels[start] = TRANSPARENT;
    queue.clear();
    queue.push(start);
    let mut pixels = 0;
    while let Some(&index) = queue.get(pixels) {
        let (x, y) = (index % width, index / width);
        (left, top) = (left.min(x), top.min(y));
        (right, bottom) = (right.max(x), bottom.max(y));
        pixels += 1;
        let neighbors = [
            (x > 0).then(|| index - 1),
            (x + 1 < width).then_some(index + 1),
            index.checked_sub(width),
            (index + width < labels.len()).then_some(index + width),
        ];
        for next in neighbors.into_iter().flatten() {
            if labels[next] == label {
                labels[next] = TRANSPARENT;
                queue.push(next);
            }
        }
    }
    Region {
        label,
        pixels,
        bounds: [left, top, right + 1 - left, bottom + 1 - top],
    }
}

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(crate) fn prepared_reference(bytes: &[u8]) -> Result<vbie_raster::Pixmap, EditError> {
    let fitted = fit_raster(decode(bytes)?, 512)?;
    let foreground = foreground(fitted.clone());
    Ok(
        if foreground.pixels().iter().any(|pixel| pixel.alpha() >= 128) {
            foreground
        } else {
            fitted
        },
    )
}

pub(crate) fn analyze(bytes: &[u8], colors: u8) -> Result<Value, EditError> {
    let image = prepared_reference(bytes)?;
    let (width, height) = (image.width(), image.height());
    let rgba: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let pixel = pixel.demultiply();
            [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        })
        .collect();
    let (palette, mut labels) = quantize_rgba(width, height, &rgba, colors)?;
    let palette: Vec<_> = palette.into_iter().map(hex).collect();
    let mut counts = vec![0; palette.len()];
    let mut regions = Vec::new();
    let mut queue = Vec::new();
    for index in 0..labels.len() {
        if labels[index] == TRANSPARENT {
            continue;
        }
        let detected = region(&mut labels, width as usize, index, &mut queue);
        counts[detected.label as usize] += detected.pixels;
        regions.push(detected);
    }
    let mut colors_by_area: Vec<_> = palette
        .iter()
        .zip(counts)
        .filter(|(_, pixels)| *pixels > 0)
        .collect();
    colors_by_area.sort_unstable_by_key(|(color, pixels)| (Reverse(*pixels), *color));
    regions.sort_unstable_by_key(|item| {
        (
            Reverse(item.pixels),
            item.bounds[1],
            item.bounds[0],
            item.label,
        )
    });
    Ok(json!({
        "width": width,
        "height": height,
        "palette": colors_by_area.into_iter().map(|(color, pixels)| json!({"color":color,"pixels":pixels})).collect::<Vec<_>>(),
        "regions": regions.iter().take(MAX_REGIONS).map(|item| json!({
            "color": palette[item.label as usize], "pixels": item.pixels, "bounds": item.bounds
        })).collect::<Vec<_>>(),
        "totalRegions": regions.len(),
    }))
}
