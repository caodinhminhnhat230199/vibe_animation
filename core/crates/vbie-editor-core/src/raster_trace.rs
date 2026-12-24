//! Convert flat artwork into editable SVG paths using a bounded color palette
//! and pixel-edge contours. Exactly collinear edges become one SVG segment.

use crate::EditError;
use crate::raster_analysis::region;
use crate::raster_semantics::{TracePart, parts_by_color, select_part};
use std::collections::BTreeSet;
use std::fmt::Write;

const MAX_PIXELS: u64 = 512 * 512;
const MAX_SEGMENTS: usize = 40_000;
const MAX_CURVE_WORK: usize = 2_000_000;
/// Stroke width, in source pixels, that seals seams between curved layers.
const SEAM_STROKE: f32 = 1.5;
pub(crate) const TRANSPARENT: u8 = u8::MAX;
const ALPHA_CUTOFF: u8 = 128;
pub(crate) type Color = [u8; 3];

#[derive(Clone, Copy, Default)]
struct Bucket {
    sums: [u32; 3],
    count: u32,
}

impl Bucket {
    fn add(&mut self, pixel: &[u8]) {
        self.count += 1;
        for (sum, channel) in self.sums.iter_mut().zip(pixel) {
            *sum += u32::from(*channel);
        }
    }

    fn color(self) -> Color {
        self.sums.map(|sum| (sum / self.count) as u8)
    }
}

/// Use 5-bit RGB buckets to bound median-cut sorting even on a photographic input.
fn histogram(rgba: &[u8]) -> Vec<Bucket> {
    let mut bins = vec![Bucket::default(); 1 << 15];
    for pixel in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[3] >= ALPHA_CUTOFF)
    {
        let key = (usize::from(pixel[0] >> 3) << 10)
            | (usize::from(pixel[1] >> 3) << 5)
            | usize::from(pixel[2] >> 3);
        bins[key].add(pixel);
    }
    bins.into_iter()
        .filter(|bucket| bucket.count != 0)
        .collect()
}

fn spread(bins: &[Bucket]) -> (usize, u8) {
    let mut min = [u8::MAX; 3];
    let mut max = [0; 3];
    for bucket in bins {
        for (axis, channel) in bucket.color().into_iter().enumerate() {
            min[axis] = min[axis].min(channel);
            max[axis] = max[axis].max(channel);
        }
    }
    (0..3)
        .map(|axis| (axis, max[axis] - min[axis]))
        .max_by_key(|(_, extent)| *extent)
        .unwrap_or_default()
}

fn median_cut(bins: &mut [Bucket], colors: usize) -> Vec<Color> {
    let mut boxes = vec![bins];
    while boxes.len() < colors {
        let widest = boxes
            .iter()
            .enumerate()
            .filter(|(_, bins)| bins.len() > 1)
            .map(|(index, bins)| (index, spread(bins)))
            .max_by_key(|(_, (_, range))| *range);
        let Some((index, (axis, _))) = widest else {
            break;
        };
        let bins = boxes.swap_remove(index);
        bins.sort_unstable_by_key(|bucket| (bucket.color()[axis], bucket.color()));
        let half = bins
            .iter()
            .map(|bucket| bucket.count)
            .sum::<u32>()
            .div_ceil(2);
        let mut sum = 0;
        let middle = bins[..bins.len() - 1]
            .iter()
            .position(|bucket| {
                sum += bucket.count;
                sum >= half
            })
            .map_or(bins.len() - 1, |index| index + 1);
        let (left, right) = bins.split_at_mut(middle);
        boxes.extend([left, right]);
    }
    boxes
        .into_iter()
        .map(|bins| {
            let mut combined = Bucket::default();
            for bucket in bins {
                combined.count += bucket.count;
                for (sum, value) in combined.sums.iter_mut().zip(bucket.sums) {
                    *sum += value;
                }
            }
            combined.color()
        })
        .collect()
}

fn assign(rgba: &[u8], palette: &[Color]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| {
            if pixel[3] < ALPHA_CUTOFF {
                return TRANSPARENT;
            }
            palette
                .iter()
                .enumerate()
                .min_by_key(|(_, color)| {
                    pixel
                        .iter()
                        .zip(color.iter())
                        .map(|(&a, &b)| {
                            let delta = i32::from(a) - i32::from(b);
                            delta * delta
                        })
                        .sum::<i32>()
                })
                .map_or(TRANSPARENT, |(index, _)| index as u8)
        })
        .collect()
}

