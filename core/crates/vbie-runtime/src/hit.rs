//! Path geometry for hit testing and editor queries: tight bounds, flattening,
//! containment and distance (plan Call 8), shared by the runtime's pointer
//! listeners and the editor.

use std::borrow::Cow;

use vbie_draw::{FillRule, Mat2D, Path, Verb};

use crate::NodeView;
use crate::emit::TextCache;
use crate::model::artboard::ArtboardDef;
use crate::model::paint::{PaintKind, PaintSource};
use crate::model::scene::{ClipDef, NodeKind, world_transforms};

/// A point.
pub type P = [f32; 2];

/// Segments per flattened cubic.
// ponytail: fixed subdivision; adaptive flattening if hit tests on huge curves feel off
const STEPS: u32 = 16;

pub(crate) fn map(m: Mat2D, [x, y]: P) -> P {
    let [a, b, c, d, tx, ty] = m.0;
    [a * x + c * y + tx, b * x + d * y + ty]
}

/// One mapped segment; `Line`/`Cubic`/`Close` carry the current point first.
enum Seg {
    Move(P),
    Line(P, P),
    Cubic([P; 4]),
    Close(P),
}

/// The path's segments in `m`'s space. Paths start with a Move; a truncated tail is dropped.
fn walk(path: &Path, m: Mat2D) -> Vec<Seg> {
    let mut pts = path.points.iter().map(|&p| map(m, p));
    let (mut cur, mut start) = ([0.0; 2], [0.0; 2]);
    let mut out = Vec::new();
    for verb in &path.verbs {
        let seg = match verb {
            Verb::Move => match pts.next() {
                Some(p) => {
                    start = p;
                    Seg::Move(p)
                }
                None => break,
            },
            Verb::Line => match pts.next() {
                Some(p) => Seg::Line(cur, p),
                None => break,
            },
            Verb::Cubic => match (pts.next(), pts.next(), pts.next()) {
                (Some(a), Some(b), Some(c)) => Seg::Cubic([cur, a, b, c]),
                _ => break,
            },
            Verb::Close => Seg::Close(cur),
        };
        cur = match seg {
            Seg::Move(p) | Seg::Line(_, p) => p,
            Seg::Cubic(c) => c[3],
            Seg::Close(_) => start,
        };
        out.push(seg);
    }
    out
}

fn cubic_at(c: [P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let axis = |i: usize| {
        let v: f64 = c.iter().zip(w).map(|(p, w)| f64::from(p[i]) * w).sum();
        v as f32
    };
    [axis(0), axis(1)]
}

/// Parameters in (0, 1) where the cubic's x or y derivative is zero.
fn extrema(c: [P; 4]) -> Vec<f64> {
    let mut ts = Vec::new();
    for i in 0..2 {
        let [p0, p1, p2, p3] = c.map(|p| f64::from(p[i]));
        let (a, b, d) = (p1 - p0, p2 - p1, p3 - p2);
        // B'(t)/3 = (a - 2b + d)t² + 2(b - a)t + a
        let (qa, qb, qc) = (a - 2.0 * b + d, 2.0 * (b - a), a);
        if qa.abs() < 1e-12 {
            if qb != 0.0 {
                ts.push(-qc / qb);
            }
        } else {
            let disc = qb * qb - 4.0 * qa * qc;
            if disc >= 0.0 {
                let s = disc.sqrt();
                ts.extend([(-qb + s) / (2.0 * qa), (-qb - s) / (2.0 * qa)]);
            }
        }
    }
    ts.retain(|t| *t > 0.0 && *t < 1.0);
    ts
}

/// `[min x, min y, max x, max y]` of the path mapped by `m`, with tight cubic bounds.
pub fn path_aabb(path: &Path, m: Mat2D) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    let mut add = |[x, y]: P| {
        let r = b.get_or_insert([x, y, x, y]);
        *r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    };
    for seg in walk(path, m) {
        match seg {
            Seg::Move(p) | Seg::Line(_, p) => add(p),
            Seg::Cubic(c) => {
                add(c[3]);
                extrema(c).into_iter().for_each(|t| add(cubic_at(c, t)));
            }
            Seg::Close(_) => {}
        }
    }
    b
}

