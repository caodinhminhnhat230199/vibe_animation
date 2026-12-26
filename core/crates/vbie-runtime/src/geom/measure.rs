//! Path measuring: contours, arc length, sub-path extraction with reusable scratch buffers.
use vbie_draw::{Path, Verb};

pub(crate) const FLATTEN_TOLERANCE: f32 = 0.1;
const MAX_CHORDS: usize = 100;
/// Caps cumulative f32 chord-table entries per measured path to prevent hundreds of MiB
/// transient spikes on hostile 2M-point cubic inputs while keeping normal paths exact.
pub(crate) const MAX_TOTAL_CHORDS: usize = 256_000;

type Pt = [f32; 2];

#[derive(Default)]
pub(crate) struct PathScratch {
    contours: Vec<Contour>,
    contour_count: usize,
    pub(crate) chords: Vec<f32>,
    pub(crate) pattern: Vec<f64>,
    pub(crate) lengths: Vec<f32>,
    pub(crate) tmp_path: Path,
}

impl PathScratch {
    pub(crate) fn contours(&self) -> &[Contour] {
        &self.contours[..self.contour_count]
    }
}

fn dist(a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    super::length(dx, dy)
}

fn lerp(a: Pt, b: Pt, t: f32) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// de Casteljau split of a cubic at `t`: (left, right).
fn split(c: [Pt; 4], t: f32) -> ([Pt; 4], [Pt; 4]) {
    let (ab, bc, cd) = (
        lerp(c[0], c[1], t),
        lerp(c[1], c[2], t),
        lerp(c[2], c[3], t),
    );
    let (abc, bcd) = (lerp(ab, bc, t), lerp(bc, cd, t));
    let m = lerp(abc, bcd, t);
    ([c[0], ab, abc, m], [m, bcd, cd, c[3]])
}

enum Seg {
    Line(Pt, Pt),
    /// Control points and `[offset, offset + len)` slice inside `PathScratch::chords`.
    Cubic([Pt; 4], usize, usize),
}

enum Cut {
    Line(Pt, Pt),
    Cubic([Pt; 4]),
}

struct Piece {
    seg: Seg,
    start: f32,
    len: f32,
}

impl Seg {
    fn cubic(c: [Pt; 4], chords: &mut Vec<f32>, per_cubic_cap: usize) -> Seg {
        // Wang's formula: chords needed to stay within the tolerance.
        let d2 = |a: Pt, b: Pt, e: Pt| {
            dist(
                [0.0, 0.0],
                [a[0] - 2.0 * b[0] + e[0], a[1] - 2.0 * b[1] + e[1]],
            )
        };
        let m = d2(c[0], c[1], c[2]).max(d2(c[1], c[2], c[3]));
        // NaN casts to 0 and +inf saturates, so the clamp also bounds hostile input.
        let n = ((0.75 * m / FLATTEN_TOLERANCE).sqrt().ceil() as usize).clamp(1, per_cubic_cap);
        let offset = chords.len();
        let required = offset + n + 1;
        if required > chords.capacity() {
            let capacity = required.max(chords.capacity() * 2).min(MAX_TOTAL_CHORDS);
            chords.reserve_exact(capacity - offset);
        }
        let (mut acc, mut prev) = (0.0, c[0]);
        chords.push(0.0);
        for i in 1..=n {
            let p = split(c, i as f32 / n as f32).0[3];
            acc += dist(prev, p);
            chords.push(acc);
            prev = p;
        }
        Seg::Cubic(c, offset, n + 1)
    }

    fn len(&self, chords: &[f32]) -> f32 {
        match *self {
            Seg::Line(a, b) => dist(a, b),
            Seg::Cubic(_, offset, len) => len
                .checked_sub(1)
                .and_then(|last| chords.get(offset + last).copied())
                .unwrap_or(0.0),
        }
    }
}