// The four bits at a grid vertex represent outgoing east, south, west and north
// edges. Each edge keeps foreground on its right.
pub(crate) fn boundaries<T: Copy + PartialEq>(
    labels: &[T],
    width: usize,
    height: usize,
    layer: T,
) -> Vec<u8> {
    let stride = width + 1;
    let mut edges = vec![0; stride * (height + 1)];
    for (index, &label) in labels.iter().enumerate() {
        if label != layer {
            continue;
        }
        let (x, y) = (index % width, index / width);
        let top_left = y * stride + x;
        if y == 0 || labels[index - width] != layer {
            edges[top_left] |= 1;
        }
        if x + 1 == width || labels[index + 1] != layer {
            edges[top_left + 1] |= 2;
        }
        if y + 1 == height || labels[index + width] != layer {
            edges[top_left + stride + 1] |= 4;
        }
        if x == 0 || labels[index - 1] != layer {
            edges[top_left + stride] |= 8;
        }
    }
    edges
}

pub(crate) fn contours(
    edges: &mut [u8],
    stride: usize,
    segments: &mut usize,
    mut curve_budget: Option<&mut usize>,
) -> Result<String, EditError> {
    let mut path = String::new();
    let point = |position| [(position % stride) as f32, (position / stride) as f32];
    let mut ring = Vec::new();
    for start in 0..edges.len() {
        while edges[start] != 0 {
            if curve_budget.is_some() {
                ring.clear();
                ring.push(point(start));
            } else {
                let _ = write!(path, "M{} {}", start % stride, start / stride);
            }
            let mut position = start;
            let mut direction = edges[start].trailing_zeros();
            loop {
                edges[position] &= !(1 << direction);
                position = match direction {
                    0 => position + 1,
                    1 => position + stride,
                    2 => position - 1,
                    _ => position - stride,
                };
                if position == start {
                    if let Some(budget) = curve_budget.as_deref_mut() {
                        crate::raster_curves::append(&mut path, &ring, budget);
                    } else {
                        path.push('Z');
                    }
                    break;
                }
                // At a corner shared by two distinct components, take the right turn.
                let next = [1, 0, 3]
                    .into_iter()
                    .map(|turn| (direction + turn) % 4)
                    .find(|turn| edges[position] & (1 << turn) != 0)
                    .ok_or_else(|| EditError::BadSvg("Open raster contour".into()))?;
                if direction != next {
                    *segments += 1;
                    if *segments > MAX_SEGMENTS {
                        return Err(EditError::BadSvg(
                            "Too many raster contour segments; try a simpler image or fewer colors"
                                .into(),
                        ));
                    }
                    if curve_budget.is_some() {
                        ring.push(point(position));
                    } else if direction.is_multiple_of(2) {
                        let _ = write!(path, "H{}", position % stride);
                    } else {
                        let _ = write!(path, "V{}", position / stride);
                    }
                }
                direction = next;
            }
        }
    }
    Ok(path)
}

pub(crate) fn quantize_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    colors: u8,
) -> Result<(Vec<Color>, Vec<u8>), EditError> {
    let pixels = u64::from(width) * u64::from(height);
    if !matches!(pixels, 1..=MAX_PIXELS)
        || rgba.len() != pixels as usize * 4
        || !(2..=16).contains(&colors)
    {
        return Err(EditError::BadSvg(
            "Raster trace expects up to 262,144 RGBA pixels and 2–16 colors".into(),
        ));
    }
    let mut bins = histogram(rgba);
    if bins.is_empty() {
        return Err(EditError::BadSvg(
            "Raster trace has no opaque pixels".into(),
        ));
    }
    let palette = median_cut(&mut bins, usize::from(colors));
    let labels = assign(rgba, &palette);
    Ok((palette, labels))
}

pub(crate) fn trace_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    colors: u8,
) -> Result<String, EditError> {
    let (palette, labels) = quantize_rgba(width, height, rgba, colors)?;
    let tags: Vec<_> = labels.into_iter().map(tag_for_color).collect();
    render_layers([width, height], &tags, &palette, false)
}

