//! Keyframes and keyframe sampling.

use std::sync::Arc;

use super::{Interpolator, lerp_color};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyValue {
    Float(f32),
    Color(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Index into the flattened float values.
    Float(usize),
    /// Index into the color values.
    Color(usize),
}

impl Target {
    fn accepts(self, v: KeyValue) -> bool {
        matches!(
            (self, v),
            (Target::Float(_), KeyValue::Float(_)) | (Target::Color(_), KeyValue::Color(_))
        )
    }
}

pub struct Keyframe {
    pub time: f32,
    pub value: KeyValue,
    /// Applies to the segment starting at this keyframe; `None` means linear.
    pub interp: Option<Arc<dyn Interpolator + Send + Sync>>,
}

pub struct KeyedProperty {
    pub target: Target,
    pub keyframes: Vec<Keyframe>,
}

impl KeyedProperty {
    /// Builds a property; keyframes of the wrong kind are dropped, the rest
    /// are stably sorted by time.
    pub fn new(target: Target, mut keyframes: Vec<Keyframe>) -> Self {
        keyframes.retain(|k| target.accepts(k.value));
        keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        KeyedProperty { target, keyframes }
    }

    /// Value at `time`; holds the nearest keyframe outside the keyed range.
    /// Returns `None` when there are no keyframes.
    pub fn sample(&self, time: f32) -> Option<KeyValue> {
        let k = &self.keyframes;
        let idx = k.partition_point(|f| f.time <= time);
        let (Some(a), Some(b)) = (idx.checked_sub(1).and_then(|i| k.get(i)), k.get(idx)) else {
            return k.get(idx.wrapping_sub(1)).or(k.first()).map(|f| f.value);
        };
        // b.time > time >= a.time, so the span is strictly positive.
        let t = (time - a.time) / (b.time - a.time);
        let p = a.interp.as_ref().map_or(t, |i| i.transform(t));
        Some(match (a.value, b.value) {
            // f64 so a huge-but-finite span cannot overflow to inf (and inf * 0 = NaN).
            (KeyValue::Float(a), KeyValue::Float(b)) => {
                let (a, b) = (f64::from(a), f64::from(b));
                KeyValue::Float((a + (b - a) * f64::from(p)) as f32)
            }
            (KeyValue::Color(a), KeyValue::Color(b)) => KeyValue::Color(lerp_color(a, b, p)),
            (v, _) => v,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::{CubicBezier, Hold};

    fn kf(time: f32, value: f32) -> Keyframe {
        Keyframe {
            time,
            value: KeyValue::Float(value),
            interp: None,
        }
    }

    fn prop(k: Vec<Keyframe>) -> KeyedProperty {
        KeyedProperty::new(Target::Float(0), k)
    }

    fn f(p: &KeyedProperty, t: f32) -> f32 {
        match p.sample(t) {
            Some(KeyValue::Float(v)) => v,
            other => panic!("expected float, got {other:?}"),
        }
    }

    #[test]
    fn sample_between() {
        assert_eq!(f(&prop(vec![kf(0., 40.), kf(1., 160.)]), 0.5), 100.0);
    }

    #[test]
    fn sample_before_first_and_after_last() {
        let p = prop(vec![kf(1., 10.), kf(2., 20.)]);
        assert_eq!(f(&p, 0.0), 10.0);
        assert_eq!(f(&p, 9.0), 20.0);
    }

    #[test]
    fn sample_single_keyframe() {
        let p = prop(vec![kf(1., 7.)]);
        for t in [0., 1., 5.] {
            assert_eq!(f(&p, t), 7.0);
        }
    }

    #[test]
    fn sample_empty_is_zero() {
        assert_eq!(prop(vec![]).sample(1.0), None);
    }

    #[test]
    fn sample_unsorted_input() {
        let p = prop(vec![kf(1., 160.), kf(0., 40.)]);
        assert_eq!(f(&p, 0.5), 100.0);
    }

    #[test]
    fn sample_huge_span_stays_finite() {
        let p = prop(vec![kf(0., -3e38), kf(1., 3e38)]);
        assert!(f(&p, 0.5).is_finite());
        assert_eq!(f(&p, 0.5), 0.0);
    }

    #[test]
    fn sample_same_time() {
        let p = prop(vec![kf(0., 0.), kf(1., 10.), kf(1., 20.), kf(2., 30.)]);
        let v = f(&p, 1.0);
        assert!(!v.is_nan());
        assert_eq!(v, 20.0);
        let q = prop(vec![kf(1., 10.), kf(1., 20.)]);
        assert_eq!(f(&q, 1.0), 20.0);
    }

    #[test]
    fn hold_and_cubic_segments() {
        let mut a = kf(0., 0.);
        a.interp = Some(Arc::new(Hold));
        let p = prop(vec![a, kf(1., 10.)]);
        assert_eq!(f(&p, 0.5), 0.0);
        let mut a = kf(0., 0.);
        a.interp = Some(Arc::new(CubicBezier::new(0.42, 0., 0.58, 1.)));
        let p = prop(vec![a, kf(1., 10.)]);
        assert!((f(&p, 0.5) - 5.0).abs() < 1e-3);
    }

    #[test]
    fn sample_color() {
        let c = |time, v| Keyframe {
            time,
            value: KeyValue::Color(v),
            interp: None,
        };
        let p = KeyedProperty::new(
            Target::Color(0),
            vec![c(0., 0xff00_0000), c(1., 0xffff_ffff)],
        );
        assert_eq!(p.sample(0.5), Some(KeyValue::Color(0xff80_8080)));
    }

    #[test]
    fn mismatched_kinds_are_dropped() {
        let k = Keyframe {
            time: 0.,
            value: KeyValue::Color(1),
            interp: None,
        };
        let p = KeyedProperty::new(Target::Float(0), vec![k]);
        assert!(p.keyframes.is_empty());
        assert_eq!(p.sample(0.), None);
    }
}
