//! Which part owns each pixel of outlined artwork, and the underpaint a parent needs beneath its children.
//!
//! Outlines from the model overlap and leave gaps, so slicing each one on its own duplicated details into two
//! layers and dropped others. Here each drawing pixel goes to exactly one part (see `owners`).
//! A parent also gets underpaint beneath each child where it joins or covers the parent: near the joint, and
//! wherever the parent's own pixels lie on both sides of the child. The underpaint continues the parent's colors
//! inward, so a turning child shows the parent beneath it instead of a hole or a seam.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use vbie_raster::Pixmap;

/// No part: background, or not yet assigned.
pub(crate) const NONE: u8 = u8::MAX;
/// Where outlines overlap, the edge band of the winning outline (a quarter of its thinner side, at most this)
/// is contested rather than taken: model outlines run a few pixels wide.
const MAX_BAND: usize = 6;

/// Assigns each visible pixel of `image` to one of `outlines` (pixel coordinates, at most 16).
///
/// A pixel only one outline holds is that part's. Where outlines overlap, a pixel deep inside the last of them
/// (children follow parents) is that part's. The rest, contested pixels near an outline's edge and pixels no
/// outline holds, go to whichever settled part reaches them across the smallest color change (a seeded
/// watershed). So a generous child outline gives back the parent-colored strip it caught, split at the color edge.
pub(crate) fn owners(image: &Pixmap, outlines: &[Vec<[f32; 2]>]) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let colors = image.data().as_chunks::<4>().0;
    let visible: Vec<bool> = colors.iter().map(|pixel| pixel[3] > 0).collect();
    let mut inside = vec![0u16; w * h];
    let mut crossings = Vec::new();
    for (part, outline) in outlines.iter().enumerate() {
        for y in 0..h {
            let row = y as f32 + 0.5;
            crossings.clear();
            for (&[ax, ay], &[bx, by]) in outline.iter().zip(outline.iter().cycle().skip(1)) {
                if (ay > row) != (by > row) {
                    crossings.push(ax + (row - ay) / (by - ay) * (bx - ax));
                }
            }
            crossings.sort_unstable_by(f32::total_cmp);
            for &[left, right] in crossings.as_chunks::<2>().0 {
                let from = ((left - 0.5).ceil().max(0.0) as usize).min(w);
                let to = ((right - 0.5).ceil().max(0.0) as usize).min(w);
                inside[y * w + from..y * w + to]
                    .iter_mut()
                    .for_each(|bits| *bits |= 1 << part);
            }
        }
    }
    let depths: Vec<(Vec<usize>, usize)> = outlines
        .iter()
        .enumerate()
        .map(|(part, outline)| {
            let holds: Vec<bool> = inside.iter().map(|bits| bits & (1 << part) != 0).collect();
            let (left, top, right, bottom) = outline
                .iter()
                .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, &[x, y]| {
                    (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
                });
            let band = (((right - left).min(bottom - top) / 4.0) as usize).clamp(1, MAX_BAND);
            (depth(&holds, w, h, band + 1), band)
        })
        .collect();
    let mut owner = vec![NONE; w * h];
    for index in (0..w * h).filter(|&index| visible[index] && inside[index] != 0) {
        let bits = inside[index];
        let last = 15 - bits.leading_zeros() as usize;
        if bits.count_ones() == 1 || depths[last].0[index] > depths[last].1 {
            owner[index] = last as u8;
        }
    }
    // Seeded watershed: the cheapest color step decides each remaining visible pixel.
    let step = |a: usize, b: usize| -> u16 {
        (0..4)
            .map(|c| u16::from(colors[a][c].abs_diff(colors[b][c])))
            .max()
            .unwrap_or(0)
    };
    let mut heap = BinaryHeap::new();
    for index in (0..w * h).filter(|&index| owner[index] != NONE) {
        for next in neighbors(index, w, h).filter(|&next| visible[next] && owner[next] == NONE) {
            heap.push(Reverse((step(index, next), next, owner[index])));
        }
    }
    while let Some(Reverse((_, index, part))) = heap.pop() {
        if owner[index] != NONE {
            continue;
        }
        owner[index] = part;
        for next in neighbors(index, w, h).filter(|&next| visible[next] && owner[next] == NONE) {
            heap.push(Reverse((step(index, next), next, part)));
        }
    }
    owner
}

