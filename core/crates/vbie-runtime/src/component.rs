//! Nested artboard component instantiation, disjoint path IDs, event bubbling,
//! pointer/key forwarding, and dotted-path ViewModel dispatch (format 1.8).

use std::collections::HashSet;

use vbie_draw::{Encoder, Mat2D};

use crate::emit::SceneInput;
use crate::model::artboard::ArtboardDef;
use crate::model::scene::{NodeKind, world_transforms};
use crate::model::viewmodel::OverrideDef;
use crate::state_machine::{MAX_EVENTS, PointerKind};
use crate::viewmodel::{ViewModelStore, VmPropInfo};
use crate::{Instance, RuntimeError};

/// Maximum nested component depth allowed (`root = 0`, `child = 1..=16`).
pub const MAX_COMPONENT_DEPTH: usize = 16;
/// Maximum total instantiated child component instances per root instance.
pub const MAX_COMPONENT_INSTANCES: usize = 256;

pub(crate) struct ChildComponent {
    pub node_idx: usize,
    pub name: String,
    pub inst: Instance,
    /// Multiplies the parent's `dt`; a non-positive or non-finite scale holds the component.
    pub time_scale: f32,
    /// The head start applied at creation and again after every reset.
    pub time_offset: f32,
}

/// Starts `inst` `offset` seconds in, without replaying the events it skipped.
fn head_start(inst: &mut Instance, offset: f32) {
    if offset > 0.0 {
        inst.advance(offset);
        inst.events.clear();
    }
}

/// Longest head start `timeOffset` gives a component, in seconds.
const MAX_TIME_OFFSET: f32 = 60.0;

impl Instance {
    pub(crate) fn init_children(
        &mut self,
        depth: usize,
        next_path_offset: &mut u32,
        count_budget: &mut usize,
        stack: &mut Vec<usize>,
    ) -> Result<(), RuntimeError> {
        let board = &self.file.artboards[self.artboard];
        if board.component_count == 0 {
            return Ok(());
        }
        if depth >= MAX_COMPONENT_DEPTH {
            return Err(RuntimeError::ComponentBudget);
        }
        let mut children = Vec::with_capacity(board.component_count);
        for (node_idx, node) in board.nodes.iter().enumerate() {
            let NodeKind::Component(c) = &node.kind else {
                continue;
            };
            let Some(target_idx) = c.target_artboard else {
                continue;
            };
            if stack.contains(&target_idx) {
                return Err(RuntimeError::ComponentCycle);
            }
            if *count_budget >= MAX_COMPONENT_INSTANCES {
                return Err(RuntimeError::ComponentBudget);
            }
            *count_budget += 1;

            let sm_name = (!c.state_machine.is_empty()).then_some(c.state_machine.as_str());
            let path_offset = *next_path_offset;
            let child_inst = Instance::new_component(
                self.file.clone(),
                target_idx,
                sm_name,
                c.view_model_id,
                c.overrides.clone(),
                path_offset,
                depth + 1,
                next_path_offset,
                count_budget,
                stack,
            )?;
            let mut child_inst = child_inst;
            let time_offset = if c.time_offset.is_finite() {
                c.time_offset.clamp(0.0, MAX_TIME_OFFSET)
            } else {
                0.0
            };
            head_start(&mut child_inst, time_offset);
            children.push(ChildComponent {
                node_idx,
                name: c.name.clone(),
                inst: child_inst,
                time_scale: if c.time_scale.is_finite() {
                    c.time_scale.max(0.0)
                } else {
                    0.0
                },
                time_offset,
            });
        }
        self.children = children;
        Ok(())
    }

    pub(crate) fn emit_resources(&mut self, out: &mut Encoder, sent_images: &mut HashSet<u32>) {
        let board = &self.file.artboards[self.artboard];
        self.paths
            .emit_offset(&board.paths, self.path_id_offset, out);
        self.text_state.emit_offset(self.path_id_offset, out);
        if !self.images_sent {
            for &id in &board.images {
                if sent_images.insert(id)
                    && let Some((mime, bytes)) = self.file.assets.get(id as usize - 1)
                {
                    out.define_image(id, *mime, bytes);
                }
            }
            self.images_sent = true;
        }
        for child in &mut self.children {
            child.inst.emit_resources(out, sent_images);
        }
    }

    pub(crate) fn invalidate_children(&mut self) {
        for child in &mut self.children {
            child.inst.invalidate_paths();
        }
    }

