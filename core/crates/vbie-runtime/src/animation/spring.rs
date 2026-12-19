//! Damped spring easing from 0 to 1, starting at rest. All math in f64, cast once.

use super::Interpolator;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    mass: f32,
    stiffness: f32,
    damping: f32,
    /// Format 1.9 `settle`: time is stretched so the motion has died out (to 0.1%) at the end
    /// of the segment, instead of jumping to 1 there.
    settle: bool,
}

impl Spring {
    pub fn new(mass: f32, stiffness: f32, damping: f32) -> Spring {
        Spring {
            mass,
            stiffness,
            damping,
            settle: false,
        }
    }

    /// This spring with `settle` on.
    pub fn settling(self) -> Spring {
        Spring {
            settle: true,
            ..self
        }
    }
}

/// ln(1000): an underdamped envelope falls to 0.1% over this many decay time constants.
const SETTLE_DECAYS: f64 = 6.907_755_278_982_137;
/// Near and past critical damping the (1 + w·t) factor slows the tail: 9.7 constants bring it under 0.1%.
const SETTLE_DECAYS_DAMPED: f64 = 9.7;

impl Interpolator for Spring {
    fn transform(&self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let (m, k) = (f64::from(self.mass), f64::from(self.stiffness));
        if !(m > 0.0 && k > 0.0 && m.is_finite() && k.is_finite()) {
            return t;
        }
        let c = f64::from(self.damping).max(0.0);
        let c = if c.is_finite() { c } else { 0.0 };
        let w0 = (k / m).sqrt();
        let z = c / (2.0 * (k * m).sqrt());
        // The slowest decay rate: z·w0 when (critically) underdamped, the slow root when overdamped.
        let decay = if z <= 1.0 {
            z * w0
        } else {
            w0 * (z - (z * z - 1.0).sqrt())
        };
        let tau = if self.settle && decay > 0.0 {
            let decays = if z < 0.9 {
                SETTLE_DECAYS
            } else {
                SETTLE_DECAYS_DAMPED
            };
            f64::from(t) * decays / decay
        } else {
            f64::from(t)
        };
        let x = if (z - 1.0).abs() < 1e-6 {
            1.0 - (-w0 * tau).exp() * (1.0 + w0 * tau)
        } else if z < 1.0 {
            let wd = w0 * (1.0 - z * z).sqrt();
            1.0 - (-z * w0 * tau).exp() * ((wd * tau).cos() + z * w0 / wd * (wd * tau).sin())
        } else {
            let r = w0 * (z * z - 1.0).sqrt();
            let (r1, r2) = (-w0 * z + r, -w0 * z - r);
            1.0 - (r2 * (r1 * tau).exp() - r1 * (r2 * tau).exp()) / (r2 - r1)
        };
        x as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} vs {b}");
    }

    #[test]
    fn spring_values() {
        let s = Spring::new(1., 100., 10.);
        near(s.transform(0.1), 0.3403);
        near(s.transform(0.25), 1.02336);
        near(s.transform(0.5), 1.074591);
        let s = Spring::new(1., 100., 20.);
        near(s.transform(0.25), 0.712703);
        near(s.transform(0.5), 0.959572);
        near(Spring::new(1., 100., 40.).transform(0.5), 0.717829);
    }

    #[test]
    fn a_settling_spring_ends_at_rest_without_a_jump() {
        // Soft and bouncy: unsettled at t=1 it would jump by about 2.5%.
        let free = Spring::new(1., 40., 2.);
        assert!((free.transform(0.999) - 1.0).abs() > 0.02);
        let settle = Spring::new(1., 40., 2.).settling();
        assert!((settle.transform(0.999) - 1.0).abs() < 2e-3);
        let peak = (1..100)
            .map(|i| settle.transform(i as f32 / 100.0))
            .fold(0.0, f32::max);
        assert!(peak > 1.2, "it still overshoots: {peak}");
        let stiff = Spring::new(1., 260., 18.).settling();
        assert!((stiff.transform(0.999) - 1.0).abs() < 2e-3);
        for (m, k, c) in [(1., 100., 40.), (1., 100., 20.)] {
            let s = Spring::new(m, k, c).settling();
            assert!((s.transform(0.999) - 1.0).abs() < 2e-3, "{m} {k} {c}");
        }
    }

    #[test]
    fn spring_degenerate() {
        assert_eq!(Spring::new(0., 100., 10.).transform(0.3), 0.3);
        assert_eq!(Spring::new(1., -1., 10.).transform(0.3), 0.3);
        let neg = Spring::new(1., 100., -5.).transform(0.3);
        assert!(neg.is_finite());
        assert_eq!(neg, Spring::new(1., 100., 0.).transform(0.3));
        let s = Spring::new(1., 100., 10.);
        assert_eq!((s.transform(0.0), s.transform(1.0)), (0.0, 1.0));
    }
}
