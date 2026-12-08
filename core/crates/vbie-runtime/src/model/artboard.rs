use vbie_format::p0::LoopMode;

use super::shape::ShapeDef;
use crate::animation::KeyedProperty;

pub(crate) struct AnimationDef {
    pub duration: f32,
    pub loop_mode: LoopMode,
    /// `object_index` is the shape index within the owning artboard.
    pub props: Vec<KeyedProperty>,
}

pub(crate) struct ArtboardDef {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub shapes: Vec<ShapeDef>,
    pub animations: Vec<AnimationDef>,
}