    pub(crate) fn scene_input(&self) -> SceneInput<'_> {
        let board = &self.file.artboards[self.artboard];
        let mut comp_inputs: Vec<Option<(&ArtboardDef, SceneInput<'_>)>> =
            (0..board.component_count).map(|_| None).collect();
        for child in &self.children {
            if let NodeKind::Component(c) = &board.nodes[child.node_idx].kind
                && c.child_idx < comp_inputs.len()
            {
                let child_board = &self.file.artboards[child.inst.artboard];
                comp_inputs[c.child_idx] = Some((child_board, child.inst.scene_input()));
            }
        }
        SceneInput {
            floats: &self.floats,
            colors: &self.colors,
            paths: self.paths.paths(),
            text_paths: self.text_state.paths(),
            path_id_offset: self.path_id_offset,
            solved: board
                .has_constraints
                .then_some((&self.locals[..], &self.worlds[..])),
            components: comp_inputs,
        }
    }

    pub(crate) fn advance_children(&mut self, dt: f32) -> bool {
        let mut any_changed = false;
        for child in &mut self.children {
            if child.inst.advance(dt * child.time_scale) {
                any_changed = true;
            }
            let room = MAX_EVENTS.saturating_sub(self.events.len());
            if room > 0 {
                let evs = child.inst.drain_events();
                self.events.extend(evs.into_iter().take(room));
            } else {
                child.inst.events.clear();
            }
        }
        any_changed
    }

    pub(crate) fn pointer_children(&mut self, kind: PointerKind, artboard_pt: [f32; 2]) -> bool {
        if self.children.is_empty() {
            return false;
        }
        let board = &self.file.artboards[self.artboard];
        let owned_worlds;
        let worlds: &[Mat2D] = if board.has_constraints && self.worlds.len() == board.nodes.len() {
            &self.worlds
        } else {
            owned_worlds = world_transforms(board, &self.floats);
            &owned_worlds
        };
        let mut accepted = false;
        for child in &mut self.children {
            let Some(world) = worlds.get(child.node_idx) else {
                continue;
            };
            let Some(inv) = world.invert() else {
                continue;
            };
            let local_p = crate::hit::map(inv, artboard_pt);
            if local_p.iter().all(|v| v.is_finite()) && child.inst.pointer_artboard(kind, local_p) {
                accepted = true;
            }
        }
        accepted
    }

    pub(crate) fn pointer_artboard(&mut self, kind: PointerKind, p: [f32; 2]) -> bool {
        let own = self.sm.as_mut().is_some_and(|sm| sm.queue_pointer(kind, p));
        let kids = self.pointer_children(kind, p);
        own || kids
    }

    pub(crate) fn key_children(&mut self, key_code: &str, down: bool) -> bool {
        let mut matched = false;
        for child in &mut self.children {
            if child.inst.key(key_code, down) {
                matched = true;
            }
            let room = MAX_EVENTS.saturating_sub(self.events.len());
            if room > 0 {
                let evs = child.inst.drain_events();
                self.events.extend(evs.into_iter().take(room));
            } else {
                child.inst.events.clear();
            }
        }
        matched
    }

    pub(crate) fn reset_children(&mut self) {
        for child in &mut self.children {
            child.inst.reset();
            head_start(&mut child.inst, child.time_offset);
        }
    }

    /// Returns whether a target changed.
    pub(crate) fn sync_vm_to_targets(&mut self, from_advance: bool) -> bool {
        let board = &self.file.artboards[self.artboard];
        let sm_pair = self.sm.as_mut().map(|r| (r, &board.state_machines[..]));
        let (slots_changed, text_changed) = self.vm.push_bindings(
            board,
            &mut self.floats,
            &mut self.colors,
            &mut self.text_state,
            sm_pair,
        );
        if (slots_changed || text_changed) && !from_advance {
            self.sync_dynamic(text_changed);
        } else if text_changed && from_advance {
            self.text_state
                .sync(board, &self.file.fonts, &self.floats, false);
        }
        slots_changed || text_changed
    }

    pub(crate) fn pull_vm_from_targets(&mut self) {
        let board = &self.file.artboards[self.artboard];
        let sm_pair = self.sm.as_ref().map(|r| (r, &board.state_machines[..]));
        self.vm
            .pull_bindings(board, &self.floats, &self.colors, &self.text_state, sm_pair);
    }

