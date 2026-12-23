//! The paint a parent keeps beneath the parts that cover it, so a moving child shows the parent and not a hole.
//!
//! The hidden area is unknown, so it is a smooth blend of the parent's main colors around it. Outlines, blended
//! pixels and small scraps (a bit of background, a sibling's rest) end there: drawn on, they become dark or odd
//! streaks.

use crate::raster_ink::is_ink;
use crate::raster_joints::{NONE, neighbors};
use std::collections::VecDeque;
use vbie_raster::Pixmap;

/// How far into the parent, in pixels, colors are read.
const BAND: usize = 6;
/// Channel distance within which colors count as one.
const SAME_COLOR: u8 = 48;
/// A color on less than one part in this many of the band is a scrap.
const SCRAP: usize = 12;

/// The underpaint `parent` needs beneath its `children` (part index and joint pivot, pixel coordinates) and beneath
/// everything that hangs from them in `parents`: pixel index and premultiplied color.
pub(crate) fn underpaint(
    image: &Pixmap,
    owner: &[u8],
    parent: usize,
    children: &[(usize, [f32; 2])],
    parents: &[Option<usize>],
) -> Vec<(usize, [u8; 4])> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let between = enclosed(owner, parent as u8, w, h);
    let mut target = vec![false; w * h];
    for &(child, [px, py]) in children {
        let radius = joint_radius(owner, child as u8, w);
        for index in (0..w * h).filter(|&index| hangs_from(owner[index], child, parents)) {
            let (x, y) = ((index % w) as f32 + 0.5, (index / w) as f32 + 0.5);
            target[index] |= between[index] || (x - px).hypot(y - py) <= radius;
        }
    }
    let is_parent = |index: usize| owner[index] == parent as u8;
    let hidden = spread(
        (0..w * h).filter(|&index| target[index] && neighbors(index, w, h).any(is_parent)),
        |index| target[index],
        usize::MAX,
        (w, h),
    );
    let edge = hidden
        .iter()
        .flat_map(|&index| neighbors(index, w, h))
        .filter(|&index| is_parent(index));
    let band = spread(edge, is_parent, BAND, (w, h));
    let source = image.data().as_chunks::<4>().0;
    let seeds = main_colors(source, band, (w, h));
    blend(source, &seeds, &hidden, w)
}

/// Whether the part `owner` is `child` or below it.
fn hangs_from(owner: u8, child: usize, parents: &[Option<usize>]) -> bool {
    let mut part = (owner != NONE).then_some(usize::from(owner));
    while let Some(index) = part {
        if index == child {
            return true;
        }
        // Parents come before their children, so this ends.
        part = parents
            .get(index)
            .copied()
            .flatten()
            .filter(|&up| up < index);
    }
    false
}

/// Every pixel that `open` lets the walk from `start` reach within `steps` rings, the start being the first.
fn spread(
    start: impl Iterator<Item = usize>,
    open: impl Fn(usize) -> bool,
    steps: usize,
    (w, h): (usize, usize),
) -> Vec<usize> {
    let mut seen = vec![false; w * h];
    let mut queue = VecDeque::new();
    for index in start {
        if !std::mem::replace(&mut seen[index], true) {
            queue.push_back((index, 1));
        }
    }
    let mut reached = Vec::new();
    while let Some((index, step)) = queue.pop_front() {
        reached.push(index);
        if step >= steps {
            continue;
        }
        for next in neighbors(index, w, h).filter(|&next| open(next)) {
            if !std::mem::replace(&mut seen[next], true) {
                queue.push_back((next, step + 1));
            }
        }
    }
    reached
}

