use vbie_schema::LoopMode;

use super::path::PathDef;
use super::scene::NodeDef;
use crate::animation::KeyedProperty;
use crate::build::slots::Slots;

pub(crate) struct AnimationDef {
    pub duration: f32,
    pub loop_mode: LoopMode,
    pub speed: f32,
    /// Targets are slots of the owning artboard.
    pub props: Vec<KeyedProperty>,
}

pub(crate) struct ArtboardDef {
    pub name: String,
    pub width: f32,
    pub height: f32,
    /// Artboard children, file order.
    pub roots: Vec<usize>,
    pub nodes: Vec<NodeDef>,
    /// Index + 1 = path id (Call 8).
    pub paths: Vec<PathDef>,
    pub slots: Slots,
    pub animations: Vec<AnimationDef>,
}
