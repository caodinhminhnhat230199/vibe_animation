//! Path measuring: contours, arc length, sub-path extraction.
use vbie_draw::{Path, Verb};

pub(crate) const FLATTEN_TOLERANCE: f32 = 0.1;
const MAX_CHORDS: usize = 100;

type Pt = [f32; 2];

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
    /// Control points and the cumulative chord length at `t = i / N` (`table[0] = 0`).
    Cubic([Pt; 4], Vec<f32>),
}

struct Piece {
    seg: Seg,
    start: f32,
    len: f32,
}

impl Seg {
    fn cubic(c: [Pt; 4]) -> Seg {
        // Wang's formula: chords needed to stay within the tolerance.
        let d2 = |a: Pt, b: Pt, e: Pt| {
            dist(
                [0.0, 0.0],
                [a[0] - 2.0 * b[0] + e[0], a[1] - 2.0 * b[1] + e[1]],
            )
        };
        let m = d2(c[0], c[1], c[2]).max(d2(c[1], c[2], c[3]));
        // NaN casts to 0 and +inf saturates, so the clamp also bounds hostile input.
        let n = ((0.75 * m / FLATTEN_TOLERANCE).sqrt().ceil() as usize).clamp(1, MAX_CHORDS);
        let mut table = Vec::with_capacity(n + 1);
        let (mut acc, mut prev) = (0.0, c[0]);
        table.push(0.0);
        for i in 1..=n {
            let p = split(c, i as f32 / n as f32).0[3];
            acc += dist(prev, p);
            table.push(acc);
            prev = p;
        }
        Seg::Cubic(c, table)
    }

    fn len(&self) -> f32 {
        match self {
            Seg::Line(a, b) => dist(*a, *b),
            Seg::Cubic(_, table) => table.last().copied().unwrap_or(0.0),
        }
    }
}

/// Parameter `t` at arc length `d`, linear between table entries.
fn t_at(table: &[f32], d: f32) -> f32 {
    let n = table.len() - 1;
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

    fn push(&mut self, seg: Seg) {
        let len = seg.len();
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
    pub(crate) fn extract(&self, from: f32, to: f32, out: &mut Path, continue_subpath: bool) {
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
                    Seg::Cubic(c, _) => {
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
            let (first, rest): (Pt, Vec<Pt>) = match &p.seg {
                Seg::Line(a, b) => {
                    let at = |d: f32| match d {
                        d if d <= 0.0 => *a,
                        d if d >= p.len => *b,
                        d => lerp(*a, *b, d / p.len),
                    };
                    (at(d0), vec![at(d1)])
                }
                Seg::Cubic(c, table) => {
                    let t0 = if d0 <= 0.0 { 0.0 } else { t_at(table, d0) };
                    let t1 = if d1 >= p.len { 1.0 } else { t_at(table, d1) };
                    let mut sub = *c;
                    if t1 < 1.0 {
                        sub = split(sub, t1).0;
                    }
                    if t0 > 0.0 {
                        sub = split(sub, t0 / t1).1;
                    }
                    (sub[0], sub[1..].to_vec())
                }
            };
            if !started {
                out.verbs.push(Verb::Move);
                out.points.push(first);
                started = true;
            }
            out.verbs.push(if rest.len() == 1 {
                Verb::Line
            } else {
                Verb::Cubic
            });
            out.points.extend(rest);
        }
    }
}

/// Splits `path` into contours (one per `M`); zero-length and non-finite contours are dropped.
pub(crate) fn measure(path: &Path) -> Vec<Contour> {
    let mut out = Vec::new();
    let keep = |out: &mut Vec<Contour>, c: Contour| {
        if c.length > 0.0 && c.length.is_finite() {
            out.push(c);
        }
    };
    let mut cur = Contour::new([0.0, 0.0]);
    let mut last = cur.start;
    let mut pts = path.points.iter().copied();
    for verb in &path.verbs {
        match verb {
            Verb::Move => {
                let Some(p) = pts.next() else { break };
                keep(&mut out, std::mem::replace(&mut cur, Contour::new(p)));
                last = p;
            }
            Verb::Line => {
                let Some(p) = pts.next() else { break };
                cur.push(Seg::Line(last, p));
                last = p;
            }
            Verb::Cubic => {
                let (Some(a), Some(b), Some(p)) = (pts.next(), pts.next(), pts.next()) else {
                    break;
                };
                cur.push(Seg::cubic([last, a, b, p]));
                last = p;
            }
            Verb::Close => {
                let start = cur.start;
                if dist(last, start) > 0.0 {
                    cur.push(Seg::Line(last, start));
                    cur.close_line = true;
                }
                cur.closed = true;
                keep(&mut out, std::mem::replace(&mut cur, Contour::new(start)));
                last = start;
            }
        }
    }
    keep(&mut out, cur);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::line;

    fn quarter_circle() -> Path {
        Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[100., 0.], [100., 55.228], [55.228, 100.], [0., 100.]],
        }
    }

    #[test]
    fn huge_line_length_does_not_overflow() {
        let len = measure(&line(0., 0., 3e19, 4e19))[0].length();
        assert!(((len - 5e19) / 5e19).abs() < 1e-6, "{len}");
    }

    #[test]
    fn line_and_rect_lengths() {
        let c = measure(&line(0., 0., 100., 0.));
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].length(), 100.);
        let c = measure(&Path::rect(100., 50.));
        assert_eq!(c.len(), 1);
        assert!(c[0].closed());
        assert_eq!(c[0].length(), 300.);
    }

    #[test]
    fn quarter_circle_length() {
        let c = measure(&quarter_circle());
        assert!((c[0].length() - 157.08).abs() < 0.1, "{}", c[0].length());
    }

    #[test]
    fn zero_length_and_non_finite_contours_are_dropped() {
        let mut p = line(5., 5., 5., 5.);
        p.verbs
            .extend([Verb::Move, Verb::Line, Verb::Move, Verb::Line]);
        p.points
            .extend([[0., 0.], [f32::NAN, 0.], [0., 0.], [f32::INFINITY, 0.]]);
        assert!(measure(&p).is_empty());
        let mut c = quarter_circle();
        c.points[1] = [f32::NAN, f32::INFINITY];
        assert!(measure(&c).is_empty());
    }

    #[test]
    fn full_extract_is_verbatim_and_partial_is_open() {
        let rect = Path::rect(100., 50.);
        let c = &measure(&rect)[0];
        let mut out = Path::default();
        c.extract(-1., 1000., &mut out, false);
        assert_eq!(out, rect);
        let mut out = Path::default();
        c.extract(0., 150., &mut out, false);
        assert_eq!(
            out.verbs,
            [Verb::Move, Verb::Line, Verb::Line],
            "no Z when partial"
        );
        let mut out = Path::default();
        c.extract(10., 10., &mut out, false);
        assert!(out.verbs.is_empty());
    }

    #[test]
    fn verbatim_extract_honors_continue_subpath() {
        let c = &measure(&Path::rect(100., 50.))[0];
        let mut out = Path::default();
        c.extract(0., 300., &mut out, true);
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
        let c = &measure(&p)[0];
        assert_eq!(c.length(), 150.);
        let mut out = Path::default();
        c.extract(50., 100., &mut out, false);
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
        assert_eq!(measure(&p).len(), 1);
    }

    #[test]
    fn line_after_close_starts_at_contour_start() {
        let mut p = Path::rect(100., 50.);
        p.verbs.push(Verb::Line);
        p.points.push([-50., 0.]);
        let c = measure(&p);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].length(), 25.);
    }
}
