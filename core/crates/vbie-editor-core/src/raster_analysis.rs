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
    analyze_pixmap(&image, colors)
}

pub(crate) fn analyze_pixmap(image: &vbie_raster::Pixmap, colors: u8) -> Result<Value, EditError> {
    let (width, height) = (image.width(), image.height());
    let rgba: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let pixel = pixel.demultiply();
            [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        })
        .collect();
    let (palette_rgb, mut labels) = quantize_rgba(width, height, &rgba, colors)?;
    let flat_art = is_flat_art(&rgba);
    let palette: Vec<_> = palette_rgb.iter().copied().map(hex).collect();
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
        "flatArt": flat_art,
        "palette": colors_by_area.into_iter().map(|(color, pixels)| json!({"color":color,"pixels":pixels})).collect::<Vec<_>>(),
        "regions": regions.iter().take(MAX_REGIONS).map(|item| json!({
            "color": palette[item.label as usize], "pixels": item.pixels, "bounds": item.bounds
        })).collect::<Vec<_>>(),
        "totalRegions": regions.len(),
    }))
}

fn rgb_diff(a: [u8; 3], b: [u8; 3]) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}

/// Classifies foreground art as flat (≤ 8 dominant colors covering ≥ 97% of foreground pixels within
/// 24 RGB units, with ≤ 15% pixels off those swatches by > 8 RGB units). Uses greedy 5-bit RGB
/// clustering so tiny anti-aliased fringe buckets do not steal dominant color slots.
pub(crate) fn is_flat_art(rgba: &[u8]) -> bool {
    const MAX_CLUSTERS: usize = 8;
    const CLUSTER_RADIUS: u8 = 20;
    const COVER_TOL: u8 = 24;
    const AA_TOL: u8 = 8;

    let mut bins = vec![([0u64; 3], 0u64); 1 << 15];
    let mut fg = 0u64;
    for pixel in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] >= 128) {
        fg += 1;
        let key = (usize::from(pixel[0] >> 3) << 10)
            | (usize::from(pixel[1] >> 3) << 5)
            | usize::from(pixel[2] >> 3);
        let bucket = &mut bins[key];
        bucket.0[0] += u64::from(pixel[0]);
        bucket.0[1] += u64::from(pixel[1]);
        bucket.0[2] += u64::from(pixel[2]);
        bucket.1 += 1;
    }
    if fg == 0 {
        return false;
    }
    let mut non_empty: Vec<(usize, [u64; 3], u64)> = bins
        .into_iter()
        .enumerate()
        .filter(|(_, (_, count))| *count > 0)
        .map(|(key, (sums, count))| (key, sums, count))
        .collect();
    non_empty.sort_unstable_by_key(|(key, _, count)| (Reverse(*count), *key));

    let mut clusters: Vec<([u8; 3], [u64; 3], u64)> = Vec::with_capacity(MAX_CLUSTERS);
    for (_, sums, count) in non_empty {
        let rgb = sums.map(|v| (v / count) as u8);
        if let Some(cluster) = clusters
            .iter_mut()
            .find(|(seed, _, _)| rgb_diff(*seed, rgb) <= CLUSTER_RADIUS)
        {
            cluster.1[0] += sums[0];
            cluster.1[1] += sums[1];
            cluster.1[2] += sums[2];
            cluster.2 += count;
        } else if clusters.len() < MAX_CLUSTERS {
            clusters.push((rgb, sums, count));
        }
    }
    let swatches: Vec<[u8; 3]> = clusters
        .into_iter()
        .map(|(_, sums, count)| sums.map(|v| (v / count) as u8))
        .collect();

    let mut covered = 0u64;
    let mut off_swatch = 0u64;
    for pixel in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] >= 128) {
        let rgb = [pixel[0], pixel[1], pixel[2]];
        let min_dist = swatches
            .iter()
            .map(|&swatch| rgb_diff(rgb, swatch))
            .min()
            .unwrap_or(u8::MAX);
        if min_dist <= COVER_TOL {
            covered += 1;
        }
        if min_dist > AA_TOL {
            off_swatch += 1;
        }
    }
    covered * 100 >= fg * 97 && off_swatch * 100 <= fg * 15
}