/// Colored components smaller than this many pixels are drawn in their neighbors' color.
const MIN_SPECK: usize = 4;

/// Recolors each colored component under `MIN_SPECK` pixels with the color most of its
/// neighbors have. Curved contours drop rings that small, and the hole left in the color around
/// them would show through as a transparent pinhole. Transparent pixels are never changed.
fn absorb_specks(labels: &mut [u8], width: usize) {
    let mut seen = vec![false; labels.len()];
    let mut component = Vec::new();
    for start in 0..labels.len() {
        if seen[start] || labels[start] == TRANSPARENT {
            continue;
        }
        let label = labels[start];
        component.clear();
        component.push(start);
        seen[start] = true;
        let mut neighbors = [0usize; 256];
        let mut i = 0;
        while i < component.len() {
            let at = component[i];
            i += 1;
            let (x, y) = (at % width, at / width);
            let around = [
                (x > 0).then(|| at - 1),
                (x + 1 < width).then(|| at + 1),
                (y > 0).then(|| at - width),
                (at + width < labels.len()).then(|| at + width),
            ];
            for next in around.into_iter().flatten() {
                if labels[next] == label {
                    if !seen[next] {
                        seen[next] = true;
                        component.push(next);
                    }
                } else if labels[next] != TRANSPARENT {
                    neighbors[usize::from(labels[next])] += 1;
                }
            }
        }
        if component.len() >= MIN_SPECK {
            continue;
        }
        let best = (0..=255u8)
            .max_by_key(|&l| neighbors[usize::from(l)])
            .unwrap_or(label);
        if neighbors[usize::from(best)] > 0 {
            for &at in &component {
                labels[at] = best;
            }
        }
    }
}

fn tag_for_color(label: u8) -> u16 {
    if label == TRANSPARENT {
        u16::MAX
    } else {
        u16::from(label)
    }
}

pub(crate) fn trace_curves(
    width: u32,
    height: u32,
    rgba: &[u8],
    colors: u8,
    parts: &[TracePart],
) -> Result<String, EditError> {
    let by_color = parts_by_color(parts)?;
    let (palette, mut labels) = quantize_rgba(width, height, rgba, colors)?;
    absorb_specks(&mut labels, width as usize);
    let mut tags: Vec<_> = labels.iter().copied().map(tag_for_color).collect();
    if !by_color.is_empty() {
        let mut queue = Vec::new();
        for index in 0..labels.len() {
            if labels[index] == TRANSPARENT {
                continue;
            }
            let component = region(&mut labels, width as usize, index, &mut queue);
            let [r, g, b] = palette[component.label as usize];
            let rgb = u32::from_be_bytes([0, r, g, b]);
            if let Some(candidates) = by_color.get(&rgb) {
                let [x, y, w, h] = component.bounds;
                let center = [
                    (x as f32 + w as f32 / 2.0) / width as f32,
                    (y as f32 + h as f32 / 2.0) / height as f32,
                ];
                if let Some(part) = select_part(candidates, parts, center)? {
                    let tag = ((part + 1) * 16) as u16 + u16::from(component.label);
                    for &pixel in &queue {
                        tags[pixel] = tag;
                    }
                }
            }
        }
    }
    render_layers([width, height], &tags, &palette, true)
}

