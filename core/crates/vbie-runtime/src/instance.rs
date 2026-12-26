//! A playable copy of one artboard: animated values plus draw-list emission.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use vbie_draw::{Encoder, FillRule, Mat2D, Path, Verb};

use crate::animation::{AnimationPlayer, KeyValue, Target, apply};
use crate::component::{ChildComponent, init_vm_store};
use crate::emit::{TextCache, draw_scene};
use crate::fit::{Fit, Viewport, fit_matrix};
use crate::model::artboard::ArtboardDef;
use crate::model::paint::PaintKind;
use crate::model::scene::{NodeKind, world_transforms};
use crate::model::viewmodel::OverrideDef;
use crate::path_cache::PathCache;
use crate::state_machine::{
    Event, Fired, InputInfo, InputValue, LayerDebugState, PointerKind, StateMachineRun,
    check_budgets,
};
use crate::viewmodel::ViewModelStore;
use crate::{File, RuntimeError};

/// One Group, Bone, Shape, Image or Text node of the artboard, as the editor sees it.
pub struct NodeView<'a> {
    pub id: u32,
    /// Artboard space, fit excluded; always finite.
    pub world: Mat2D,
    /// Shape: base path (`None` when empty); Image or Text: centered bounds rect; Group or Bone: `None`.
    pub geometry: Option<Cow<'a, Path>>,
    /// Rule of the Shape's first Fill; `NonZero` for Image and Text (filled rect).
    pub fill: Option<FillRule>,
    /// Largest positive finite Stroke thickness, else 0.
    pub stroke: f32,
}

pub struct Instance {
    pub(crate) file: Arc<File>,
    pub(crate) artboard: usize,
    animation: Option<usize>,
    player: Option<AnimationPlayer>,
    /// Animated copies of the artboard's float and color slots.
    pub(crate) floats: Vec<f32>,
    pub(crate) colors: Vec<u32>,
    pub(crate) paths: PathCache,
    pub(crate) text_state: TextCache,
    pub(crate) path_id_offset: u32,
    pub(crate) vm: ViewModelStore,
    overrides: Vec<OverrideDef>,
    pub(crate) children: Vec<ChildComponent>,
    /// Solved node locals and worlds when `board.has_constraints` is true.
    pub(crate) locals: Vec<Mat2D>,
    pub(crate) worlds: Vec<Mat2D>,
    pub(crate) images_sent: bool,
    pub(crate) sm: Option<StateMachineRun>,
    /// Waiting for `drain_events`, at most `MAX_EVENTS`.
    pub(crate) events: Vec<Event>,
    /// Without a state machine: no step taken since `new` or a `seek` (to
    /// any time), so the next step also passes its start (Call 7).
    fresh: bool,
    /// Without a state machine: the EventKeys of one advance, reused.
    fired: Fired,
    /// View-to-artboard matrix of the last successful `draw` (Call 9).
    view_inv: Option<Mat2D>,
    layout_size: Option<[f32; 2]>,
}

impl Instance {
    /// `artboard` of `None` picks the first artboard. `state_machine` of
    /// `None` plays the artboard's first animation; a name picks a state
    /// machine of that artboard (within budget), which plays instead.
    pub fn new(
        file: Arc<File>,
        artboard: Option<&str>,
        state_machine: Option<&str>,
    ) -> Result<Instance, RuntimeError> {
        let boards = &file.artboards;
        let idx = match artboard {
            None if boards.is_empty() => return Err(RuntimeError::NoArtboard),
            None => 0,
            Some(n) => boards
                .iter()
                .position(|a| a.name == n)
                .ok_or_else(|| RuntimeError::ArtboardNotFound(n.to_owned()))?,
        };
        Self::new_on_artboard(file, idx, state_machine)
    }