/// Parameter `t` at arc length `d`, linear between table entries.
fn t_at(table: &[f32], d: f32) -> f32 {
    let n = table.len().saturating_sub(1);
    if n == 0 {
        return 0.0;
    }
    let i = table.partition_point(|&l| l <= d).clamp(1, n);
    let (l0, l1) = (table[i - 1], table[i]);
    let f = if l1 > l0 {
        ((d - l0) / (l1 - l0)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((i - 1) as f32 + f) / n as f32
}

/// One subpath of a measured path, with its arc length.
pub(crate) struct Contour {
    start: Pt,
    pieces: Vec<Piece>,
    closed: bool,
    /// The last piece is the line a `Z` added; a verbatim copy writes it back as `Z`.
    close_line: bool,
    length: f32,
}

impl Contour {
    fn new(start: Pt) -> Contour {
        Contour {
            start,
            pieces: Vec::new(),
            closed: false,
            close_line: false,
            length: 0.0,
        }
    }

    fn reset(&mut self, start: Pt) {
        self.start = start;
        self.pieces.clear();
        self.closed = false;
        self.close_line = false;
        self.length = 0.0;
    }

    fn push(&mut self, seg: Seg, chords: &[f32]) {
        let len = seg.len(chords);
        self.pieces.push(Piece {
            seg,
            start: self.length,
            len,
        });
        self.length += len;
    }

    pub(crate) fn length(&self) -> f32 {
        self.length
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    /// Appends the part between arc lengths `from` and `to`. The whole contour is copied
    /// verbatim (with `Z`); a part is open. `continue_subpath` omits the initial `M`, and a
    /// continued whole contour ends with its closing line instead of `Z`.
    pub(crate) fn extract(
        &self,
        from: f32,
        to: f32,
        chords: &[f32],
        out: &mut Path,
        continue_subpath: bool,
    ) {
        if from <= 0.0 && to >= self.length {
            if !continue_subpath {
                out.verbs.push(Verb::Move);
                out.points.push(self.start);
            }
            let n = self.pieces.len() - usize::from(self.close_line && !continue_subpath);
            for p in &self.pieces[..n] {
                match &p.seg {
                    Seg::Line(_, b) => {
                        out.verbs.push(Verb::Line);
                        out.points.push(*b);
                    }
                    Seg::Cubic(c, _, _) => {
                        out.verbs.push(Verb::Cubic);
                        out.points.extend(&c[1..]);
                    }
                }
            }
            if self.closed && !continue_subpath {
                out.verbs.push(Verb::Close);
            }
            return;
        }
        // NaN bounds collapse to the contour ends here.
        let (from, to) = (from.max(0.0), to.min(self.length));
        if from >= to {
            return;
        }
        let mut started = continue_subpath;
        for p in &self.pieces {
            if p.len <= 0.0 || p.start + p.len <= from || p.start >= to {
                continue;
            }
            let (d0, d1) = (from - p.start, to - p.start);
            let cut = match &p.seg {
                Seg::Line(a, b) => {
                    let at = |d: f32| match d {
                        d if d <= 0.0 => *a,
                        d if d >= p.len => *b,
                        d => lerp(*a, *b, d / p.len),
                    };
                    Cut::Line(at(d0), at(d1))
                }
                &Seg::Cubic(c, offset, len) => {
                    let table = &chords[offset..offset + len];
                    let t0 = if d0 <= 0.0 { 0.0 } else { t_at(table, d0) };
                    let t1 = if d1 >= p.len { 1.0 } else { t_at(table, d1) };
                    let mut sub = c;
                    if t1 < 1.0 {
                        sub = split(sub, t1).0;
                    }
                    if t0 > 0.0 {
                        sub = split(sub, t0 / t1).1;
                    }
                    Cut::Cubic(sub)
                }
            };
            match cut {
                Cut::Line(first, end) => {
                    if !started {
                        out.verbs.push(Verb::Move);
                        out.points.push(first);
                        started = true;
                    }
                    out.verbs.push(Verb::Line);
                    out.points.push(end);
                }
                Cut::Cubic(sub) => {
                    if !started {
                        out.verbs.push(Verb::Move);
                        out.points.push(sub[0]);
                        started = true;
                    }
                    out.verbs.push(Verb::Cubic);
                    out.points.extend_from_slice(&sub[1..]);
                }
            }
        }
    }
}

fn cubic_tangent(c: [Pt; 4], t: f32) -> [f32; 2] {
    let u = f64::from(t);
    let om = 1.0 - u;
    let d01x = f64::from(c[1][0]) - f64::from(c[0][0]);
    let d01y = f64::from(c[1][1]) - f64::from(c[0][1]);
    let d12x = f64::from(c[2][0]) - f64::from(c[1][0]);
    let d12y = f64::from(c[2][1]) - f64::from(c[1][1]);
    let d23x = f64::from(c[3][0]) - f64::from(c[2][0]);
    let d23y = f64::from(c[3][1]) - f64::from(c[2][1]);
    let mut dx = 3.0 * om * om * d01x + 6.0 * om * u * d12x + 3.0 * u * u * d23x;
    let mut dy = 3.0 * om * om * d01y + 6.0 * om * u * d12y + 3.0 * u * u * d23y;
    if dx.hypot(dy) <= 1e-9 {
        let (ax, ay) = if u < 0.5 {
            (
                f64::from(c[2][0]) - f64::from(c[0][0]),
                f64::from(c[2][1]) - f64::from(c[0][1]),
            )
        } else {
            (
                f64::from(c[3][0]) - f64::from(c[1][0]),
                f64::from(c[3][1]) - f64::from(c[1][1]),
            )
        };
        if ax.hypot(ay) > 1e-9 {
            (dx, dy) = (ax, ay);
        } else {
            dx = f64::from(c[3][0]) - f64::from(c[0][0]);
            dy = f64::from(c[3][1]) - f64::from(c[0][1]);
        }
    }
    let h = dx.hypot(dy);
    if h > 1e-12 && h.is_finite() {
        [(dx / h) as f32, (dy / h) as f32]
    } else {
        [1.0, 0.0]
    }
}

/// Samples position and unit tangent along the first non-empty contour of `path`
/// at normalized arc-length fraction `t` (wrapped `[0, 1)` when closed, clamped
/// `[0, 1]` when open). Non-finite `t` defaults to `0.0`.
pub(crate) fn sample_point_and_tangent(path: &Path, t: f32) -> Option<(Pt, [f32; 2])> {
    let mut scratch = PathScratch::default();
    measure_into(path, &mut scratch);
    sample_measured(&scratch, t)
}

pub(crate) fn sample_measured(scratch: &PathScratch, t: f32) -> Option<(Pt, [f32; 2])> {
    let c = scratch.contours().first()?;
    if c.length <= 0.0 || !c.length.is_finite() {
        return None;
    }
    let t = if t.is_finite() { t } else { 0.0 };
    let u = if c.closed {
        let wrapped = t.rem_euclid(1.0);
        if wrapped >= 1.0 { 0.0 } else { wrapped }
    } else {
        t.clamp(0.0, 1.0)
    };
    let d = (f64::from(u) * f64::from(c.length)) as f32;
    let piece = c
        .pieces
        .get(c.pieces.partition_point(|p| p.start + p.len < d)..)?
        .iter()
        .find(|p| p.len > 0.0)
        .or_else(|| c.pieces.iter().rfind(|p| p.len > 0.0))?;
    let local_d = (d - piece.start).clamp(0.0, piece.len);
    match &piece.seg {
        Seg::Line(a, b) => {
            let frac = if piece.len > 0.0 {
                local_d / piece.len
            } else {
                0.0
            };
            let pos = lerp(*a, *b, frac);
            let dx = f64::from(b[0]) - f64::from(a[0]);
            let dy = f64::from(b[1]) - f64::from(a[1]);
            let h = dx.hypot(dy);
            if h <= 1e-12 || !h.is_finite() {
                return None;
            }
            Some((pos, [(dx / h) as f32, (dy / h) as f32]))
        }
        &Seg::Cubic(pts, offset, len) => {
            let table = &scratch.chords[offset..offset + len];
            let ct = if local_d <= 0.0 {
                0.0
            } else if local_d >= piece.len {
                1.0
            } else {
                t_at(table, local_d)
            };
            let pos = split(pts, ct).0[3];
            Some((pos, cubic_tangent(pts, ct)))
        }
    }
}

/// `count + 1` points of `path` at the offsets `i / count` a Follow path constraint takes; empty when it has no length.
pub fn sample_points(path: &Path, count: u16) -> Vec<[f32; 2]> {
    let mut scratch = PathScratch::default();
    measure_into(path, &mut scratch);
    (0..=count)
        .map(|i| f32::from(i) / f32::from(count.max(1)))
        .map(|t| sample_measured(&scratch, t).map(|(point, _)| point))
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// Splits `path` into contours into `scratch` (one per `M`), reusing buffers;
/// zero-length and non-finite contours are dropped.
pub(crate) fn measure_into(path: &Path, scratch: &mut PathScratch) {
    scratch.chords.clear();
    let cubics = path
        .verbs
        .iter()
        .filter(|v| **v == Verb::Cubic)
        .count()
        .max(1);
    // Every table needs one entry for the starting point in addition to its chords.
    let per_cubic_cap = (MAX_TOTAL_CHORDS / cubics)
        .saturating_sub(1)
        .clamp(1, MAX_CHORDS);
    let mut count = 0;
    let mut last = [0.0, 0.0];
    let mut pts = path.points.iter().copied();
    let mut current = reset_contour(&mut scratch.contours, count, last);
    for verb in &path.verbs {
        match verb {
            Verb::Move => {
                let Some(p) = pts.next() else { break };
                count += usize::from(current.length > 0.0 && current.length.is_finite());
                current = reset_contour(&mut scratch.contours, count, p);
                last = p;
            }
            Verb::Line => {
                let Some(p) = pts.next() else { break };
                current.push(Seg::Line(last, p), &scratch.chords);
                last = p;
            }
            Verb::Cubic => {
                let (Some(a), Some(b), Some(p)) = (pts.next(), pts.next(), pts.next()) else {
                    break;
                };
                let remaining = MAX_TOTAL_CHORDS - scratch.chords.len();
                let seg = if remaining >= 2 {
                    Seg::cubic(
                        [last, a, b, p],
                        &mut scratch.chords,
                        per_cubic_cap.min(remaining - 1),
                    )
                } else {
                    Seg::Line(last, p)
                };
                current.push(seg, &scratch.chords);
                last = p;
            }
            Verb::Close => {
                let start = current.start;
                if dist(last, start) > 0.0 {
                    current.push(Seg::Line(last, start), &scratch.chords);
                    current.close_line = true;
                }
                current.closed = true;
                count += usize::from(current.length > 0.0 && current.length.is_finite());
                current = reset_contour(&mut scratch.contours, count, start);
                last = start;
            }
        }
    }
    scratch.contour_count = count + usize::from(current.length > 0.0 && current.length.is_finite());
}

fn reset_contour(contours: &mut Vec<Contour>, index: usize, start: Pt) -> &mut Contour {
    if index == contours.len() {
        contours.push(Contour::new(start));
    }
    let contour = &mut contours[index];
    contour.reset(start);
    contour
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::line;

    fn measure(path: &Path) -> (Vec<Contour>, Vec<f32>) {
        let mut s = PathScratch::default();
        measure_into(path, &mut s);
        s.contours.truncate(s.contour_count);
        (s.contours, s.chords)
    }

    fn quarter_circle() -> Path {
        Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[100., 0.], [100., 55.228], [55.228, 100.], [0., 100.]],
        }
    }

    #[test]
    fn huge_line_length_does_not_overflow() {
        let len = measure(&line(0., 0., 3e19, 4e19)).0[0].length();
        assert!(((len - 5e19) / 5e19).abs() < 1e-6, "{len}");
    }

    #[test]
    fn line_and_rect_lengths() {
        let (c, _) = measure(&line(0., 0., 100., 0.));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].length(), 100.);
        let (c, _) = measure(&Path::rect(100., 50.));
        assert_eq!(c.len(), 1);
        assert!(c[0].closed());
        assert_eq!(c[0].length(), 300.);
    }

    #[test]
    fn quarter_circle_length() {
        let (c, _) = measure(&quarter_circle());
        assert!((c[0].length() - 157.08).abs() < 0.1, "{}", c[0].length());
    }

    #[test]
    fn zero_length_and_non_finite_contours_are_dropped() {
        let mut p = line(5., 5., 5., 5.);
        p.verbs
            .extend([Verb::Move, Verb::Line, Verb::Move, Verb::Line]);
        p.points
            .extend([[0., 0.], [f32::NAN, 0.], [0., 0.], [f32::INFINITY, 0.]]);
        assert!(measure(&p).0.is_empty());
        let mut c = quarter_circle();
        c.points[1] = [f32::NAN, f32::INFINITY];
        assert!(measure(&c).0.is_empty());
    }

    #[test]
    fn full_extract_is_verbatim_and_partial_is_open() {
        let rect = Path::rect(100., 50.);
        let (cs, ch) = measure(&rect);
        let c = &cs[0];
        let mut out = Path::default();
        c.extract(-1., 1000., &ch, &mut out, false);
        assert_eq!(out, rect);
        let mut out = Path::default();
        c.extract(0., 150., &ch, &mut out, false);
        assert_eq!(
            out.verbs,
            [Verb::Move, Verb::Line, Verb::Line],
            "no Z when partial"
        );
        let mut out = Path::default();
        c.extract(10., 10., &ch, &mut out, false);
        assert!(out.verbs.is_empty());
    }

    #[test]
    fn verbatim_extract_honors_continue_subpath() {
        let (cs, ch) = measure(&Path::rect(100., 50.));
        let mut out = Path::default();
        cs[0].extract(0., 300., &ch, &mut out, true);
        // No M, and the closing side is an explicit L instead of a Z back to another start.
        assert_eq!(out.verbs, [Verb::Line; 4]);
        assert_eq!(out.points[3], [-50., -25.]);
    }

    #[test]
    fn mid_cubic_cut_is_exact() {
        // Collinear cubic with evenly spaced controls: arc length is linear in t (length 150).
        let p = Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[0., 0.], [30., 40.], [60., 80.], [90., 120.]],
        };
        let (cs, ch) = measure(&p);
        let c = &cs[0];
        assert_eq!(c.length(), 150.);
        let mut out = Path::default();
        c.extract(50., 100., &ch, &mut out, false);
        assert_eq!(
            crate::geom::dump(out),
            "DEFINE_PATH 1 M 30.000 40.000 C 40.000 53.333 50.000 66.667 60.000 80.000\n"
        );
    }

    #[test]
    fn verb_points_mismatch_does_not_panic() {
        let p = Path {
            verbs: vec![Verb::Move, Verb::Line, Verb::Cubic],
            points: vec![[0., 0.], [10., 0.], [1., 1.]],
        };
        assert_eq!(measure(&p).0.len(), 1);
    }

    #[test]
    fn line_after_close_starts_at_contour_start() {
        let mut p = Path::rect(100., 50.);
        p.verbs.push(Verb::Line);
        p.points.push([-50., 0.]);
        let (c, _) = measure(&p);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].length(), 25.);
    }

    #[test]
    fn huge_cubic_path_caps_chord_table_memory() {
        let n = 10_000;
        let mut verbs = Vec::with_capacity(n + 1);
        let mut points = Vec::with_capacity(n * 3 + 1);
        verbs.push(Verb::Move);
        points.push([0.0, 0.0]);
        for i in 0..n {
            verbs.push(Verb::Cubic);
            let x = i as f32;
            points.push([x, 5000.0]);
            points.push([x + 0.5, -5000.0]);
            points.push([x + 1.0, 0.0]);
        }
        let mut scratch = PathScratch::default();
        measure_into(&Path { verbs, points }, &mut scratch);
        // 10,000 cubics with 101 entries each would exceed the hard budget.
        assert!(
            scratch.chords.len() <= MAX_TOTAL_CHORDS
                && scratch.chords.capacity() <= MAX_TOTAL_CHORDS,
            "{}",
            scratch.chords.len()
        );
    }

    #[test]
    fn shrinking_the_measured_contours_retains_their_piece_buffers() {
        let mut path = line(0., 0., 2., 0.);
        path.verbs.extend([Verb::Move, Verb::Line]);
        path.points.extend([[4., 0.], [6., 0.]]);
        let mut scratch = PathScratch::default();
        measure_into(&path, &mut scratch);
        let held = scratch.contours[1].pieces.capacity();
        assert!(held > 0);
        measure_into(&line(0., 0., 3., 0.), &mut scratch);
        assert_eq!(
            scratch
                .contours
                .get(1)
                .map(|contour| contour.pieces.capacity()),
            Some(held)
        );
    }

    #[test]
    fn sample_point_and_tangent_open_closed_and_cubic() {
        assert!(sample_point_and_tangent(&Path::default(), 0.5).is_none());

        let seg = line(0., 10., 100., 10.);
        let (p0, t0) = sample_point_and_tangent(&seg, -1.0).unwrap();
        let (p1, t1) = sample_point_and_tangent(&seg, 2.0).unwrap();
        let (p_nan, _) = sample_point_and_tangent(&seg, f32::NAN).unwrap();
        assert_eq!(p0, [0., 10.]);
        assert_eq!(p_nan, [0., 10.]);
        assert_eq!(p1, [100., 10.]);
        assert!((t0[0] - 1.0).abs() < 1e-5 && t0[1].abs() < 1e-5);
        assert!((t1[0] - 1.0).abs() < 1e-5 && t1[1].abs() < 1e-5);

        assert_eq!(sample_points(&seg, 2), [[0., 10.], [50., 10.], [100., 10.]]);
        assert!(sample_points(&Path::default(), 4).is_empty());
        let ring = sample_points(&Path::rect(100., 50.), 6);
        assert_eq!((ring.len(), ring[0]), (7, ring[6]));

        // Closed rectangle wraps t outside [0, 1) cleanly.
        let rect = Path::rect(100., 50.);
        assert_eq!(
            sample_point_and_tangent(&rect, 0.25),
            sample_point_and_tangent(&rect, 1.25)
        );
        assert_eq!(
            sample_point_and_tangent(&rect, 0.75),
            sample_point_and_tangent(&rect, -0.25)
        );

        // Quarter circle cubic derivative tangent at midpoint (-sin45, cos45).
        let (pm, tm) = sample_point_and_tangent(&quarter_circle(), 0.5).unwrap();
        assert!((pm[0] - 70.71).abs() < 0.5 && (pm[1] - 70.71).abs() < 0.5);
        assert!((tm[0] + std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02);
        assert!((tm[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02);

        // Zero control handle at start falls back cleanly without NaN.
        let degenerate_handle = Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[0., 0.], [0., 0.], [50., 0.], [100., 0.]],
        };
        let (pd, td) = sample_point_and_tangent(&degenerate_handle, 0.0).unwrap();
        assert_eq!(pd, [0., 0.]);
        assert!((td[0] - 1.0).abs() < 1e-5 && td[1].abs() < 1e-5);
    }
}