/// One polyline per contour; closed contours end at their start.
pub fn flatten(path: &Path, m: Mat2D) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    let mut open: Option<Vec<P>> = None;
    for seg in walk(path, m) {
        match seg {
            Seg::Move(p) => out.extend(open.replace(vec![p])),
            Seg::Line(from, p) => open.get_or_insert_with(|| vec![from]).push(p),
            Seg::Cubic(c) => {
                let poly = open.get_or_insert_with(|| vec![c[0]]);
                poly.extend((1..=STEPS).map(|i| cubic_at(c, f64::from(i) / f64::from(STEPS))));
            }
            Seg::Close(from) => {
                let mut poly = open.take().unwrap_or_else(|| vec![from]);
                if let Some(&s) = poly.first() {
                    poly.push(s);
                }
                out.push(poly);
            }
        }
    }
    out.extend(open);
    out
}

/// Inside the contours (each implicitly closed) under `rule`.
pub fn contains(polys: &[Vec<P>], [px, py]: P, rule: FillRule) -> bool {
    let (mut winding, mut crossings) = (0i32, 0u32);
    for poly in polys {
        for (i, a) in poly.iter().enumerate() {
            let b = poly[(i + 1) % poly.len()];
            if (a[1] <= py) != (b[1] <= py) {
                let x = a[0] + (py - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if x > px {
                    crossings += 1;
                    winding += if b[1] > a[1] { 1 } else { -1 };
                }
            }
        }
    }
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => crossings % 2 == 1,
    }
}

/// Distance from `p` to the nearest contour segment (or lone point); infinite when empty.
pub fn distance(polys: &[Vec<P>], p: P) -> f32 {
    let mut best = f32::INFINITY;
    for poly in polys {
        if let [only] = poly.as_slice() {
            best = best.min(segment_distance(p, *only, *only));
        }
        for w in poly.windows(2) {
            best = best.min(segment_distance(p, w[0], w[1]));
        }
    }
    best
}

fn segment_distance([px, py]: P, [ax, ay]: P, [bx, by]: P) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

/// Whether `n` is hit at `p` (artboard space): inside its fill rule, or within
/// half its stroke (in artboard units) plus `tolerance` of its outline.
pub fn node_hit(n: &NodeView, p: P, tolerance: f32) -> bool {
    let Some(g) = &n.geometry else { return false };
    raw_node_hit(g, n.world, n.fill, n.stroke, p, tolerance)
}

fn raw_node_hit(
    g: &Path,
    world: Mat2D,
    fill: Option<FillRule>,
    stroke: f32,
    p: P,
    tolerance: f32,
) -> bool {
    let polys = flatten(g, world);
    let [a, b, c, d, ..] = world.0;
    let reach = stroke / 2.0 * (a * d - b * c).abs().sqrt() + tolerance;
    fill.is_some_and(|r| contains(&polys, p, r)) || distance(&polys, p) <= reach
}

#[derive(Clone)]
struct HitClip<'a> {
    path: &'a Path,
    world: Mat2D,
    rule: FillRule,
}

impl HitClip<'_> {
    fn contains(&self, p: P) -> bool {
        contains(&flatten(self.path, self.world), p, self.rule)
    }
}

struct HitEntry<'a> {
    id: u32,
    world: Mat2D,
    geom: Cow<'a, Path>,
    fill: Option<FillRule>,
    stroke: f32,
    clips: Vec<HitClip<'a>>,
}

