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
