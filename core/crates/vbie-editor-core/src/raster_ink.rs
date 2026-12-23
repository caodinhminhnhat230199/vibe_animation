//! Keeps a part's drawn outline with the part.
//!
//! Model outlines are rough polygons that cut through the dark stroke around a part, and the color edge between
//! two parts lies on that stroke, so `raster_joints::owners` left most of it on the parent: the part then moved
//! without its outline. Here a part takes back the stroke around it from its ancestors, up to the stroke's width.

use crate::raster_joints::{NONE, neighbors};
use vbie_raster::Pixmap;

/// Luma at or below which a pixel is ink.
const INK_LUMA: u32 = 96;
/// Fewer stroke-edge pixels than this say nothing about the stroke's width.
const MIN_EDGES: usize = 8;
/// How far short of the stroke a part's pixels may end: 10 px of polygon error, plus the contested band (up to 6 px)
/// that `owners` splits with the parent when both sides have one color.
const MAX_GAP: usize = 16;
/// Closed-off pieces reaching no farther than this from the part are leftovers between it and its stroke.
const SLIVER_REACH: usize = MAX_GAP / 2;
/// Channel difference between neighbors that still counts as one color.
const SAME_COLOR: u8 = 12;

#[derive(Clone, Copy, PartialEq)]
enum Seen {
    No,
    /// Between the part's own color and the ink.
    Inner,
    Ink(usize),
    /// The blended pixel past the ink.
    Outer(usize),
}

pub(crate) fn is_ink([r, g, b, a]: [u8; 4]) -> bool {
    // Premultiplied, so compare against the alpha-scaled limit.
    a >= 128
        && (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b)) / 1000 * 255
            <= INK_LUMA * u32::from(a)
}

/// What `claim_outlines` reads while it works on one part.
struct Scene<'a> {
    colors: &'a [[u8; 4]],
    ink: Vec<bool>,
    fringe: Vec<bool>,
    size: (usize, usize),
    max_width: usize,
}

/// One part, and the parts it hangs from as a bit set.
#[derive(Clone, Copy)]
struct Member {
    part: u8,
    ancestors: u32,
}

impl Member {
    fn new(part: usize, parents: &[Option<usize>]) -> Self {
        let mut ancestors = 0u32;
        let mut up = parents[part];
        while let Some(index) = up.filter(|&index| index < part && index < 32) {
            ancestors |= 1 << index;
            up = parents[index].filter(|&next| next < index);
        }
        Self {
            part: part as u8,
            ancestors,
        }
    }

    fn may_take(self, owner: u8) -> bool {
        owner < 32 && self.ancestors & (1 << owner) != 0
    }
}

/// Gives each part the ink stroke that surrounds it, taken only from its ancestors in `parents`, and returns which
/// pixels are such ink (their edges are drawn, so they need no seam feathering). O(parts x pixels).
pub(crate) fn claim_outlines(
    image: &Pixmap,
    owner: &mut [u8],
    parents: &[Option<usize>],
) -> Vec<bool> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let colors = image.data().as_chunks::<4>().0;
    let ink: Vec<bool> = colors.iter().map(|&pixel| is_ink(pixel)).collect();
    let fringe = (0..w * h)
        .map(|at| !ink[at] && colors[at][3] > 0 && neighbors(at, w, h).any(|next| ink[next]))
        .collect();
    let scene = Scene {
        colors,
        ink,
        fringe,
        size: (w, h),
        max_width: (w.min(h) / 40).clamp(4, 32),
    };
    let mut stroke = vec![false; w * h];
    for part in 0..parents.len() {
        let member = Member::new(part, parents);
        if member.ancestors == 0 {
            continue;
        }
        let mut bridge = scene.bridge(owner, member);
        // First with every bridge, then only with those between the part and its stroke: the others lead across the
        // ancestor's own surface to lines that are not this part's.
        for last in [false, true] {
            let mut claimed = owner.to_vec();
            let Some((taken, runs_on)) = scene.claim(&mut claimed, member, &bridge) else {
                break;
            };
            let slivers = scene.slivers(&claimed, member);
            let kept: Vec<bool> = (0..w * h)
                .map(|at| {
                    bridge[at]
                        && (slivers[at] || scene.is_between(at, owner, &claimed, &bridge, member))
                })
                .collect();
            if !last && kept != bridge {
                bridge = kept;
                continue;
            }
            let mut fill = owner.to_vec();
            for at in (0..w * h).filter(|&at| slivers[at] || kept[at]) {
                fill[at] = member.part;
                claimed[at] = member.part;
            }
            if !runs_on
                && scene.is_outlined(&fill, &claimed, member)
                && scene.leaves_ancestors(owner, &claimed)
            {
                stroke
                    .iter_mut()
                    .zip(taken)
                    .for_each(|(all, ink)| *all |= ink);
                owner.copy_from_slice(&claimed);
            }
            break;
        }
    }
    stroke
}

