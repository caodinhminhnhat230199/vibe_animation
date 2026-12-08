use vbie_schema::LoopMode;

use super::shape::ShapeDef;
use crate::animation::KeyedProperty;

pub(crate) struct AnimationDef {
    pub duration: f32,
    pub loop_mode: LoopMode,
    pub speed: f32,
    /// `Target::Float(shape_index * 5 + slot)` within the owning artboard.
    pub props: Vec<KeyedProperty>,
}

pub(crate) struct ArtboardDef {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub shapes: Vec<ShapeDef>,
    pub animations: Vec<AnimationDef>,
}
