//! Keyframe interpolation, sampling and playback.

mod color;
mod elastic;
mod interpolator;
mod keyed;
mod player;
mod spring;

pub use color::lerp_color;
pub use elastic::Elastic;
pub use interpolator::{CubicBezier, Hold, Interpolator, Linear};
pub use keyed::{KeyValue, KeyedProperty, Keyframe, Target};
pub use player::AnimationPlayer;
pub use spring::Spring;

/// Writes each property's sample at `time` to its slot. A float sample
/// outside f32 range (extreme overshoot) keeps the last finite value.
pub(crate) fn apply(props: &[KeyedProperty], time: f32, floats: &mut [f32], colors: &mut [u32]) {
    for prop in props {
        match (prop.target, prop.sample(time)) {
            (Target::Float(i), Some(KeyValue::Float(v))) if v.is_finite() => floats[i] = v,
            (Target::Color(i), Some(KeyValue::Color(v))) => colors[i] = v,
            _ => {}
        }
    }
}