impl Scene<'_> {
    /// Whether every ancestor that gave pixels up keeps some, and is not a dark shape the claim was cut from: mostly
    /// ink, and going on in ink right past the claim. A pupil around its shine and a collar around a bell are such
    /// shapes; an eye on the light skin of a black-haired head is not.
    fn leaves_ancestors(&self, before: &[u8], after: &[u8]) -> bool {
        let (w, h) = self.size;
        let (mut left, mut dark) = ([0usize; 32], [0usize; 32]);
        let (mut gave, mut cut) = ([false; 32], [false; 32]);
        for (at, (&had, &has)) in before.iter().zip(after).enumerate() {
            if has < 32 {
                left[usize::from(has)] += 1;
                dark[usize::from(has)] += usize::from(self.ink[at]);
            }
            if had < 32 && had != has {
                gave[usize::from(had)] = true;
                cut[usize::from(had)] |= self.ink[at]
                    && neighbors(at, w, h).any(|next| self.ink[next] && after[next] == had);
            }
        }
        (0..32).all(|o| !gave[o] || (left[o] > 0 && !(cut[o] && dark[o] * 2 > left[o])))
    }

    /// Whether ink lines at least three fifths of the edge the part's `fill` has with its ancestors and the
    /// background. Less is a line of the parent, or a sibling's outline, that the part only touches; a limb stays
    /// open at its joint. Measured on the fill: a long claimed line would vouch for itself.
    fn is_outlined(&self, fill: &[u8], claimed: &[u8], member: Member) -> bool {
        let (w, h) = self.size;
        let (mut lined, mut edge) = (0usize, 0usize);
        for at in (0..w * h).filter(|&at| fill[at] == member.part) {
            if neighbors(at, w, h).any(|next| fill[next] == NONE || member.may_take(fill[next])) {
                edge += 1;
                let taken = |next: usize| claimed[next] == member.part && fill[next] != member.part;
                lined +=
                    usize::from(self.ink[at] || self.fringe[at] || neighbors(at, w, h).any(taken));
            }
        }
        lined * 5 >= edge * 3
    }

    /// Ancestor pixels that continue the part's own color a few pixels past an outline drawn too tight.
    fn bridge(&self, owner: &[u8], member: Member) -> Vec<bool> {
        let (w, h) = self.size;
        let mut bridge = vec![false; w * h];
        let mut layer: Vec<usize> = (0..w * h)
            .filter(|&at| owner[at] == member.part && !self.ink[at])
            .collect();
        for _ in 0..MAX_GAP {
            let mut following = Vec::new();
            for at in layer {
                for next in neighbors(at, w, h) {
                    let close = || {
                        (0..4).all(|c| {
                            self.colors[at][c].abs_diff(self.colors[next][c]) <= SAME_COLOR
                        })
                    };
                    if !bridge[next] && !self.ink[next] && member.may_take(owner[next]) && close() {
                        bridge[next] = true;
                        following.push(next);
                    }
                }
            }
            layer = following;
        }
        bridge
    }

    /// Whether a bridge pixel has the part on one side and newly claimed pixels on the other, in a row, a column or
    /// a diagonal. Works for a limb too, whose strip runs on into the body at its open joint.
    fn is_between(
        &self,
        at: usize,
        owner: &[u8],
        claimed: &[u8],
        bridge: &[bool],
        member: Member,
    ) -> bool {
        #[derive(PartialEq)]
        enum End {
            Open,
            Part,
            Claimed,
        }
        let (w, h) = self.size;
        let end = |index: usize| match (owner[index] == member.part, claimed[index] == member.part)
        {
            (true, _) => End::Part,
            (_, true) => End::Claimed,
            _ => End::Open,
        };
        let look = |dx: isize, dy: isize| {
            let (mut x, mut y) = ((at % w) as isize, (at / w) as isize);
            for _ in 0..MAX_GAP {
                (x, y) = (x + dx, y + dy);
                if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
                    return End::Open;
                }
                let index = y as usize * w + x as usize;
                let found = end(index);
                if found != End::Open || !bridge[index] {
                    return found;
                }
            }
            End::Open
        };
        let itself = end(at);
        [(1, 0), (0, 1), (1, 1), (1, -1)]
            .into_iter()
            .any(|(dx, dy)| {
                let ends = [look(dx, dy), look(-dx, -dy)];
                ends.contains(&End::Part)
                    && (itself == End::Claimed || ends.contains(&End::Claimed))
            })
    }

    /// Moves the stroke around the part to it, and tells whether the ink runs on past it: a dark parent, not a
    /// stroke. `None` when too little ink ends near the part.
    fn claim(
        &self,
        owner: &mut [u8],
        member: Member,
        bridge: &[bool],
    ) -> Option<(Vec<bool>, bool)> {
        let seen = self.flood(owner, member, bridge);
        let (width, runs_on) = self.stroke_width(owner, member, &seen)?;
        let mut stroke = vec![false; owner.len()];
        for (at, state) in seen.iter().enumerate() {
            let take = match *state {
                Seen::No => false,
                Seen::Inner => true,
                Seen::Ink(depth) => {
                    stroke[at] = depth <= width;
                    stroke[at]
                }
                Seen::Outer(depth) => depth <= width + 1,
            };
            if take {
                owner[at] = member.part;
            }
        }
        Some((stroke, runs_on))
    }

    /// Thin ancestor-owned pieces the part now closes off: left between a tight outline and the stroke.
    fn slivers(&self, owner: &[u8], member: Member) -> Vec<bool> {
        let (w, h) = self.size;
        let mut slivers = vec![false; w * h];
        let mut visited = vec![false; w * h];
        for start in 0..w * h {
            if visited[start] || !member.may_take(owner[start]) {
                continue;
            }
            visited[start] = true;
            let mut piece = vec![start];
            let mut closed = true;
            let mut cursor = 0;
            while let Some(&at) = piece.get(cursor) {
                cursor += 1;
                let (x, y) = (at % w, at / w);
                closed &= x > 0 && y > 0 && x + 1 < w && y + 1 < h;
                for next in neighbors(at, w, h) {
                    closed &= owner[next] != NONE;
                    if member.may_take(owner[next]) && !visited[next] {
                        visited[next] = true;
                        piece.push(next);
                    }
                }
            }
            let touches = |at: usize| {
                let (x, y) = (at % w, at / w);
                (y.saturating_sub(SLIVER_REACH)..(y + SLIVER_REACH + 1).min(h)).any(|ny| {
                    (x.saturating_sub(SLIVER_REACH)..(x + SLIVER_REACH + 1).min(w))
                        .any(|nx| owner[ny * w + nx] == member.part)
                })
            };
            if closed && piece.iter().all(|&at| touches(at)) {
                piece.iter().for_each(|&at| slivers[at] = true);
            }
        }
        slivers
    }

    /// Walks from the part's own colors into the ink around it, through its own and its ancestors' pixels.
    fn flood(&self, owner: &[u8], member: Member, bridge: &[bool]) -> Vec<Seen> {
        let (w, h) = self.size;
        let mut seen = vec![Seen::No; w * h];
        let open = |at: usize| owner[at] == member.part || member.may_take(owner[at]);
        let mut layer = Vec::new();
        for at in (0..w * h).filter(|&at| (owner[at] == member.part && !self.ink[at]) || bridge[at])
        {
            for next in std::iter::once(at).chain(neighbors(at, w, h)) {
                if self.fringe[next] && open(next) && seen[next] == Seen::No {
                    seen[next] = Seen::Inner;
                    layer.push(next);
                }
            }
        }
        for depth in 1..=self.max_width + 1 {
            let mut following = Vec::new();
            for at in layer {
                for next in neighbors(at, w, h).filter(|&next| open(next)) {
                    if seen[next] != Seen::No {
                        continue;
                    }
                    if self.ink[next] {
                        seen[next] = Seen::Ink(depth);
                        following.push(next);
                    } else if self.fringe[next] && matches!(seen[at], Seen::Ink(_)) {
                        seen[next] = Seen::Outer(depth);
                    }
                }
            }
            layer = following;
        }
        seen
    }

    /// The usual depth of the ink where it meets an ancestor's color or the background, with some slack, and whether
    /// the ancestors' ink goes on deeper along more than half as much as that edge.
    fn stroke_width(&self, owner: &[u8], member: Member, seen: &[Seen]) -> Option<(usize, bool)> {
        let (w, h) = self.size;
        let mut edges = Vec::new();
        for (at, state) in seen.iter().enumerate() {
            let &Seen::Ink(depth) = state else { continue };
            if depth <= self.max_width
                && neighbors(at, w, h).any(|next| {
                    owner[next] == NONE
                        || (!self.ink[next]
                            && seen[next] != Seen::Inner
                            && member.may_take(owner[next]))
                })
            {
                edges.push(depth);
            }
        }
        if edges.len() < MIN_EDGES {
            return None;
        }
        edges.sort_unstable();
        let median = edges[edges.len() / 2];
        let width = (median + median / 4 + 1).min(self.max_width);
        // Only the ancestors' ink: the part's own dark features run deep too.
        let deeper = seen
            .iter()
            .zip(owner)
            .filter(|&(&state, &o)| state == Seen::Ink(width + 1) && member.may_take(o))
            .count();
        Some((width, deeper * 2 > edges.len()))
    }
}

#[cfg(test)]
mod tests;
