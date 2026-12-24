//! Moves values between a [`ViewModelStore`] and the pose, text runs and state machine inputs.

use vbie_schema::{BindingDir, ViewModelKind};

use super::ViewModelStore;
use crate::emit::TextCache;
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::StateMachineDef;
use crate::model::viewmodel::BindingTarget;
use crate::state_machine::{InputValue, StateMachineRun};

impl ViewModelStore {
    /// Writes `vmToTarget` / `twoWay` bindings onto artboard slots, text runs, and SM inputs.
    /// Returns `(slots_changed, text_changed, consume_triggers)`.
    pub fn push_bindings(
        &mut self,
        board: &ArtboardDef,
        floats: &mut [f32],
        colors: &mut [u32],
        text_state: &mut TextCache,
        mut sm: Option<(&mut StateMachineRun, &[StateMachineDef])>,
    ) -> (bool, bool) {
        if board.bindings.is_empty() || self.slots.is_empty() {
            return (false, false);
        }
        let (mut slots_changed, mut text_changed) = (false, false);
        for b in &board.bindings {
            if b.dir == BindingDir::TargetToVm {
                continue;
            }
            let Some(&si) = self.by_id.get(&b.vm_prop_id) else {
                continue;
            };
            let s = &self.slots[si];
            let progress = b.progress.and_then(|i| floats.get(i)).map_or(1.0, |p| *p);
            match &b.target {
                BindingTarget::FloatSlot(fi) => {
                    if let Some(val) = match s.kind {
                        ViewModelKind::Number => Some(b.counted(s.number_val, progress) as f32),
                        ViewModelKind::EnumKind => Some(s.number_val),
                        ViewModelKind::Boolean => Some(if s.bool_val { 1.0 } else { 0.0 }),
                        _ => None,
                    } && val.is_finite()
                        && let Some(dst) = floats.get_mut(*fi)
                        && *dst != val
                    {
                        *dst = val;
                        slots_changed = true;
                    }
                }
                BindingTarget::ColorSlot(ci) => {
                    if s.kind == ViewModelKind::Color
                        && let Some(dst) = colors.get_mut(*ci)
                        && *dst != s.color_val
                    {
                        *dst = s.color_val;
                        slots_changed = true;
                    }
                }
                BindingTarget::TextRunString(slot) => {
                    let txt: String = match s.kind {
                        ViewModelKind::String | ViewModelKind::EnumKind => s.string_val.clone(),
                        ViewModelKind::Number => b.text(s.number_val, progress),
                        ViewModelKind::Boolean => s.bool_val.to_string(),
                        ViewModelKind::Color => format!("#{:08X}", s.color_val),
                        ViewModelKind::Trigger => continue,
                    };
                    if text_state.run_text(*slot) != Some(txt.as_str())
                        && text_state.set_run_by_slot(*slot, &txt)
                    {
                        text_changed = true;
                    }
                }
                BindingTarget::SmInput(name) => {
                    if let Some((ref mut run, defs)) = sm {
                        let def = &defs[run.def];
                        match s.kind {
                            ViewModelKind::Number | ViewModelKind::EnumKind => {
                                let _ = run.set_number(def, name, s.number_val);
                            }
                            ViewModelKind::Boolean => {
                                let _ = run.set_bool(def, name, s.bool_val);
                            }
                            ViewModelKind::Trigger if self.pending_triggers[si] => {
                                let _ = run.fire_trigger(def, name);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        self.pending_triggers.fill(false);
        (slots_changed, text_changed)
    }

    /// Rewrites the targets of numbers that count with `progress`, once the pose has set it.
    pub fn push_counts(&self, board: &ArtboardDef, floats: &mut [f32], text_state: &mut TextCache) {
        for b in &board.bindings {
            let Some(&progress) = b.progress.and_then(|i| floats.get(i)) else {
                continue;
            };
            let Some(s) = self.by_id.get(&b.vm_prop_id).map(|&i| &self.slots[i]) else {
                continue;
            };
            if s.kind != ViewModelKind::Number || b.dir == BindingDir::TargetToVm {
                continue;
            }
            match &b.target {
                BindingTarget::FloatSlot(fi) => {
                    let val = b.counted(s.number_val, progress) as f32;
                    if val.is_finite()
                        && let Some(dst) = floats.get_mut(*fi)
                    {
                        *dst = val;
                    }
                }
                BindingTarget::TextRunString(slot) => {
                    let text = b.text(s.number_val, progress);
                    if text_state.run_text(*slot) != Some(text.as_str()) {
                        text_state.set_run_by_slot(*slot, &text);
                    }
                }
                _ => {}
            }
        }
    }

    /// Reads back `targetToVm` / `twoWay` bindings after SM/animation advance.
    pub fn pull_bindings(
        &mut self,
        board: &ArtboardDef,
        floats: &[f32],
        colors: &[u32],
        text_state: &TextCache,
        sm: Option<(&StateMachineRun, &[StateMachineDef])>,
    ) {
        if board.bindings.is_empty() || self.slots.is_empty() {
            return;
        }
        for b in &board.bindings {
            // A counted target holds part of the number; reading it back would shrink the source.
            if b.dir == BindingDir::VmToTarget || b.progress.is_some() {
                continue;
            }
            let Some(&si) = self.by_id.get(&b.vm_prop_id) else {
                continue;
            };
            let s = &mut self.slots[si];
            match &b.target {
                BindingTarget::FloatSlot(fi) => {
                    if let Some(&v) = floats.get(*fi)
                        && v.is_finite()
                    {
                        match s.kind {
                            ViewModelKind::Number => s.number_val = v,
                            ViewModelKind::Boolean => s.bool_val = v != 0.0,
                            ViewModelKind::EnumKind if !s.enum_values.is_empty() => {
                                let ei =
                                    v.round().clamp(0.0, (s.enum_values.len() - 1) as f32) as usize;
                                s.number_val = ei as f32;
                                s.string_val = s.enum_values[ei].clone();
                            }
                            _ => {}
                        }
                    }
                }
                BindingTarget::ColorSlot(ci) => {
                    if s.kind == ViewModelKind::Color
                        && let Some(&c) = colors.get(*ci)
                    {
                        s.color_val = c;
                    }
                }
                BindingTarget::TextRunString(slot) => {
                    if s.kind == ViewModelKind::String
                        && let Some(t) = text_state.run_text(*slot)
                    {
                        s.string_val = t.to_owned();
                    }
                }
                BindingTarget::SmInput(name) => {
                    if let Some((run, defs)) = sm
                        && let Some(val) = run.get(&defs[run.def], name)
                    {
                        match (s.kind, val) {
                            (ViewModelKind::Number, InputValue::Number(v)) => s.number_val = v,
                            (ViewModelKind::Boolean, InputValue::Bool(v)) => s.bool_val = v,
                            (ViewModelKind::EnumKind, InputValue::Number(v))
                                if !s.enum_values.is_empty() =>
                            {
                                let ei =
                                    v.round().clamp(0.0, (s.enum_values.len() - 1) as f32) as usize;
                                s.number_val = ei as f32;
                                s.string_val = s.enum_values[ei].clone();
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
}
