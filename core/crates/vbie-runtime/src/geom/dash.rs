//! Dash: split a path into on/off segments along its length.
use vbie_draw::Path;

use super::measure::{PathScratch, measure_into};

/// Beyond this many dashes the path is left undashed.
pub(crate) const MAX_DASHES: usize = 10_000;

/// Dashes `path` with alternating on/off `lengths` starting `offset` into the pattern,
/// writing into `out` and reusing `scratch` buffers.
/// Positions run in f64 and are cast to f32 once per extracted dash.
pub(crate) fn dash_into(
    path: &Path,
    lengths: &[f32],
    offset: f32,
    out: &mut Path,
    scratch: &mut PathScratch,
) {
    out.verbs.clear();
    out.points.clear();
    // Negative and non-finite lengths count as 0.
    scratch.pattern.clear();
    scratch.pattern.extend(lengths.iter().map(|&l| {
        if l > 0.0 && l.is_finite() {
            f64::from(l)
        } else {
            0.0
        }
    }));
    if scratch.pattern.len() % 2 == 1 {
        scratch.pattern.extend_from_within(..);
    }
    let sum: f64 = scratch.pattern.iter().sum();
    if sum <= 0.0 {
        out.verbs.extend_from_slice(&path.verbs);
        out.points.extend_from_slice(&path.points);
        return;
    }
    measure_into(path, scratch);
    // A phase can split one dash over the contour start, hence the + 1 per contour.
    let pairs = (scratch.pattern.len() / 2) as f64;
    let count: f64 = scratch
        .contours()
        .iter()
        .map(|c| ((f64::from(c.length()) / sum).ceil() + 1.0) * pairs)
        .sum();
    if count > MAX_DASHES as f64 {
        out.verbs.extend_from_slice(&path.verbs);
        out.points.extend_from_slice(&path.points);
        return;
    }
    let offset = if offset.is_finite() {
        f64::from(offset)
    } else {
        0.0
    };
    let phase = (offset % sum + sum) % sum;
    for c in scratch.contours() {
        let len = f64::from(c.length());
        let mut pos = -phase;
        // Terminates: each cycle advances by `sum`, and the count check bounds len / sum.
        for (i, &l) in scratch.pattern.iter().enumerate().cycle() {
            if pos >= len {
                break;
            }
            let end = pos + l;
            if i % 2 == 0 && l > 0.0 && end > 0.0 {
                c.extract(
                    pos.max(0.0) as f32,
                    end.min(len) as f32,
                    &scratch.chords,
                    out,
                    false,
                );
            }
            pos = end;
        }
    }
}

#[cfg(test)]
pub(crate) fn dash(path: &Path, lengths: &[f32], offset: f32) -> Path {
    let mut out = Path::default();
    let mut scratch = PathScratch::default();
    dash_into(path, lengths, offset, &mut out, &mut scratch);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{dump, line};
    use vbie_draw::Verb;

    fn subpaths(p: &Path) -> usize {
        p.verbs.iter().filter(|v| **v == Verb::Move).count()
    }

    #[test]
    fn dash_line() {
        let p = dash(&line(0., 0., 100., 0.), &[10., 5.], 0.);
        assert_eq!(subpaths(&p), 7);
        let s = dump(p);
        assert!(s.starts_with(
            "DEFINE_PATH 1 M 0.000 0.000 L 10.000 0.000 M 15.000 0.000 L 25.000 0.000"
        ));
        assert!(s.ends_with("M 90.000 0.000 L 100.000 0.000\n"));
    }

    #[test]
    fn dash_offset() {
        let l = line(0., 0., 100., 0.);
        let p = dash(&l, &[10., 5.], 5.);
        assert!(dump(p.clone()).starts_with(
            "DEFINE_PATH 1 M 0.000 0.000 L 5.000 0.000 M 10.000 0.000 L 20.000 0.000"
        ));
        assert_eq!(dash(&l, &[10., 5.], -10.), p);
    }

    #[test]
    fn dash_odd_pattern_repeats() {
        let p = dash(&line(0., 0., 100., 0.), &[10.], 0.);
        assert_eq!(subpaths(&p), 5);
        assert!(dump(p).ends_with("M 80.000 0.000 L 90.000 0.000\n"));
    }

    #[test]
    fn dash_zero_sum_returns_input() {
        let l = line(0., 0., 100., 0.);
        assert_eq!(dash(&l, &[0., 0.], 0.), l);
        assert_eq!(dash(&l, &[], 0.), l);
        assert!(dash(&l, &[-5., 10.], 0.).verbs.is_empty());
    }

    #[test]
    fn dash_too_many_returns_input() {
        let l = line(0., 0., 10000., 0.);
        assert_eq!(dash(&l, &[0.001, 0.001], 0.), l);
        // Phase 0.5 adds a partial dash at the start: 19 998 units hold exactly 10 000
        // dashes, 20 000 units would hold 10 001 and stay undashed.
        let at_cap = dash(&line(0., 0., 19998., 0.), &[1., 1.], 0.5);
        assert_eq!(subpaths(&at_cap), MAX_DASHES);
        let over = line(0., 0., 20000., 0.);
        assert_eq!(dash(&over, &[1., 1.], 0.5), over);
    }

    #[test]
    fn dash_cubic() {
        let p = Path {
            verbs: vec![Verb::Move, Verb::Cubic],
            points: vec![[0., 0.], [30., 40.], [60., 80.], [90., 120.]],
        };
        assert_eq!(
            dump(dash(&p, &[50., 25.], 0.)),
            "DEFINE_PATH 1 M 0.000 0.000 C 10.000 13.333 20.000 26.667 30.000 40.000 \
             M 45.000 60.000 C 55.000 73.333 65.000 86.667 75.000 100.000\n"
        );
    }

    #[test]
    fn dash_phase_restarts_per_contour() {
        let mut p = line(0., 0., 40., 0.);
        let q = line(0., 10., 100., 10.);
        p.verbs.extend(q.verbs);
        p.points.extend(q.points);
        let s = dump(dash(&p, &[30., 20.], 0.));
        assert!(
            s.starts_with("DEFINE_PATH 1 M 0.000 0.000 L 30.000 0.000 M 0.000 10.000 L 30.000 10.000 M 50.000 10.000"),
            "{s}"
        );
    }

    #[test]
    fn dash_closed_contour_whole_dash_keeps_close() {
        let r = Path::rect(100., 50.);
        assert_eq!(dash(&r, &[1000., 1.], 0.), r);
    }

    #[test]
    fn hostile_values_stay_finite() {
        let l = line(0., 0., 100., 0.);
        for (lengths, offset) in [
            (vec![f32::NAN, 10.], 0.),
            (vec![f32::INFINITY, 10.], f32::NAN),
            (vec![10., 5.], f32::INFINITY),
            (vec![10., 5.], -1e30),
        ] {
            let p = dash(&l, &lengths, offset);
            assert!(
                p.points.iter().flatten().all(|v| v.is_finite()),
                "{lengths:?} {offset}"
            );
            assert!(subpaths(&p) <= MAX_DASHES);
        }
    }
}
