use vbie_schema::LoopMode;

use super::constraints::ConstraintDef;
use super::layout::LayoutContainerDef;
use super::path::PathDef;
use super::scene::{ClipDef, NodeDef};
use super::state_machine::StateMachineDef;
use super::viewmodel::BindingDef;
use crate::animation::{AnimationPlayer, KeyedProperty};
use crate::build::slots::Slots;
use crate::state_machine::Fired;

pub(crate) struct AnimationDef {
    /// The Animation object id.
    pub id: u32,
    pub duration: f32,
    pub loop_mode: LoopMode,
    pub speed: f32,
    /// Targets are slots of the owning artboard.
    pub props: Vec<KeyedProperty>,
    /// EventKey times, sorted, ties in file order.
    pub event_times: Vec<f32>,
    /// The `File::events` index of each of `event_times`.
    pub events: Vec<usize>,
}

impl AnimationDef {
    /// Advances `player` by `dt` and adds to `fired` the `File::events` index
    /// of every EventKey it passes, while there is room
    /// (`AnimationPlayer::advance_crossing`). Returns true if the time changed.
    pub fn advance(
        &self,
        player: &mut AnimationPlayer,
        dt: f32,
        fresh: bool,
        fired: &mut Fired,
    ) -> bool {
        let (from, cap) = (fired.list.len(), fired.left());
        let moved = player.advance_capped(dt, fresh, &self.event_times, &mut fired.list, cap);
        for e in &mut fired.list[from..] {
            *e = self.events[*e];
        }
        moved
    }
}

pub(crate) struct ArtboardDef {
    pub id: u32,
    pub name: String,
    pub width: f32,
    pub height: f32,
    /// Optional default ViewModel referenced by this artboard (format 1.8).
    pub view_model_id: Option<u32>,
    /// PropertyBindings resolved within this artboard.
    pub bindings: Vec<BindingDef>,
    /// Number of child ComponentInstance nodes directly in this artboard.
    pub component_count: usize,
    /// Artboard children, file order.
    pub roots: Vec<usize>,
    /// ClipPath children of the artboard, file order.
    pub clips: Vec<ClipDef>,
    /// Image ids drawn here, ascending.
    pub images: Vec<u32>,
    pub nodes: Vec<NodeDef>,
    /// Index + 1 = path id (Call 8).
    pub paths: Vec<PathDef>,
    /// True when at least one `PointsPath` in this artboard binds a `Skin`.
    pub has_skins: bool,
    /// Some `Text` follows a shape's path.
    pub has_text_guides: bool,
    /// Constraints in deterministic evaluation order.
    pub constraints: Vec<ConstraintDef>,
    /// True when at least one valid constraint exists in this artboard.
    pub has_constraints: bool,
    /// Optional Auto Layout container on the root artboard itself (format 1.8).
    pub layout_container: Option<LayoutContainerDef>,
    /// True when the artboard or any node inside it has `LayoutContainer` or `LayoutSizing`.
    pub has_layout: bool,
    /// Count of `Text` nodes, `TextRun` entries, and text-owned path slots.
    pub text_nodes: usize,
    pub text_runs: usize,
    pub text_paths: usize,
    pub slots: Slots,
    pub animations: Vec<AnimationDef>,
    pub state_machines: Vec<StateMachineDef>,
}