fn render_layers(
    [width, height]: [u32; 2],
    tags: &[u16],
    palette: &[Color],
    curved: bool,
) -> Result<String, EditError> {
    let mut segments = 0;
    let mut curve_budget = curved.then_some(MAX_CURVE_WORK);
    let mut svg =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}">"#);
    let present: BTreeSet<_> = tags
        .iter()
        .copied()
        .filter(|&tag| tag != u16::MAX)
        .collect();
    for tag in present {
        let [r, g, b] = palette[usize::from(tag % 16)];
        let mut edges = boundaries(tags, width as usize, height as usize, tag);
        let path = contours(
            &mut edges,
            width as usize + 1,
            &mut segments,
            curve_budget.as_mut(),
        )?;
        if path.is_empty() {
            continue;
        }
        let color = format!("{r:02x}{g:02x}{b:02x}");
        let name = if tag < 16 {
            format!("color-{color}")
        } else {
            format!("trace-part-{}-{color}", tag / 16 - 1)
        };
        // Each layer fits its own copy of a shared edge, so neighbors can leave a hairline gap
        // between them: a thin same-color stroke closes it.
        let seal = if curved {
            format!(r##" stroke="#{color}" stroke-width="{SEAM_STROKE}" stroke-linejoin="round""##)
        } else {
            String::new()
        };
        let _ = write!(
            svg,
            r##"<g id="{name}"><path fill="#{color}" fill-rule="evenodd"{seal} d="{path}"/></g>"##
        );
    }
    if curved && !svg.contains("<path ") {
        return render_layers([width, height], tags, palette, false);
    }
    svg.push_str("</svg>");
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(source: &[[u8; 4]]) -> Vec<u8> {
        source.iter().flatten().copied().collect()
    }

    #[test]
    fn trace_keeps_named_color_layers_and_transparent_holes() {
        let red = [255, 0, 0, 255];
        let transparent = [31, 27, 22, 0];
        let blue = [0, 0, 255, 255];
        let rgba = pixels(&[
            red,
            red,
            red,
            transparent,
            blue,
            red,
            transparent,
            red,
            transparent,
            blue,
            red,
            red,
            red,
            transparent,
            blue,
        ]);
        let svg = trace_rgba(5, 3, &rgba, 2).unwrap();
        assert!(svg.contains(r#"viewBox="0 0 5 3""#), "{svg}");
        assert!(svg.contains(r##"<g id="color-ff0000"><path fill="#ff0000" fill-rule="evenodd" d="M0 0H3V3H0ZM1 1V2H2V1Z"/></g>"##), "{svg}");
        assert!(svg.contains(r##"<g id="color-0000ff"><path fill="#0000ff" fill-rule="evenodd" d="M4 0H5V3H4Z"/></g>"##), "{svg}");
    }

    #[test]
    fn trace_keeps_different_contours_when_pixels_touch_only_at_a_corner() {
        let rgba = pixels(&[[255; 4], [0; 4], [0; 4], [255; 4]]);
        let svg = trace_rgba(2, 2, &rgba, 2).unwrap();
        assert!(svg.contains("M0 0H1V1H0ZM1 1H2V2H1Z"), "{svg}");
    }

    #[test]
    fn trace_quantizes_and_validates_input() {
        let rgba = pixels(&[
            [0, 0, 2, 255],
            [0, 0, 4, 255],
            [252, 0, 0, 255],
            [254, 0, 0, 255],
        ]);
        let svg = trace_rgba(4, 1, &rgba, 2).unwrap();
        assert_eq!(svg.matches("<path ").count(), 2);
        assert!(svg.contains("color-000003"));
        assert!(svg.contains("color-fd0000"));
        assert!(trace_rgba(513, 513, &[], 2).is_err());
        assert!(trace_rgba(3, 1, &rgba, 2).is_err());
        assert!(trace_rgba(4, 1, &rgba, 1).is_err());
        assert!(trace_rgba(1, 1, &[0; 4], 2).is_err());
    }

    #[test]
    fn trace_bounds_noisy_contours_and_keeps_large_flat_regions_compact() {
        let mut rgba = vec![255; 256 * 256 * 4];
        let solid = trace_rgba(256, 256, &rgba, 2).unwrap();
        assert!(solid.contains("M0 0H256V256H0Z"), "{solid}");
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if (index / 256 + index % 256).is_multiple_of(2) {
                pixel[3] = 0;
            }
        }
        assert!(matches!(
            trace_rgba(256, 256, &rgba, 2),
            Err(EditError::BadSvg(message)) if message.contains("Too many raster contour segments")
        ));
    }

    #[test]
    fn all_local_boundary_arrangements_have_closed_contours() {
        for mask in 0..(1 << 9) {
            let labels: Vec<_> = (0..9).map(|index| ((mask >> index) & 1) as u8).collect();
            let mut edges = boundaries(&labels, 3, 3, 1);
            let path = contours(&mut edges, 4, &mut 0, None).unwrap();
            assert!(edges.iter().all(|bits| *bits == 0), "{mask:b}");
            assert_eq!(
                path.matches('M').count(),
                path.matches('Z').count(),
                "{path}"
            );
        }
    }
}