/// The band's pixels worth continuing. Left out, unless nothing would remain: see-through pixels in mostly opaque
/// art, outlines and then their blended edges (unless the parent is dark there), and scraps.
fn main_colors(source: &[[u8; 4]], band: Vec<usize>, (w, h): (usize, usize)) -> Vec<usize> {
    let keep = |pixels: Vec<usize>, wanted: &dyn Fn(usize) -> bool| {
        let kept: Vec<_> = pixels
            .iter()
            .copied()
            .filter(|&index| wanted(index))
            .collect();
        if kept.is_empty() { pixels } else { kept }
    };
    let count = |pixels: &[usize], wanted: &dyn Fn(usize) -> bool| {
        pixels.iter().filter(|&&index| wanted(index)).count()
    };
    let opaque = |index: usize| source[index][3] == 255;
    let ink = |index: usize| is_ink(source[index]);
    let mut pixels = band;
    if count(&pixels, &opaque) * 2 >= pixels.len() {
        pixels = keep(pixels, &opaque);
    }
    // A thin outlined limb is more than half ink; only a dark parent is nearly all ink.
    if count(&pixels, &ink) * 4 <= pixels.len() * 3 {
        pixels = keep(pixels, &|index| !ink(index));
        pixels = keep(pixels, &|index| !neighbors(index, w, h).any(ink));
    }
    // At most a few hundred groups fit into the color space.
    let mut groups: Vec<([u8; 4], usize)> = Vec::new();
    let group_of = |groups: &[([u8; 4], usize)], color: [u8; 4]| {
        groups
            .iter()
            .position(|(first, _)| (0..4).all(|c| first[c].abs_diff(color[c]) <= SAME_COLOR))
    };
    for &index in &pixels {
        match group_of(&groups, source[index]) {
            Some(group) => groups[group].1 += 1,
            None => groups.push((source[index], 1)),
        }
    }
    let enough = pixels.len().div_ceil(SCRAP);
    keep(pixels, &|index| {
        group_of(&groups, source[index]).is_some_and(|group| groups[group].1 >= enough)
    })
}

/// Color times weight, and the weight.
type Cell = [f32; 5];

