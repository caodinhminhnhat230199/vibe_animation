//! Keyframe interpolation, sampling and playback.

mod interpolator;
mod keyed;
mod player;

pub use interpolator::{CubicBezier, Hold, Interpolator, Linear};
pub use keyed::{KeyedProperty, Keyframe};
pub use player::AnimationPlayer;