/// Pre-advance artboard hit-test snapshot aware of artboard bounds, clips,
/// inherited opacity, non-mask/non-zero-alpha visibility, and draw order.
pub(crate) struct HitScene<'a> {
    width: f32,
    height: f32,
    board_clips: Vec<HitClip<'a>>,
    clipped_out: bool,
    entries: Vec<HitEntry<'a>>,
}

impl<'a> HitScene<'a> {
    pub(crate) fn build(
        board: &ArtboardDef,
        floats: &[f32],
        colors: &[u32],
        paths: &'a [Path],
        text_state: &'a TextCache,
        solved_worlds: Option<&[Mat2D]>,
    ) -> Self {
        let owned_worlds;
        let worlds = match solved_worlds {
            Some(w) if w.len() == board.nodes.len() => w,
            _ => {
                owned_worlds = world_transforms(board, floats);
                &owned_worlds
            }
        };
        let mut clipped_out = !board.width.is_finite()
            || !board.height.is_finite()
            || board.width <= 0.0
            || board.height <= 0.0;
        let mut board_clips = Vec::with_capacity(board.clips.len());
        if !clipped_out && !collect_clips(&board.clips, paths, worlds, &mut board_clips) {
            clipped_out = true;
        }
        let mut entries = Vec::new();
        if !clipped_out {
            let mut clips = Vec::new();
            for &root in &board.roots {
                walk_hit(
                    board,
                    root,
                    1.0,
                    &mut clips,
                    floats,
                    colors,
                    paths,
                    text_state,
                    worlds,
                    &mut entries,
                );
            }
        }
        Self {
            width: board.width,
            height: board.height,
            board_clips,
            clipped_out,
            entries,
        }
    }

    /// Top-most visible clipped-in node at artboard point `p` matching `include(id)`.
    pub(crate) fn hit_top(&self, p: P, mut include: impl FnMut(u32) -> bool) -> Option<u32> {
        if self.clipped_out || !p.iter().all(|v| v.is_finite()) {
            return None;
        }
        if p[0] < 0.0 || p[0] > self.width || p[1] < 0.0 || p[1] > self.height {
            return None;
        }
        if !self.board_clips.iter().all(|c| c.contains(p)) {
            return None;
        }
        for e in self.entries.iter().rev() {
            if !include(e.id) {
                continue;
            }
            if !e.clips.iter().all(|c| c.contains(p)) {
                continue;
            }
            if raw_node_hit(&e.geom, e.world, e.fill, e.stroke, p, 0.0) {
                return Some(e.id);
            }
        }
        None
    }
}

fn finite_mat(m: Mat2D) -> bool {
    m.0.iter().all(|v| v.is_finite())
}

fn collect_clips<'a>(
    defs: &[ClipDef],
    paths: &'a [Path],
    worlds: &[Mat2D],
    out: &mut Vec<HitClip<'a>>,
) -> bool {
    for c in defs {
        let Some(path) = paths.get(c.path) else {
            return false;
        };
        let Some(&world) = worlds.get(c.source_node) else {
            return false;
        };
        if path.verbs.is_empty() || !finite_mat(world) {
            return false;
        }
        out.push(HitClip {
            path,
            world,
            rule: c.rule,
        });
    }
    true
}

