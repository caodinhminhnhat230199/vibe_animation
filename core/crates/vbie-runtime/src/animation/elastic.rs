//! Elastic easing (damped sine overshoot). All math in f64, cast once.

use std::f64::consts::TAU;

use vbie_schema::Easing;

use super::Interpolator;

#[derive(Debug, Clone, Copy)]
pub struct Elastic {
    a: f64,
    p: f64,
    s: f64,
    easing: Easing,
}

impl Elastic {
    pub fn new(amplitude: f32, period: f32, easing: Easing) -> Elastic {
        let a = f64::from(amplitude).max(1.0);
        let a = if a.is_finite() { a } else { 1.0 };
        let p = if period.is_finite() && period > 0.0 {
            f64::from(period)
        } else {
            f64::from(0.3_f32) // the registry default, so period 0 equals an explicit 0.3
        };
        Elastic {
            a,
            p,
            s: p / TAU * (1.0 / a).asin(),
            easing,
        }
    }

    fn out(&self, t: f64) -> f64 {
        self.a * (-10.0 * t).exp2() * ((t - self.s) * TAU / self.p).sin() + 1.0
    }

    fn ease_in(&self, t: f64) -> f64 {
        1.0 - self.out(1.0 - t)
    }
}

impl Interpolator for Elastic {
    fn transform(&self, t: f32) -> f32 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let t = f64::from(t);
        let v = match self.easing {
            Easing::EaseOut => self.out(t),
            Easing::EaseIn => self.ease_in(t),
            Easing::EaseInOut if t < 0.5 => 0.5 * self.ease_in(2.0 * t),
            Easing::EaseInOut => 0.5 + 0.5 * self.out(2.0 * t - 1.0),
        };
        v as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} vs {b}");
    }

    #[test]
    fn elastic_values() {
        let e = |a, p, k| Elastic::new(a, p, k);
        let out = e(1., 0.3, Easing::EaseOut);
        near(out.transform(0.25), 0.911612);
        near(out.transform(0.5), 1.015625);
        near(out.transform(0.75), 1.005524);
        let i = e(1., 0.3, Easing::EaseIn);
        near(i.transform(0.5), -0.015625);
        near(i.transform(0.75), 0.088388);
        let io = e(1., 0.3, Easing::EaseInOut);
        near(io.transform(0.25), -0.0078125);
        near(io.transform(0.5), 0.5);
        near(io.transform(0.75), 1.0078125);
        let o2 = e(2., 0.4, Easing::EaseOut);
        near(o2.transform(0.1), 1.866025);
        near(o2.transform(0.5), 1.054127);
    }

    #[test]
    fn elastic_endpoints_and_degenerate() {
        for k in [Easing::EaseIn, Easing::EaseOut, Easing::EaseInOut] {
            let e = Elastic::new(1., 0.3, k);
            assert_eq!(e.transform(0.0), 0.0);
            assert_eq!(e.transform(1.0), 1.0);
            assert_eq!(
                Elastic::new(0.5, 0.3, k).transform(0.4),
                Elastic::new(1., 0.3, k).transform(0.4)
            );
            assert_eq!(
                Elastic::new(1., 0., k).transform(0.4),
                Elastic::new(1., 0.3, k).transform(0.4)
            );
        }
    }
}
