//! Keyframes and keyframe sampling.

use std::sync::Arc;

use super::Interpolator;

pub struct Keyframe {
    pub time: f32,
    pub value: f32,
    /// Applies to the segment starting at this keyframe; `None` means linear.
    pub interp: Option<Arc<dyn Interpolator + Send + Sync>>,
}

pub struct KeyedProperty {
    pub object_index: usize,
    /// Index into the shape's `[x, y, rotation, scale_x, scale_y]` values.
    pub slot: usize,
    pub keyframes: Vec<Keyframe>,
}

impl KeyedProperty {
    /// Builds a property; keyframes are stably sorted by time.
    pub fn new(object_index: usize, slot: usize, mut keyframes: Vec<Keyframe>) -> Self {
        keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        KeyedProperty {
            object_index,
            slot,
            keyframes,
        }
    }

    /// Value at `time`; holds the nearest keyframe outside the keyed range.
    /// Returns 0 when there are no keyframes.
    pub fn sample(&self, time: f32) -> f32 {
        let k = &self.keyframes;
        let idx = k.partition_point(|f| f.time <= time);
        let (Some(a), Some(b)) = (idx.checked_sub(1).and_then(|i| k.get(i)), k.get(idx)) else {
            return k
                .get(idx.wrapping_sub(1))
                .or(k.first())
                .map_or(0.0, |f| f.value);
        };
        // b.time > time >= a.time, so the span is strictly positive.
        let t = (time - a.time) / (b.time - a.time);
        let p = a.interp.as_ref().map_or(t, |i| i.transform(t));
        // f64 so a huge-but-finite span cannot overflow to inf (and inf * 0 = NaN).
        let (a, b) = (f64::from(a.value), f64::from(b.value));
        (a + (b - a) * f64::from(p)) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::{CubicBezier, Hold};

    fn kf(time: f32, value: f32) -> Keyframe {
        Keyframe {
            time,
            value,
            interp: None,
        }
    }

    fn prop(k: Vec<Keyframe>) -> KeyedProperty {
        KeyedProperty::new(0, 0, k)
    }

    #[test]
    fn sample_between() {
        assert_eq!(prop(vec![kf(0., 40.), kf(1., 160.)]).sample(0.5), 100.0);
    }

    #[test]
    fn sample_before_first_and_after_last() {
        let p = prop(vec![kf(1., 10.), kf(2., 20.)]);
        assert_eq!(p.sample(0.0), 10.0);
        assert_eq!(p.sample(9.0), 20.0);
    }

    #[test]
    fn sample_single_keyframe() {
        let p = prop(vec![kf(1., 7.)]);
        for t in [0., 1., 5.] {
            assert_eq!(p.sample(t), 7.0);
        }
    }

    #[test]
    fn sample_empty_is_zero() {
        assert_eq!(prop(vec![]).sample(1.0), 0.0);
    }

    #[test]
    fn sample_unsorted_input() {
        let p = prop(vec![kf(1., 160.), kf(0., 40.)]);
        assert_eq!(p.sample(0.5), 100.0);
    }

    #[test]
    fn sample_huge_span_stays_finite() {
        let p = prop(vec![kf(0., -3e38), kf(1., 3e38)]);
        assert!(p.sample(0.5).is_finite());
        assert_eq!(p.sample(0.5), 0.0);
    }

    #[test]
    fn sample_same_time() {
        let p = prop(vec![kf(0., 0.), kf(1., 10.), kf(1., 20.), kf(2., 30.)]);
        let v = p.sample(1.0);
        assert!(!v.is_nan());
        assert_eq!(v, 20.0);
        let q = prop(vec![kf(1., 10.), kf(1., 20.)]);
        assert_eq!(q.sample(1.0), 20.0);
    }

    #[test]
    fn hold_and_cubic_segments() {
        let mut a = kf(0., 0.);
        a.interp = Some(Arc::new(Hold));
        let p = prop(vec![a, kf(1., 10.)]);
        assert_eq!(p.sample(0.5), 0.0);
        let mut a = kf(0., 0.);
        a.interp = Some(Arc::new(CubicBezier::new(0.42, 0., 0.58, 1.)));
        let p = prop(vec![a, kf(1., 10.)]);
        assert!((p.sample(0.5) - 5.0).abs() < 1e-3);
    }
}