/// Chessboard distance from each pixel to the nearest pixel `holds` excludes, capped at `cap`.
fn depth(holds: &[bool], w: usize, h: usize, cap: usize) -> Vec<usize> {
    let mut distance: Vec<usize> = holds
        .iter()
        .map(|&held| if held { usize::MAX } else { 0 })
        .collect();
    let mut queue: VecDeque<usize> = (0..w * h).filter(|&index| distance[index] == 0).collect();
    // The image border counts as outside.
    for index in (0..w * h).filter(|&index| holds[index]) {
        let (x, y) = (index % w, index / w);
        if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
            distance[index] = 1;
            queue.push_back(index);
        }
    }
    while let Some(index) = queue.pop_front() {
        if distance[index] >= cap {
            continue;
        }
        for next in neighbors(index, w, h) {
            if distance[next] == usize::MAX {
                distance[next] = distance[index] + 1;
                queue.push_back(next);
            }
        }
    }
    distance.into_iter().map(|d| d.min(cap)).collect()
}

/// The underpaint `parent` needs beneath its `children` (part index and joint pivot, pixel coordinates):
/// pixel index and premultiplied color, continuing the parent's own pixels inward.
pub(crate) fn underpaint(
    image: &Pixmap,
    owner: &[u8],
    parent: usize,
    children: &[(usize, [f32; 2])],
) -> Vec<(usize, [u8; 4])> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let between = enclosed(owner, parent as u8, w, h);
    let mut target = vec![false; w * h];
    for &(child, [px, py]) in children {
        let radius = joint_radius(owner, child as u8, w);
        for index in (0..w * h).filter(|&index| owner[index] == child as u8) {
            let (x, y) = ((index % w) as f32 + 0.5, (index / w) as f32 + 0.5);
            target[index] = between[index] || (x - px).hypot(y - py) <= radius;
        }
    }
    // Fill outward from the parent's pixels: each target pixel takes the mean of its filled neighbors.
    let source = image.data().as_chunks::<4>().0;
    let mut color: Vec<Option<[u8; 4]>> = (0..w * h)
        .map(|index| (owner[index] == parent as u8).then_some(source[index]))
        .collect();
    let mut queue: VecDeque<usize> = (0..w * h)
        .filter(|&index| target[index] && neighbors(index, w, h).any(|next| color[next].is_some()))
        .collect();
    let mut queued = vec![false; w * h];
    queue.iter().for_each(|&index| queued[index] = true);
    let mut painted = Vec::new();
    while let Some(index) = queue.pop_front() {
        let mut sum = [0u32; 4];
        let mut count = 0;
        for next in neighbors(index, w, h) {
            if let Some(known) = color[next] {
                sum.iter_mut()
                    .zip(known)
                    .for_each(|(total, channel)| *total += u32::from(channel));
                count += 1;
            }
        }
        let filled = sum.map(|total| ((total + count / 2) / count.max(1)) as u8);
        color[index] = Some(filled);
        painted.push((index, filled));
        for next in neighbors(index, w, h) {
            if target[next] && !queued[next] && color[next].is_none() {
                queued[next] = true;
                queue.push_back(next);
            }
        }
    }
    painted
}

/// How far from its pivot a child keeps underpaint: half its thinner side, 4..=48 px.
fn joint_radius(owner: &[u8], child: u8, w: usize) -> f32 {
    let mut bounds = (usize::MAX, usize::MAX, 0, 0);
    for (index, _) in owner.iter().enumerate().filter(|&(_, &part)| part == child) {
        let (x, y) = (index % w, index / w);
        bounds = (
            bounds.0.min(x),
            bounds.1.min(y),
            bounds.2.max(x + 1),
            bounds.3.max(y + 1),
        );
    }
    let thinner = bounds
        .2
        .saturating_sub(bounds.0)
        .min(bounds.3.saturating_sub(bounds.1));
    (thinner as f32 / 2.0).clamp(4.0, 48.0)
}

/// Pixels with `part`'s pixels on both sides in their row or in their column: where the part's silhouette
/// continues beneath whatever covers it. A model outline can run wider than the drawing, so it is no guide here.
fn enclosed(owner: &[u8], part: u8, w: usize, h: usize) -> Vec<bool> {
    let mut rows = vec![(usize::MAX, 0); h];
    let mut columns = vec![(usize::MAX, 0); w];
    for (index, _) in owner.iter().enumerate().filter(|&(_, &o)| o == part) {
        let (x, y) = (index % w, index / w);
        rows[y] = (rows[y].0.min(x), rows[y].1.max(x));
        columns[x] = (columns[x].0.min(y), columns[x].1.max(y));
    }
    (0..w * h)
        .map(|index| {
            let (x, y) = (index % w, index / w);
            (rows[y].0 < x && x < rows[y].1) || (columns[x].0 < y && y < columns[x].1)
        })
        .collect()
}