    fn resolve_vm_mut<'a, 'b>(&'a mut self, path: &'b str) -> Option<(&'a mut Instance, &'b str)> {
        if let Some((comp, rest)) = path.split_once('.') {
            for child in &mut self.children {
                if child.name == comp {
                    return child.inst.resolve_vm_mut(rest);
                }
            }
            return None;
        }
        Some((self, path))
    }

    fn resolve_vm<'a, 'b>(&'a self, path: &'b str) -> Option<(&'a Instance, &'b str)> {
        if let Some((comp, rest)) = path.split_once('.') {
            for child in &self.children {
                if child.name == comp {
                    return child.inst.resolve_vm(rest);
                }
            }
            return None;
        }
        Some((self, path))
    }

    fn collect_vm_props(&self, prefix: &str, out: &mut Vec<VmPropInfo>) {
        for mut p in self.vm.properties() {
            if !prefix.is_empty() {
                p.name = format!("{prefix}.{}", p.name);
            }
            out.push(p);
        }
        for child in &self.children {
            if child.name.is_empty() {
                continue;
            }
            let next_prefix = if prefix.is_empty() {
                child.name.clone()
            } else {
                format!("{prefix}.{}", child.name)
            };
            child.inst.collect_vm_props(&next_prefix, out);
        }
    }

    /// Lists ViewModel properties on the root instance and named child components
    /// (prefixed `<componentName>.<propName>`).
    pub fn vm_properties(&self) -> Vec<VmPropInfo> {
        let mut out = Vec::new();
        self.collect_vm_props("", &mut out);
        out
    }

    pub fn vm_set_number(&mut self, name: &str, value: f32) -> bool {
        let Some((inst, leaf)) = self.resolve_vm_mut(name) else {
            return false;
        };
        if !inst.vm.set_number(leaf, value) {
            return false;
        }
        inst.sync_vm_to_targets(false);
        true
    }

    pub fn vm_get_number(&self, name: &str) -> Option<f32> {
        let (inst, leaf) = self.resolve_vm(name)?;
        inst.vm.get_number(leaf)
    }

    pub fn vm_set_bool(&mut self, name: &str, value: bool) -> bool {
        let Some((inst, leaf)) = self.resolve_vm_mut(name) else {
            return false;
        };
        if !inst.vm.set_bool(leaf, value) {
            return false;
        }
        inst.sync_vm_to_targets(false);
        true
    }

    pub fn vm_get_bool(&self, name: &str) -> Option<bool> {
        let (inst, leaf) = self.resolve_vm(name)?;
        inst.vm.get_bool(leaf)
    }

    pub fn vm_set_string(&mut self, name: &str, value: &str) -> bool {
        let Some((inst, leaf)) = self.resolve_vm_mut(name) else {
            return false;
        };
        if !inst.vm.set_string(leaf, value) {
            return false;
        }
        inst.sync_vm_to_targets(false);
        true
    }

    pub fn vm_get_string(&self, name: &str) -> Option<&str> {
        let (inst, leaf) = self.resolve_vm(name)?;
        inst.vm.get_string(leaf)
    }

    pub fn vm_set_color(&mut self, name: &str, value: u32) -> bool {
        let Some((inst, leaf)) = self.resolve_vm_mut(name) else {
            return false;
        };
        if !inst.vm.set_color(leaf, value) {
            return false;
        }
        inst.sync_vm_to_targets(false);
        true
    }

    pub fn vm_get_color(&self, name: &str) -> Option<u32> {
        let (inst, leaf) = self.resolve_vm(name)?;
        inst.vm.get_color(leaf)
    }

    pub fn vm_fire_trigger(&mut self, name: &str) -> bool {
        let Some((inst, leaf)) = self.resolve_vm_mut(name) else {
            return false;
        };
        if !inst.vm.fire_trigger(leaf) {
            return false;
        }
        inst.sync_vm_to_targets(false);
        true
    }
}

pub(crate) fn init_vm_store(
    file: &crate::File,
    board: &ArtboardDef,
    vm_override_id: Option<u32>,
    overrides: &[OverrideDef],
) -> ViewModelStore {
    let vm_idx = vm_override_id
        .or(board.view_model_id)
        .and_then(|id| file.vm_by_id.get(&id).copied());
    ViewModelStore::new(vm_idx, &file.view_models, overrides)
}