    /// Select an artboard by file order, including unnamed or duplicate-named boards.
    pub fn new_on_artboard(
        file: Arc<File>,
        idx: usize,
        state_machine: Option<&str>,
    ) -> Result<Instance, RuntimeError> {
        if idx >= file.artboards.len() {
            return Err(RuntimeError::NoArtboard);
        }
        let mut next_path_offset = 0_u32;
        let mut count_budget = 0_usize;
        let mut stack = Vec::new();
        Self::new_component(
            file,
            idx,
            state_machine,
            None,
            Vec::new(),
            0,
            0,
            &mut next_path_offset,
            &mut count_budget,
            &mut stack,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_component(
        file: Arc<File>,
        idx: usize,
        state_machine: Option<&str>,
        vm_override_id: Option<u32>,
        overrides: Vec<OverrideDef>,
        path_id_offset: u32,
        depth: usize,
        next_path_offset: &mut u32,
        count_budget: &mut usize,
        stack: &mut Vec<usize>,
    ) -> Result<Instance, RuntimeError> {
        let board = &file.artboards[idx];
        let sm = match state_machine {
            None => None,
            Some(n) => {
                let (i, def) = (board.state_machines.iter().enumerate())
                    .find(|(_, s)| s.name == n)
                    .ok_or_else(|| RuntimeError::StateMachineNotFound(n.to_owned()))?;
                check_budgets(def)?;
                Some(StateMachineRun::new(i, def, board))
            }
        };
        let animation = (sm.is_none() && !board.animations.is_empty()).then_some(0);
        let player = animation
            .and_then(|i| board.animations.get(i))
            .map(|a| AnimationPlayer::new(a.duration, a.loop_mode));
        let floats = board.slots.floats.clone();
        // A state machine may pose any animation of the artboard (Call 6).
        let posed = match sm {
            Some(_) => &board.animations[..],
            None => &board.animations[animation.map_or(0..0, |a| a..a + 1)],
        };
        let initial_worlds =
            (!board.has_constraints && board.has_skins).then(|| world_transforms(board, &floats));
        let paths = PathCache::new(
            &board.paths,
            &floats,
            initial_worlds.as_deref(),
            board.has_constraints,
            &board.bindings,
            posed.iter().flat_map(|a| &a.props),
        );
        let text_state = TextCache::new(
            board,
            &file.fonts,
            &floats,
            posed.iter().flat_map(|a| &a.props),
        );
        let vm = init_vm_store(&file, board, vm_override_id, &overrides);
        let local_paths = (board.paths.len() + board.text_paths) as u32;
        *next_path_offset = path_id_offset.saturating_add(local_paths);
        let mut inst = Instance {
            file: file.clone(),
            artboard: idx,
            animation,
            player,
            colors: board.slots.colors.clone(),
            floats,
            paths,
            text_state,
            path_id_offset,
            vm,
            overrides,
            children: Vec::new(),
            locals: Vec::new(),
            worlds: Vec::new(),
            images_sent: false,
            sm,
            events: Vec::new(),
            fresh: true,
            fired: Fired::default(),
            view_inv: None,
            layout_size: None,
        };
        stack.push(idx);
        let child_res = inst.init_children(depth, next_path_offset, count_budget, stack);
        stack.pop();
        child_res?;
        inst.sync_vm_to_targets(false);
        if inst.animation.is_some() {
            inst.apply_animation();
        } else if board.has_constraints || board.has_layout || board.has_text_guides {
            inst.sync_dynamic(false);
        }
        if inst.sm.is_some() {
            // The first draw shows the initial state (Call 3).
            inst.advance(0.0);
        }
        Ok(inst)
    }

    /// Advances the animation clock, or steps the state machine; returns true
    /// if the pose changed. A non-positive speed means no playback.
    pub fn advance(&mut self, dt: f32) -> bool {
        let vm_changed = self.sync_vm_to_targets(true);
        let file = &self.file;
        let own_changed = if let Some(sm) = &mut self.sm {
            let board = &file.artboards[self.artboard];
            let changed = {
                let scene = sm.has_pointers().then(|| {
                    crate::hit::HitScene::build(
                        board,
                        self.layout_size.unwrap_or([board.width, board.height]),
                        &self.floats,
                        &self.colors,
                        self.paths.paths(),
                        &self.text_state,
                        board.has_constraints.then_some(&self.worlds[..]),
                    )
                });
                sm.advance(
                    board,
                    dt,
                    &mut self.floats,
                    &mut self.colors,
                    &mut self.events,
                    &file.events,
                    scene.as_ref(),
                )
            };
            if changed {
                self.sync_dynamic(false);
            }
            changed
        } else {
            // The first animation fires its EventKeys too (Call 7).
            let anim =
                (self.animation).and_then(|a| file.artboards[self.artboard].animations.get(a));
            let dt = dt * anim.map_or(1.0, |a| a.speed);
            self.fired.start(self.events.len());
            let changed = match (self.player.as_mut(), anim) {
                // A player exists iff an animation does.
                (Some(p), Some(a)) => a.advance(p, dt, self.fresh, &mut self.fired),
                _ => false,
            };
            self.fired.queue(&mut self.events, &file.events);
            // A step the player takes ends `fresh`, even one landing on the start.
            if dt.is_finite() && dt > 0.0 && self.player.is_some() {
                self.fresh = false;
            }
            if changed {
                self.apply_animation();
            }
            changed
        };
        // A value read back last time reached another target now, with no pose change to show it.
        if vm_changed && !own_changed {
            self.sync_dynamic(false);
        }
        if own_changed || self.sm.is_some() {
            self.pull_vm_from_targets();
        }
        let children_changed = self.advance_children(dt);
        vm_changed || own_changed || children_changed
    }

    /// Returns and clears the queued events, oldest first (Call 7).
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Replaces the contents of `out` with this frame's draw list. A view or
    /// artboard that cannot be fitted yields an empty list and leaves the path
    /// and image state as it was.
    pub fn draw(&mut self, view: Viewport, out: &mut Encoder) {
        out.clear();
        let board = &self.file.artboards[self.artboard];
        let Some(mut fit) = fit_matrix(board.width, board.height, view) else {
            return;
        };
        let layout_size = if view.fit == Fit::Layout && board.layout_container.is_some() {
            let width =
                (f64::from(board.height) * f64::from(view.width) / f64::from(view.height)) as f32;
            let Some(layout_fit) = fit_matrix(width, board.height, view) else {
                return;
            };
            fit = layout_fit;
            // Use the same authored coordinates at the original aspect ratio.
            (width != board.width).then_some([width, board.height])
        } else {
            None
        };
        if self.layout_size != layout_size {
            self.layout_size = layout_size;
            self.sync_dynamic(false);
        }
        self.view_inv = fit.invert().or(self.view_inv);
        let mut sent_images = HashSet::new();
        self.emit_resources(out, &mut sent_images);
        let board = &self.file.artboards[self.artboard];
        let input = self.scene_input();
        draw_scene(board, fit, input, out);
    }

    /// Forces the next `draw` to resend every `DEFINE_PATH` (current geometry)
    /// and `DEFINE_IMAGE`.
    pub fn invalidate_paths(&mut self) {
        self.paths.invalidate();
        self.text_state.invalidate();
        self.images_sent = false;
        self.invalidate_children();
    }

    /// Whether this instance has already emitted `DEFINE_IMAGE` for its artboard assets.
    pub fn images_sent(&self) -> bool {
        self.images_sent
    }

    /// Marks image definitions as already sent (used by editor incremental rebuilds when assets did not change).
    pub fn set_images_sent(&mut self, sent: bool) {
        self.images_sent = sent;
    }

    /// Global image asset ids referenced by the active artboard, sorted & deduplicated.
    pub fn artboard_images(&self) -> &[u32] {
        &self.file.artboards[self.artboard].images
    }

    /// Copy the sent flag only when every image ID still has the same wire bytes.
    pub fn reuse_sent_images_from(&mut self, previous: &Self) {
        if !previous.images_sent || self.artboard_images() != previous.artboard_images() {
            return;
        }
        self.images_sent = Arc::ptr_eq(&self.file.assets, &previous.file.assets)
            || self.artboard_images().iter().all(|&id| {
                let index = id as usize - 1;
                self.file.assets.get(index) == previous.file.assets.get(index)
            });
    }

    /// Total path IDs allocated on the active artboard (`paths + text_paths`).
    pub fn total_path_count(&self) -> usize {
        let b = &self.file.artboards[self.artboard];
        b.paths.len() + b.text_paths
    }

    /// Whether the active artboard uses constraints or skins.
    pub fn has_constraints_or_skins(&self) -> bool {
        let b = &self.file.artboards[self.artboard];
        b.has_constraints || b.has_skins
    }

    /// Whether some text of the active artboard follows a shape's path.
    pub fn has_text_guides(&self) -> bool {
        self.file.artboards[self.artboard].has_text_guides
    }

    /// Whether the active artboard uses auto layout.
    pub fn has_layout(&self) -> bool {
        self.file.artboards[self.artboard].has_layout
    }

    /// Updates a live float slot (`Target::Float`) in place when present; returns `false`
    /// if the object/property is not bound to a runtime float slot.
    pub fn patch_float_slot(&mut self, id: u32, key: u16, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        let slots = &self.file.artboards[self.artboard].slots;
        let Some(Target::Float(i)) = slots.target(id, u32::from(key)) else {
            return false;
        };
        if let Some(slot) = self.floats.get_mut(i) {
            *slot = value;
            return true;
        }
        false
    }

    /// Updates a live color slot (`Target::Color`) in place when present.
    pub fn patch_color_slot(&mut self, id: u32, key: u16, value: u32) -> bool {
        let slots = &self.file.artboards[self.artboard].slots;
        let Some(Target::Color(i)) = slots.target(id, u32::from(key)) else {
            return false;
        };
        if let Some(slot) = self.colors.get_mut(i) {
            *slot = value;
            return true;
        }
        false
    }

    /// Poses the artboard at `time` (clamped to the animation, NaN = 0) of
    /// `animation`, or at the base values for `None`. `false`, with nothing
    /// changed, when the index is out of range or on a state-machine instance
    /// (use `reset`). Within the current animation
    /// the next `draw` sends only the paths that changed (`UPDATE_PATH`);
    /// another animation rebuilds the path cache, so it resends every
    /// `DEFINE_PATH`. Images are never resent. The next step also passes the
    /// time sought, whatever it is (start inclusive, Call 7).
    pub fn seek(&mut self, animation: Option<usize>, time: f32) -> bool {
        let board = &self.file.artboards[self.artboard];
        if self.sm.is_some() || animation.is_some_and(|a| a >= board.animations.len()) {
            return false;
        }
        self.floats.clone_from(&board.slots.floats);
        self.colors.clone_from(&board.slots.colors);
        // The base values just replaced what the ViewModel had written.
        self.sync_vm_to_targets(true);
        let board = &self.file.artboards[self.artboard];
        self.fresh = true;
        self.player = animation.map(|a| {
            let d = &board.animations[a];
            let mut p = AnimationPlayer::new(d.duration, d.loop_mode);
            p.seek(time);
            p
        });
        if animation != self.animation {
            let props = animation.map_or(&[][..], |a| &board.animations[a].props);
            let worlds = (!board.has_constraints && board.has_skins)
                .then(|| world_transforms(board, &self.floats));
            self.paths = PathCache::new(
                &board.paths,
                &self.floats,
                worlds.as_deref(),
                board.has_constraints,
                &board.bindings,
                props,
            );
            self.text_state
                .update_dynamic(board, self.floats.len(), props);
            self.animation = animation;
        }
        self.apply_animation();
        if self.animation.is_none() {
            let board = &self.file.artboards[self.artboard];
            if board.has_constraints
                || board.has_skins
                || board.has_layout
                || board.has_text_guides
                || !board.bindings.is_empty()
            {
                self.sync_dynamic(true);
            } else {
                self.text_state
                    .sync(board, &self.file.fonts, &self.floats, true);
            }
        }
        true
    }

    /// The posed value of property `key` of object `id`, when the model reads
    /// it (a float or color slot); `None` otherwise.
    pub fn value(&self, id: u32, key: u16) -> Option<KeyValue> {
        let slots = &self.file.artboards[self.artboard].slots;
        Some(match slots.target(id, u32::from(key))? {
            Target::Float(i) => KeyValue::Float(self.floats[i]),
            Target::Color(i) => KeyValue::Color(self.colors[i]),
        })
    }

    /// Group, Bone, Shape, Image and Text nodes in draw order (depth-first, file order).
    /// Nodes with a non-finite world matrix are skipped.
    pub fn nodes(&self) -> Vec<NodeView<'_>> {
        let board = &self.file.artboards[self.artboard];
        Instance::nodes_of(
            board,
            &self.floats,
            &self.paths,
            &self.text_state,
            board.has_constraints.then_some(&self.worlds[..]),
        )
    }

    /// [`Instance::nodes`] over borrowed parts, so a state machine can
    /// hit-test while it is borrowed mutably.
    fn nodes_of<'a>(
        board: &ArtboardDef,
        floats: &[f32],
        paths: &'a PathCache,
        text_state: &'a TextCache,
        solved_worlds: Option<&[Mat2D]>,
    ) -> Vec<NodeView<'a>> {
        let owned_worlds;
        let worlds = match solved_worlds {
            Some(w) if w.len() == board.nodes.len() => w,
            _ => {
                owned_worlds = world_transforms(board, floats);
                &owned_worlds
            }
        };
        let mut out = Vec::new();
        let mut stack: Vec<usize> = board.roots.iter().rev().copied().collect();
        while let Some(i) = stack.pop() {
            let n = &board.nodes[i];
            stack.extend(n.children.iter().rev());
            let world = worlds[i];
            if !world.0.iter().all(|v| v.is_finite()) {
                continue;
            }
            let (mut geometry, mut fill, mut stroke) = (None, None, 0.0_f32);
            match &n.kind {
                NodeKind::Group | NodeKind::Bone { .. } => {}
                NodeKind::Shape(s) => {
                    let p = &paths.paths()[s.path];
                    geometry = (!p.verbs.is_empty()).then_some(Cow::Borrowed(p));
                    for paint in &s.paints {
                        match paint.kind {
                            PaintKind::Fill(rule) => {
                                fill = fill.or(Some(rule));
                            }
                            PaintKind::Stroke { thickness, .. } => {
                                let t = floats[thickness];
                                if t.is_finite() && t > stroke {
                                    stroke = t;
                                }
                            }
                        }
                    }
                }
                NodeKind::Image { width, height, .. } => {
                    let (w, h) = (floats[*width], floats[*height]);
                    if w.is_finite() && h.is_finite() {
                        geometry = Some(Cow::Owned(Path::rect(w, h)));
                    }
                    fill = Some(FillRule::NonZero);
                }
                NodeKind::Text(t) => {
                    let area = text_state.area(t.text_idx);
                    if !area.verbs.is_empty() {
                        geometry = Some(Cow::Borrowed(area));
                        fill = Some(FillRule::NonZero);
                    }
                }
                NodeKind::Component(c) => {
                    if let Some([w, h]) = c.target_size
                        && w.is_finite()
                        && h.is_finite()
                        && w > 0.0
                        && h > 0.0
                    {
                        geometry = Some(Cow::Owned(Path {
                            verbs: vec![
                                Verb::Move,
                                Verb::Line,
                                Verb::Line,
                                Verb::Line,
                                Verb::Close,
                            ],
                            points: vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]],
                        }));
                        fill = Some(FillRule::NonZero);
                    }
                }
            }
            out.push(NodeView {
                id: n.id,
                world,
                geometry,
                fill,
                stroke,
            });
        }
        out
    }

    /// Queues a pointer event at view point `(x, y)` of the last successful
    /// `draw` for the next advance (Call 9). `false`, dropped, before any
    /// draw, without a state machine, for a non-finite point or a full queue.
    pub fn pointer(&mut self, kind: PointerKind, x: f32, y: f32) -> bool {
        let Some(inv) = self.view_inv else {
            return false;
        };
        if self.sm.is_none() && self.children.is_empty() {
            return false;
        }
        let p = crate::hit::map(inv, [x, y]);
        if !p.iter().all(|v| v.is_finite()) {
            return false;
        }
        self.pointer_artboard(kind, p)
    }

    /// Back to the state after `new` (Call 9): with a state machine, base
    /// slots, default inputs, layers at Entry, no hover and empty queues,
    /// then `advance(0.0)`. Without one, `seek` to the first animation's start.
    /// The view of the last draw is kept.
    pub fn reset(&mut self) {
        self.events.clear();
        self.vm.reset(&self.file.view_models, &self.overrides);
        let has_anim = {
            let board = &self.file.artboards[self.artboard];
            self.text_state.reset(board);
            !board.animations.is_empty()
        };
        if self.sm.is_none() {
            self.seek(has_anim.then_some(0), 0.0);
            self.sync_vm_to_targets(false);
            self.reset_children();
            return;
        }
        let board = &self.file.artboards[self.artboard];
        if let Some(run) = &mut self.sm {
            *run = StateMachineRun::new(run.def, &board.state_machines[run.def], board);
        }
        self.floats.clone_from(&board.slots.floats);
        self.colors.clone_from(&board.slots.colors);
        self.sync_vm_to_targets(false);
        self.sync_dynamic(true);
        self.reset_children();
        self.advance(0.0);
    }

    /// Updates every `TextRun` named `run_name` and regenerates text geometry;
    /// `false` if `run_name` is empty or no matching run exists.
    pub fn set_text(&mut self, run_name: &str, value: &str) -> bool {
        if !self.text_state.set_text(run_name, value) {
            return false;
        }
        let board = &self.file.artboards[self.artboard];
        if board.has_layout || board.has_text_guides {
            self.sync_dynamic(false);
        } else {
            self.text_state
                .sync(board, &self.file.fonts, &self.floats, false);
        }
        true
    }

    /// Returns the current text string of the first `TextRun` named `run_name`.
    pub fn get_text(&self, run_name: &str) -> Option<&str> {
        self.text_state.get_text(run_name)
    }

    /// Named `TextRun` `(name, current_text)` pairs of the active artboard, in file order.
    pub fn text_runs(&self) -> Vec<(&str, &str)> {
        self.text_state.text_runs()
    }

    /// Sets bool input `name` (Call 4). `false`, with nothing changed, for an
    /// unknown name, another kind of input, or no state machine.
    pub fn set_bool(&mut self, name: &str, value: bool) -> bool {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_mut()).is_some_and(|r| r.set_bool(&defs[r.def], name, value))
    }

    /// Sets number input `name`; also `false` for a non-finite `value`.
    pub fn set_number(&mut self, name: &str, value: f32) -> bool {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_mut()).is_some_and(|r| r.set_number(&defs[r.def], name, value))
    }

    /// Fires trigger input `name` for the next advance.
    pub fn fire_trigger(&mut self, name: &str) -> bool {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_mut()).is_some_and(|r| r.fire_trigger(&defs[r.def], name))
    }

    /// Delivers a keyboard event (`key_code`, `down`) to active `KeyboardListener`s.
    pub fn key(&mut self, key_code: &str, down: bool) -> bool {
        let own = {
            let board = &self.file.artboards[self.artboard];
            if let Some(run) = &mut self.sm {
                let def = &board.state_machines[run.def];
                let ok = run.apply_key(def, key_code, down, &mut self.events, &self.file.events);
                if ok {
                    self.pull_vm_from_targets();
                }
                ok
            } else {
                false
            }
        };
        let kids = self.key_children(key_code, down);
        own || kids
    }

    /// Live layer inspection states (active state id/name and transition progress).
    pub fn layer_debug_states(&self) -> Vec<LayerDebugState> {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_ref()).map_or_else(Vec::new, |r| r.layer_debug_states(&defs[r.def]))
    }

    /// Forces `layer_index` onto `state_id` and re-evaluates the pose at `dt = 0`.
    pub fn force_state(&mut self, layer_index: usize, state_id: u32) -> bool {
        let board = &self.file.artboards[self.artboard];
        let Some(run) = &mut self.sm else {
            return false;
        };
        let ok = run.force_state(&board.state_machines[run.def], board, layer_index, state_id);
        if ok {
            self.advance(0.0);
        }
        ok
    }

    pub fn get_bool(&self, name: &str) -> Option<bool> {
        match self.input(name)? {
            InputValue::Bool(v) => Some(v),
            _ => None,
        }
    }

    pub fn get_number(&self, name: &str) -> Option<f32> {
        match self.input(name)? {
            InputValue::Number(v) => Some(v),
            _ => None,
        }
    }

    /// The state machine's inputs in file order; empty without one.
    pub fn inputs(&self) -> Vec<InputInfo> {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_ref()).map_or_else(Vec::new, |r| r.inputs(&defs[r.def]))
    }

    /// Per layer of the state machine, in file order, the object id of its
    /// current state (an ExitState included); `None` for a layer without an
    /// EntryState. Empty without a state machine.
    pub fn current_states(&self) -> Vec<Option<u32>> {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_ref()).map_or_else(Vec::new, |r| r.current_states(&defs[r.def]))
    }

    fn input(&self, name: &str) -> Option<InputValue> {
        let r = self.sm.as_ref()?;
        r.get(
            &self.file.artboards[self.artboard].state_machines[r.def],
            name,
        )
    }

    fn apply_animation(&mut self) {
        let (Some(a), Some(p)) = (self.animation, &self.player) else {
            return;
        };
        let board = &self.file.artboards[self.artboard];
        let (floats, colors) = (&mut self.floats, &mut self.colors);
        apply(&board.animations[a].props, p.time(), floats, colors);
        self.sync_dynamic(false);
    }

    pub(crate) fn sync_dynamic(&mut self, force_text: bool) {
        let board = &self.file.artboards[self.artboard];
        self.vm
            .push_counts(board, &mut self.floats, &mut self.text_state);
        if board.has_layout {
            self.text_state
                .sync(board, &self.file.fonts, &self.floats, force_text);
            let text_resized = crate::layout::solve(
                board,
                &mut self.floats,
                &self.text_state,
                self.layout_size.unwrap_or([board.width, board.height]),
            );
            if text_resized {
                self.text_state
                    .sync(board, &self.file.fonts, &self.floats, true);
            }
        }
        if board.has_constraints {
            self.paths.regenerate_matching(
                &board.paths,
                &self.floats,
                None,
                false,
                board.has_layout,
            );
            crate::geom::solve_constraints(
                board,
                &self.floats,
                self.paths.paths(),
                &mut self.locals,
                &mut self.worlds,
            );
            if board.has_skins {
                self.paths.regenerate_matching(
                    &board.paths,
                    &self.floats,
                    Some(&self.worlds),
                    true,
                    board.has_layout,
                );
            }
        } else if board.has_layout {
            let worlds = board
                .has_skins
                .then(|| world_transforms(board, &self.floats));
            self.paths
                .regenerate_all(&board.paths, &self.floats, worlds.as_deref());
        } else {
            let worlds = board
                .has_skins
                .then(|| world_transforms(board, &self.floats));
            self.paths
                .regenerate(&board.paths, &self.floats, worlds.as_deref());
        }
        if !board.has_layout {
            self.text_state
                .sync(board, &self.file.fonts, &self.floats, force_text);
        }
        if board.has_text_guides {
            let solved;
            let worlds = if board.has_constraints {
                &self.worlds
            } else {
                solved = world_transforms(board, &self.floats);
                &solved
            };
            self.text_state.sync_on_paths(
                board,
                &self.file.fonts,
                &self.floats,
                self.paths.paths(),
                worlds,
            );
        }
    }
}

#[cfg(test)]
#[path = "instance_tests.rs"]
mod tests;
