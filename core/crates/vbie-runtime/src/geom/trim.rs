//! TrimPath: keep a fraction of a path's length, optionally offset and wrapped.
use vbie_draw::Path;
use vbie_schema::TrimMode;

use super::measure::{Contour, PathScratch, measure_into};

/// Keeps `[start, end]` (fractions of the length) shifted by `offset`, wrapping past the end,
/// writing into `out` and reusing `scratch` buffers.
pub(crate) fn trim_into(
    path: &Path,
    start: f32,
    end: f32,
    offset: f32,
    mode: TrimMode,
    out: &mut Path,
    scratch: &mut PathScratch,
) {
    out.verbs.clear();
    out.points.clear();
    // NaN falls back to the defaults; infinities clamp.
    let mut a = if start.is_nan() {
        0.0
    } else {
        start.clamp(0.0, 1.0)
    };
    let mut b = if end.is_nan() {
        1.0
    } else {
        end.clamp(0.0, 1.0)
    };
    if a > b {
        std::mem::swap(&mut a, &mut b);
    }
    if b - a >= 1.0 {
        out.verbs.extend_from_slice(&path.verbs);
        out.points.extend_from_slice(&path.points);
        return;
    }
    if a == b {
        return;
    }
    // Only the fractional part matters; reducing first keeps huge offsets precise.
    let offset = if offset.is_finite() {
        offset - offset.floor()
    } else {
        0.0
    };
    a += offset;
    b += offset;
    let shift = a.floor();
    a -= shift;
    b -= shift;
    measure_into(path, scratch);
    let contours = scratch.contours();
    let chords = &scratch.chords;
    match mode {
        TrimMode::Sequential => ranges(contours, chords, a, b, out),
        TrimMode::Synchronized => {
            for c in contours {
                ranges(std::slice::from_ref(c), chords, a, b, out);
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn trim(path: &Path, start: f32, end: f32, offset: f32, mode: TrimMode) -> Path {
    let mut out = Path::default();
    let mut scratch = PathScratch::default();
    trim_into(path, start, end, offset, mode, &mut out, &mut scratch);
    out
}

/// Draws `[a, min(b, 1)]`, then the wrapped `[0, b − 1]`, as fractions of the summed length.
/// The wrapped part continues the subpath when it re-enters the same closed contour.
fn ranges(contours: &[Contour], chords: &[f32], a: f32, b: f32, out: &mut Path) {
    let total: f32 = contours.iter().map(Contour::length).sum();
    let before = out.verbs.len();
    span(contours, chords, a * total, b.min(1.0) * total, out, false);
    if b > 1.0 {
        let cont = matches!(contours, [c] if c.closed()) && out.verbs.len() > before;
        span(contours, chords, 0.0, (b - 1.0) * total, out, cont);
    }
}

fn span(contours: &[Contour], chords: &[f32], from: f32, to: f32, out: &mut Path, mut cont: bool) {
    let mut base = 0.0;
    for c in contours {
        let len = c.length();
        if from < base + len && to > base {
            c.extract(from - base, to - base, chords, out, cont);
            cont = false;
        }
        base += len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{dump, line};
    use TrimMode::{Sequential, Synchronized};
    use vbie_draw::Verb;

    fn d(p: Path) -> String {
        dump(p)
            .trim_start_matches("DEFINE_PATH 1 ")
            .trim_end()
            .to_string()
    }

    #[test]
    fn trim_line_middle() {
        let want = "M 25.000 0.000 L 75.000 0.000";
        assert_eq!(
            d(trim(&line(0., 0., 100., 0.), 0.25, 0.75, 0., Sequential)),
            want
        );
        assert_eq!(
            d(trim(&line(0., 0., 100., 0.), 0.75, 0.25, 0., Sequential)),
            want
        );
    }

    #[test]
    fn trim_full_returns_input() {
        let r = Path::rect(100., 50.);
        assert_eq!(trim(&r, 0., 1., 0.3, Sequential), r);
    }

    #[test]
    fn trim_empty() {
        assert!(
            trim(&Path::rect(100., 50.), 0.5, 0.5, 0., Sequential)
                .verbs
                .is_empty()
        );
    }

    #[test]
    fn trim_rect_offset_wraps_on_closed() {
        assert_eq!(
            d(trim(&Path::rect(100., 50.), 0., 0.5, 0.9, Sequential)),
            "M -50.000 5.000 L -50.000 -25.000 L 50.000 -25.000 L 50.000 -5.000"
        );
    }

    #[test]
    fn trim_open_wrap_starts_new_subpath() {
        assert_eq!(
            d(trim(&line(0., 0., 100., 0.), 0., 0.5, 0.75, Sequential)),
            "M 75.000 0.000 L 100.000 0.000 M 0.000 0.000 L 25.000 0.000"
        );
    }

    #[test]
    fn trim_modes() {
        let mut p = line(0., 0., 100., 0.);
        let q = line(0., 10., 50., 10.);
        p.verbs.extend(q.verbs);
        p.points.extend(q.points);
        assert_eq!(
            d(trim(&p, 0., 0.5, 0., Sequential)),
            "M 0.000 0.000 L 75.000 0.000"
        );
        assert_eq!(
            d(trim(&p, 0., 0.5, 0., Synchronized)),
            "M 0.000 0.000 L 50.000 0.000 M 0.000 10.000 L 25.000 10.000"
        );
    }

    fn two_rects() -> Path {
        let mut p = Path::rect(100., 50.);
        let mut q = Path::rect(100., 50.);
        q.points.iter_mut().for_each(|pt| pt[0] += 200.);
        p.verbs.extend(q.verbs);
        p.points.extend(q.points);
        p
    }

    #[test]
    fn synchronized_wrap_continues_each_closed_contour() {
        assert_eq!(
            d(trim(&two_rects(), 0., 0.5, 0.9, Synchronized)),
            "M -50.000 5.000 L -50.000 -25.000 L 50.000 -25.000 L 50.000 -5.000 \
             M 150.000 5.000 L 150.000 -25.000 L 250.000 -25.000 L 250.000 -5.000"
        );
    }

    #[test]
    fn sequential_multi_contour_wrap_starts_with_move() {
        assert_eq!(
            d(trim(&two_rects(), 0., 0.5, 0.75, Sequential)),
            "M 250.000 25.000 L 150.000 25.000 L 150.000 -25.000 \
             M -50.000 -25.000 L 50.000 -25.000 L 50.000 25.000"
        );
    }

    #[test]
    fn trim_cubic_stays_cubic() {
        let q = Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[100., 0.], [100., 55.228], [55.228, 100.], [0., 100.]],
        };
        let t = trim(&q, 0., 0.5, 0., Sequential);
        assert_eq!(t.verbs, [Verb::Move, Verb::Cubic]);
        let last = t.points[t.points.len() - 1];
        assert!(
            (last[0] - 70.711).abs() < 0.05 && (last[1] - 70.711).abs() < 0.05,
            "{last:?}"
        );
    }

    #[test]
    fn hostile_values_stay_finite() {
        let r = Path::rect(100., 50.);
        for (s, e, o) in [
            (f32::NAN, 0.5, 0.),
            (0.2, f32::NAN, f32::NAN),
            (f32::NEG_INFINITY, 0.5, f32::INFINITY),
            (-3., 0.4, 1e30),
            (0.1, 0.6, -1e-9),
        ] {
            let t = trim(&r, s, e, o, Sequential);
            assert!(!t.verbs.is_empty(), "{s} {e} {o}");
            assert!(
                t.points.iter().flatten().all(|v| v.is_finite()),
                "{s} {e} {o}"
            );
        }
    }
}