/// Fills `hidden` smoothly from `seeds` (pull-push: average down to one cell, then blend back up). O(area).
fn blend(source: &[[u8; 4]], seeds: &[usize], hidden: &[usize], w: usize) -> Vec<(usize, [u8; 4])> {
    if seeds.is_empty() || hidden.is_empty() {
        return Vec::new();
    }
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
    for &index in seeds.iter().chain(hidden) {
        let (x, y) = (index % w, index / w);
        (left, top) = (left.min(x), top.min(y));
        (right, bottom) = (right.max(x), bottom.max(y));
    }
    let size = (right - left + 1, bottom - top + 1);
    let local = |index: usize| (index / w - top) * size.0 + index % w - left;
    let mut cells = vec![[0.0; 5]; size.0 * size.1];
    for &index in seeds {
        let [r, g, b, a] = source[index].map(f32::from);
        cells[local(index)] = [r, g, b, a, 1.0];
    }
    let mut levels: Vec<(Vec<Cell>, (usize, usize))> = vec![(cells, size)];
    while let Some((fine, (fw, fh))) = levels.last()
        && fw * fh > 1
    {
        let (cw, ch) = (fw.div_ceil(2), fh.div_ceil(2));
        let mut coarse = vec![[0.0; 5]; cw * ch];
        for (at, cell) in fine.iter().enumerate() {
            let into: &mut Cell = &mut coarse[at / fw / 2 * cw + at % fw / 2];
            into.iter_mut()
                .zip(cell)
                .for_each(|(sum, part)| *sum += part);
        }
        for cell in &mut coarse {
            let weight = cell[4].max(1.0);
            cell.iter_mut().for_each(|part| *part /= weight);
        }
        levels.push((coarse, (cw, ch)));
    }
    while levels.len() > 1 {
        let Some((coarse, (cw, ch))) = levels.pop() else {
            break;
        };
        let Some((fine, (fw, _))) = levels.last_mut() else {
            break;
        };
        for (at, cell) in fine
            .iter_mut()
            .enumerate()
            .filter(|(_, cell)| cell[4] < 1.0)
        {
            let rest = 1.0 - cell[4];
            // Bilinear: the nearest coarse cell counts 3/4 along each axis, the next one 1/4.
            let near = |fine: usize, len: usize| {
                let base = fine / 2;
                let next = if fine.is_multiple_of(2) {
                    base.saturating_sub(1)
                } else {
                    (base + 1).min(len - 1)
                };
                [(base, 0.75), (next, 0.25)]
            };
            for (y, wy) in near(at / *fw, ch) {
                for (x, wx) in near(at % *fw, cw) {
                    let share = rest * wx * wy;
                    cell.iter_mut()
                        .zip(coarse[y * cw + x])
                        .for_each(|(sum, part)| *sum += part * share);
                }
            }
        }
    }
    let cells = &levels[0].0;
    hidden
        .iter()
        .map(|&index| {
            let cell = cells[local(index)];
            (index, [0, 1, 2, 3].map(|c| cell[c].round() as u8))
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 60;
    const H: usize = 40;
    const SKIN: [u8; 4] = [240, 170, 90, 255];
    const INK: [u8; 4] = [70, 40, 20, 255];
    const GREEN: [u8; 4] = [110, 180, 70, 255];

    /// The underpaint beneath a sign (part 1, x 20..40, y 10..30) on a body (part 0) drawn by `body`; `sign` may
    /// give sign pixels to further parts.
    fn under(
        body: impl Fn(usize, usize) -> [u8; 4],
        sign: impl Fn(usize, usize) -> u8,
        parents: &[Option<usize>],
    ) -> Vec<(usize, [u8; 4])> {
        let mut image = Pixmap::new(W as u32, H as u32).unwrap();
        let mut owner = vec![0; W * H];
        for (index, pixel) in image
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let (x, y) = (index % W, index / W);
            *pixel = body(x, y);
            if (20..40).contains(&x) && (10..30).contains(&y) {
                *pixel = [255, 255, 255, 255];
                owner[index] = sign(x, y);
            }
        }
        underpaint(&image, &owner, 0, &[(1, [30.0, 20.0])], parents)
    }

    fn assert_all_near(paint: &[(usize, [u8; 4])], color: [u8; 4]) {
        assert_eq!(paint.len(), 400, "the whole hidden area is filled");
        for &(index, got) in paint {
            assert!(
                (0..4).all(|c| got[c].abs_diff(color[c]) <= 2),
                "({}, {}) is {got:?}, not {color:?}",
                index % W,
                index / W
            );
        }
    }

    #[test]
    fn a_line_that_ends_at_the_child_is_not_drawn_on_beneath_it() {
        let body = |x, _| if (28..31).contains(&x) { INK } else { SKIN };
        assert_all_near(&under(body, |_, _| 1, &[None, Some(0)]), SKIN);
    }

    #[test]
    fn a_scrap_of_background_beside_the_child_does_not_color_the_parent() {
        let body = |x, y| {
            if (40..43).contains(&x) && (26..30).contains(&y) {
                GREEN
            } else {
                SKIN
            }
        };
        assert_all_near(&under(body, |_, _| 1, &[None, Some(0)]), SKIN);
    }

    #[test]
    fn a_part_on_the_child_leaves_no_hole_in_the_parent() {
        let heart = |x: usize, y: usize| {
            if (26..34).contains(&x) && (16..24).contains(&y) {
                2
            } else {
                1
            }
        };
        assert_all_near(&under(|_, _| SKIN, heart, &[None, Some(0), Some(1)]), SKIN);
    }

    #[test]
    fn one_opaque_pixel_does_not_color_a_see_through_parent() {
        let glass = [60, 90, 128, 128];
        let body = |x, y| if (x, y) == (18, 20) { [255; 4] } else { glass };
        assert_all_near(&under(body, |_, _| 1, &[None, Some(0)]), glass);
    }

    #[test]
    fn a_thin_outlined_limb_keeps_its_fill_color() {
        // Limbs along x that the sign covers: 4 px high with 1 px outlines, 10 px high with 3 px outlines.
        for (height, stroke) in [(4, 1), (10, 3)] {
            let mut image = Pixmap::new(W as u32, H as u32).unwrap();
            let mut owner = vec![NONE; W * H];
            for y in 0..height {
                for x in 0..W {
                    let index = (y + 15) * W + x;
                    let inside = (stroke..height - stroke).contains(&y);
                    image.data_mut().as_chunks_mut::<4>().0[index] =
                        if inside { SKIN } else { INK };
                    owner[index] = u8::from((20..40).contains(&x));
                }
            }
            let paint = underpaint(&image, &owner, 0, &[(1, [30.0, 20.0])], &[None, Some(0)]);
            assert!(!paint.is_empty());
            for (index, got) in paint {
                assert!(
                    (0..4).all(|c| got[c].abs_diff(SKIN[c]) <= 2),
                    "{index} is {got:?}"
                );
            }
        }
    }

    #[test]
    fn a_dark_parent_keeps_its_own_color() {
        assert_all_near(&under(|_, _| INK, |_, _| 1, &[None, Some(0)]), INK);
    }

    #[test]
    fn two_main_colors_blend_without_a_hard_step() {
        let cream = [255, 245, 230, 255];
        let paint = under(
            |_, y| if y < 20 { cream } else { SKIN },
            |_, _| 1,
            &[None, Some(0)],
        );
        let mut column: Vec<_> = paint.iter().filter(|(index, _)| index % W == 30).collect();
        column.sort_unstable();
        assert_eq!(column.len(), 20);
        assert!(
            column[0].1[2] > 200 && column[19].1[2] < 120,
            "each end follows its side"
        );
        for pair in column.windows(2) {
            assert!(pair[0].1[2].abs_diff(pair[1].1[2]) <= 40, "{pair:?}");
        }
    }
}
