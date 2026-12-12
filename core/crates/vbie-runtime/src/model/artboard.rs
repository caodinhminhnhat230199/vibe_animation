use vbie_schema::LoopMode;

use super::path::PathDef;
use super::scene::{ClipDef, NodeDef};
use super::state_machine::StateMachineDef;
use crate::animation::KeyedProperty;
use crate::build::slots::Slots;

pub(crate) struct AnimationDef {
    /// The Animation object id.
    pub id: u32,
    pub duration: f32,
    pub loop_mode: LoopMode,
    pub speed: f32,
    /// Targets are slots of the owning artboard.
    pub props: Vec<KeyedProperty>,
    /// EventKeys: `(time, index in File::events)`, sorted by time, ties in file order.
    pub events: Vec<(f32, usize)>,
}

pub(crate) struct ArtboardDef {
    pub name: String,
    pub width: f32,
    pub height: f32,
    /// Artboard children, file order.
    pub roots: Vec<usize>,
    /// ClipPath children of the artboard, file order.
    pub clips: Vec<ClipDef>,
    /// Image ids drawn here, ascending.
    pub images: Vec<u32>,
    pub nodes: Vec<NodeDef>,
    /// Index + 1 = path id (Call 8).
    pub paths: Vec<PathDef>,
    pub slots: Slots,
    pub animations: Vec<AnimationDef>,
    pub state_machines: Vec<StateMachineDef>,
}
