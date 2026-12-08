//! Damped spring easing from 0 to 1, starting at rest. All math in f64, cast once.

use super::Interpolator;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    mass: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    pub fn new(mass: f32, stiffness: f32, damping: f32) -> Spring {
        Spring {
            mass,
            stiffness,
            damping,
        }
    }
}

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
        let tau = f64::from(t);
        let w0 = (k / m).sqrt();
        let z = c / (2.0 * (k * m).sqrt());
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