fn paint_source_visible(src: &PaintSource, colors: &[u32]) -> bool {
    match src {
        // An unstyled Fill/Stroke without child color still hits in P3 tests (`sm_pointer.rs`).
        PaintSource::None => true,
        PaintSource::Solid(c) => colors.get(*c).is_some_and(|argb| (argb >> 24) > 0),
        PaintSource::Linear { stops, .. } | PaintSource::Radial { stops, .. } => stops
            .iter()
            .any(|s| colors.get(s.color).is_some_and(|argb| (argb >> 24) > 0)),
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_hit<'a>(
    board: &ArtboardDef,
    idx: usize,
    parent_opacity: f32,
    clips: &mut Vec<HitClip<'a>>,
    floats: &[f32],
    colors: &[u32],
    paths: &'a [Path],
    text_state: &'a TextCache,
    worlds: &[Mat2D],
    out: &mut Vec<HitEntry<'a>>,
) {
    let n = &board.nodes[idx];
    let op = floats[n.transform.opacity];
    let eff_op = if op.is_finite() {
        parent_opacity * op.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if !eff_op.is_finite() || eff_op <= 0.0 {
        return;
    }
    let world = worlds[idx];
    if !finite_mat(world) {
        return;
    }
    let saved_clips = clips.len();
    if !collect_clips(&n.clips, paths, worlds, clips) {
        clips.truncate(saved_clips);
        return;
    }
    match &n.kind {
        NodeKind::Group | NodeKind::Bone { .. } => {}
        NodeKind::Shape(s) => {
            if s.mask.is_none() {
                let path = &paths[s.path];
                if !path.verbs.is_empty() {
                    let mut fill = None;
                    let mut stroke = 0.0_f32;
                    let mut any_visible_paint = false;
                    for paint in &s.paints {
                        let visible = paint_source_visible(&paint.source, colors);
                        match paint.kind {
                            PaintKind::Fill(rule) => {
                                fill = fill.or(Some(rule));
                                any_visible_paint |= visible;
                            }
                            PaintKind::Stroke { thickness, .. } => {
                                let t = floats[thickness];
                                if t.is_finite() && t > 0.0 {
                                    stroke = stroke.max(t);
                                    any_visible_paint |= visible;
                                }
                            }
                        }
                    }
                    if any_visible_paint && (fill.is_some() || stroke > 0.0) {
                        out.push(HitEntry {
                            id: n.id,
                            world,
                            geom: Cow::Borrowed(path),
                            fill,
                            stroke,
                            clips: clips.clone(),
                        });
                    }
                }
            }
        }
        NodeKind::Image { width, height, .. } => {
            let (w, h) = (floats[*width], floats[*height]);
            if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
                out.push(HitEntry {
                    id: n.id,
                    world,
                    geom: Cow::Owned(Path::rect(w, h)),
                    fill: Some(FillRule::NonZero),
                    stroke: 0.0,
                    clips: clips.clone(),
                });
            }
        }
        NodeKind::Text(t) => {
            let [w, h] = text_state.box_size(t.text_idx);
            if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
                if let Some((slot, _)) = t.clip_path {
                    let clip_path = text_state.slot_path(slot);
                    if clip_path.verbs.is_empty() {
                        clips.truncate(saved_clips);
                        return;
                    }
                    clips.push(HitClip {
                        path: clip_path,
                        world,
                        rule: FillRule::NonZero,
                    });
                }
                out.push(HitEntry {
                    id: n.id,
                    world,
                    geom: Cow::Owned(Path::rect(w, h)),
                    fill: Some(FillRule::NonZero),
                    stroke: 0.0,
                    clips: clips.clone(),
                });
            }
        }
        NodeKind::Component(c) => {
            if let Some([w, h]) = c.target_size
                && w.is_finite()
                && h.is_finite()
                && w > 0.0
                && h > 0.0
            {
                let geom = Path {
                    verbs: vec![
                        vbie_draw::Verb::Move,
                        vbie_draw::Verb::Line,
                        vbie_draw::Verb::Line,
                        vbie_draw::Verb::Line,
                        vbie_draw::Verb::Close,
                    ],
                    points: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]],
                };
                out.push(HitEntry {
                    id: n.id,
                    world,
                    geom: Cow::Owned(geom),
                    fill: Some(FillRule::NonZero),
                    stroke: 0.0,
                    clips: clips.clone(),
                });
            }
        }
    }
    for &c in &n.children {
        walk_hit(
            board, c, eff_op, clips, floats, colors, paths, text_state, worlds, out,
        );
    }
    clips.truncate(saved_clips);
}

#[cfg(test)]
#[path = "hit_tests.rs"]
mod tests;
