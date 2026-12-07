//! Easing functions mapping normalized time to normalized progress.

/// Maps `t` in [0, 1] to progress (0 at start, 1 at end for most curves).
pub trait Interpolator {
    fn transform(&self, t: f32) -> f32;
}

#[derive(Debug, Clone, Copy)]
pub struct Linear;

impl Interpolator for Linear {
    fn transform(&self, t: f32) -> f32 {
        t
    }
}

/// Holds the starting value for the whole segment.
#[derive(Debug, Clone, Copy)]
pub struct Hold;

impl Interpolator for Hold {
    fn transform(&self, _t: f32) -> f32 {
        0.0
    }
}

/// CSS-style cubic bezier easing with endpoints (0,0) and (1,1).
#[derive(Debug, Clone, Copy)]
pub struct CubicBezier {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
}

fn bez(a: f32, b: f32, s: f32) -> f32 {
    let u = 1.0 - s;
    3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
}

fn bez_d(a: f32, b: f32, s: f32) -> f32 {
    let u = 1.0 - s;
    3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
}

impl CubicBezier {
    pub fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> CubicBezier {
        CubicBezier {
            x1: x1.clamp(0.0, 1.0),
            y1,
            x2: x2.clamp(0.0, 1.0),
            y2,
        }
    }

    /// Solves x(s) = t for s: Newton-Raphson, bisection fallback.
    fn solve(&self, t: f32) -> f32 {
        let mut s = t;
        for _ in 0..8 {
            let err = bez(self.x1, self.x2, s) - t;
            if err.abs() < 1e-6 {
                return s;
            }
            let d = bez_d(self.x1, self.x2, s);
            if d.abs() < 1e-6 {
                return self.bisect(t);
            }
            s -= err / d;
        }
        if (bez(self.x1, self.x2, s) - t).abs() < 1e-5 && (0.0..=1.0).contains(&s) {
            s
        } else {
            self.bisect(t)
        }
    }

    fn bisect(&self, t: f32) -> f32 {
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        let mut s = t;
        for _ in 0..20 {
            let x = bez(self.x1, self.x2, s);
            if (x - t).abs() < 1e-6 {
                break;
            }
            if x < t {
                lo = s;
            } else {
                hi = s;
            }
            s = (lo + hi) * 0.5;
        }
        s
    }
}

impl Interpolator for CubicBezier {
    fn transform(&self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        bez(self.y1, self.y2, self.solve(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_identity() {
        assert_eq!(Linear.transform(0.3), 0.3);
    }

    #[test]
    fn hold_is_zero() {
        assert_eq!(Hold.transform(0.9), 0.0);
    }

    #[test]
    fn cubic_linear_equivalent() {
        let c = CubicBezier::new(0., 0., 1., 1.);
        for t in [0.1, 0.5, 0.9] {
            assert!((c.transform(t) - t).abs() < 1e-4);
        }
    }

    #[test]
    fn cubic_ease_in_out_symmetric() {
        let c = CubicBezier::new(0.42, 0., 0.58, 1.);
        assert!((c.transform(0.5) - 0.5).abs() < 1e-4);
        assert!((c.transform(0.25) + c.transform(0.75) - 1.0).abs() < 1e-4);
        assert!(c.transform(0.25) < 0.25);
    }

    #[test]
    fn cubic_endpoints() {
        for p in [
            (0.42, 0., 0.58, 1.),
            (0., 0., 1., 1.),
            (1., 0., 0., 1.),
            (5., -2., -3., 4.),
        ] {
            let c = CubicBezier::new(p.0, p.1, p.2, p.3);
            assert_eq!(c.transform(0.0), 0.0);
            assert_eq!(c.transform(1.0), 1.0);
        }
    }

    #[test]
    fn cubic_extreme_params_finite() {
        // Flat-derivative regions force the bisection fallback.
        let c = CubicBezier::new(1., 0., 0., 1.);
        for i in 1..20 {
            let v = c.transform(i as f32 / 20.0);
            assert!(v.is_finite());
        }
        let c = CubicBezier::new(0., 0., 0., 1.);
        assert!(c.transform(0.001).is_finite());
        let c = CubicBezier::new(1., 0., 1., 1.);
        assert!(c.transform(0.999).is_finite());
    }
}