/// Finds the joint contact centroid (pixel coordinates) where `child` meets `parent`.
///
/// Prefers child pixels 8-adjacent to parent pixels. If the two parts do not touch, falls back to the centroid of
/// the closest child pixels reached by a bounded 8-connected multi-source BFS from `parent` (capped at `MAX_GAP_PX`).
/// Returns `None` if either part has no pixels, `child == parent`, or they are separated beyond `MAX_GAP_PX`.
pub(crate) fn joint_contact(
    owner: &[u8],
    width: u32,
    height: u32,
    child: u8,
    parent: u8,
) -> Option<[f32; 2]> {
    const MAX_GAP_PX: u16 = 512;
    if child == parent {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let len = w.checked_mul(h)?;
    if owner.len() < len || w == 0 || h == 0 {
        return None;
    }
    let mut sum_x = 0.0_f64;
    let mut sum_y = 0.0_f64;
    let mut count = 0_u64;
    let mut has_child = false;
    let mut has_parent = false;
    for (index, &part) in owner[..len].iter().enumerate() {
        if part == parent {
            has_parent = true;
        } else if part == child {
            has_child = true;
            if neighbors(index, w, h).any(|next| owner[next] == parent) {
                sum_x += (index % w) as f64;
                sum_y += (index / w) as f64;
                count += 1;
            }
        }
    }
    if count > 0 {
        return Some([
            (sum_x / count as f64 + 0.5) as f32,
            (sum_y / count as f64 + 0.5) as f32,
        ]);
    }
    if !has_child || !has_parent {
        return None;
    }
    let mut dist = vec![u16::MAX; len];
    let mut queue = VecDeque::new();
    for (index, &part) in owner[..len].iter().enumerate() {
        if part == parent {
            dist[index] = 0;
            queue.push_back(index);
        }
    }
    let mut min_dist = MAX_GAP_PX;
    while let Some(index) = queue.pop_front() {
        let d = dist[index];
        if d > min_dist {
            break;
        }
        if owner[index] == child {
            min_dist = d;
            sum_x += (index % w) as f64;
            sum_y += (index / w) as f64;
            count += 1;
            continue;
        }
        let next_d = d.saturating_add(1);
        if next_d > min_dist {
            continue;
        }
        for next in neighbors(index, w, h) {
            if dist[next] == u16::MAX {
                dist[next] = next_d;
                queue.push_back(next);
            }
        }
    }
    (count > 0).then(|| {
        [
            (sum_x / count as f64 + 0.5) as f32,
            (sum_y / count as f64 + 0.5) as f32,
        ]
    })
}

/// Feathers a child part's pixels only where they border `parent`, leaving silhouette pixels (8-adjacent to
/// `NONE` or the image edge) to `raster_matte`. Preserves premultiplication (`r, g, b <= a`). Runs in O(layer pixels).
pub(crate) fn feather_seam(
    layer: &mut [(usize, [u8; 4])],
    owner: &[u8],
    width: u32,
    height: u32,
    child: u8,
    parent: u8,
) {
    let (w, h) = (width as usize, height as usize);
    let Some(len) = w.checked_mul(h) else {
        return;
    };
    if child == parent || owner.len() < len || w == 0 || h == 0 {
        return;
    }
    let has_parent_4 = |idx: usize| -> bool {
        let (x, y) = (idx % w, idx / w);
        (x > 0 && owner[idx - 1] == parent)
            || (x + 1 < w && owner[idx + 1] == parent)
            || (y > 0 && owner[idx - w] == parent)
            || (y + 1 < h && owner[idx + w] == parent)
    };
    let scale_premul = |px: [u8; 4], factor: f32| -> [u8; 4] {
        let a = px[3];
        let na = (f32::from(a) * factor).round().clamp(1.0, 254.0) as u8;
        let ch = |c: u8| {
            ((u32::from(c) * u32::from(na) + u32::from(a) / 2) / u32::from(a)).min(u32::from(na))
                as u8
        };
        [ch(px[0]), ch(px[1]), ch(px[2]), na]
    };
    for (at, px) in layer.iter_mut() {
        let idx = *at;
        if idx >= len || owner[idx] != child || px[3] == 0 {
            continue;
        }
        let (x, y) = (idx % w, idx / w);
        if x == 0
            || y == 0
            || x + 1 == w
            || y + 1 == h
            || neighbors(idx, w, h).any(|n| owner[n] == NONE)
        {
            continue;
        }
        let cardinal = [idx - 1, idx + 1, idx - w, idx + w];
        let diag = [idx - w - 1, idx - w + 1, idx + w - 1, idx + w + 1];
        if cardinal.into_iter().any(|n| owner[n] == parent) {
            *px = scale_premul(*px, 0.45);
        } else if diag.into_iter().any(|n| owner[n] == parent)
            || cardinal
                .into_iter()
                .any(|n| owner[n] == child && has_parent_4(n))
        {
            *px = scale_premul(*px, 0.80);
        }
    }
}

/// The 8-connected neighbors of `index`.
pub(crate) fn neighbors(index: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = ((index % w) as isize, (index / w) as isize);
    (-1..=1)
        .flat_map(move |dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
        .filter(move |&(nx, ny)| {
            (nx, ny) != (x, y) && nx >= 0 && ny >= 0 && nx < w as isize && ny < h as isize
        })
        .map(move |(nx, ny)| ny as usize * w + nx as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joint_contact_finds_touching_centroid_and_closest_point_fallback() {
        // 10x10 grid: parent occupies x 1..4, y 3..7; child touches at x 4, y 4..6 (right next to x 3).
        let mut owner = vec![NONE; 100];
        for y in 3..7 {
            for x in 1..4 {
                owner[y * 10 + x] = 0;
            }
        }
        for y in 4..6 {
            for x in 4..8 {
                owner[y * 10 + x] = 1;
            }
        }
        let contact = joint_contact(&owner, 10, 10, 1, 0).expect("touching contact");
        assert!((contact[0] - 4.5).abs() < 1e-4, "x={}", contact[0]);
        assert!((contact[1] - 5.0).abs() < 1e-4, "y={}", contact[1]);

        // Separated child at x 6..9, y 4..6 -> closest child pixels are x=6, y=4..6.
        let mut sep = vec![NONE; 100];
        for y in 3..7 {
            for x in 1..4 {
                sep[y * 10 + x] = 0;
            }
        }
        for y in 4..6 {
            for x in 6..9 {
                sep[y * 10 + x] = 1;
            }
        }
        let closest = joint_contact(&sep, 10, 10, 1, 0).expect("closest fallback");
        assert!((closest[0] - 6.5).abs() < 1e-4, "x={}", closest[0]);
        assert!((closest[1] - 5.0).abs() < 1e-4, "y={}", closest[1]);

        // Empty child returns None.
        let only_parent = vec![0u8; 100];
        assert_eq!(joint_contact(&only_parent, 10, 10, 1, 0), None);
        assert_eq!(joint_contact(&only_parent, 10, 10, 0, 0), None);
    }

    #[test]
    fn feather_seam_skips_silhouette_and_edge_cases() {
        let mut owner = vec![0u8; 25]; // 5x5 parent
        owner[2 * 5 + 2] = 1; // interior child surrounded by parent
        owner[2 * 5 + 3] = 1;
        owner[2 * 5 + 4] = NONE; // background makes (3,2) silhouette
        let mut layer = vec![
            (2 * 5 + 2, [200, 0, 0, 200]),
            (2 * 5 + 3, [200, 0, 0, 200]),
            (0, [100, 0, 0, 100]), // border pixel
        ];
        feather_seam(&mut layer, &owner, 5, 5, 1, 0);
        assert_eq!(layer[0].1, [90, 0, 0, 90]); // 200 * 0.45 = 90
        assert_eq!(layer[1].1, [200, 0, 0, 200]); // silhouette untouched
        assert_eq!(layer[2].1, [100, 0, 0, 100]); // border pixel untouched

        // No-op on invalid/degenerate inputs.
        let before = layer.clone();
        feather_seam(&mut layer, &owner, 5, 5, 1, 1);
        feather_seam(&mut layer, &owner[..4], 5, 5, 1, 0);
        feather_seam(&mut layer, &owner, 0, 5, 1, 0);
        assert_eq!(layer, before);
    }
}
