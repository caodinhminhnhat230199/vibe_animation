//! Interactive preview session (`Editor::play_*`): runs the real `vbie_runtime`
//! state-machine engine on the preview document without mutating it.

use crate::resolve::existing;
use crate::{EditError, Editor};
use vbie_format::{Object, Value};
use vbie_runtime::{
    Instance, PointerKind, RuntimeError, Viewport, events_json, inputs_json, vm_properties_json,
};
use vbie_schema::{props, types};

pub(crate) struct Play {
    instance: Instance,
    view: Viewport,
}

impl std::fmt::Debug for Play {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Play")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

fn sm_name(o: &Object) -> &str {
    match o.get(props::NAME) {
        Some(Value::String(s)) => s,
        _ => "",
    }
}

impl Editor {
    /// Starts (or replaces) a live state-machine preview on the active artboard.
    pub fn play_start(&mut self, state_machine: u32) -> Result<(), EditError> {
        let sm = existing(&self.doc, state_machine)?;
        if sm.type_key != types::STATE_MACHINE {
            return Err(EditError::NotStateMachine(state_machine));
        }
        let name = sm_name(sm).to_owned();
        let dup = self.doc.document().objects.iter().any(|o| {
            o.type_key == types::STATE_MACHINE && o.id() != state_machine && sm_name(o) == name
        });
        if dup {
            return Err(EditError::BadCommand(format!(
                "another state machine is also named \"{name}\""
            )));
        }
        let Some(file) = self.preview.file(self.doc.document()) else {
            return Err(EditError::NoArtboard);
        };
        let view = self.preview.view(self.doc.document());
        let instance = Instance::new_on_artboard(file, self.preview.artboard_index(), Some(&name))
            .map_err(|e| match e {
                // The runtime files a machine under the artboard its first state's animation keys, or the first one.
                RuntimeError::StateMachineNotFound(_) => EditError::BadCommand(format!(
                    "\"{name}\" cannot play on this artboard yet: its first state needs an animation with keys here"
                )),
                RuntimeError::NotSupported(m) => EditError::BadCommand(m.to_owned()),
                RuntimeError::NoArtboard | RuntimeError::ArtboardNotFound(_) => {
                    EditError::NoArtboard
                }
                RuntimeError::Format(f) => EditError::Invalid(f),
                RuntimeError::ComponentCycle | RuntimeError::ComponentBudget => {
                    EditError::BadCommand(e.to_string())
                }
            })?;
        self.play = Some(Play { instance, view });
        Ok(())
    }

    pub fn play_stop(&mut self) {
        self.play = None;
    }

    pub fn playing(&self) -> bool {
        self.play.is_some()
    }

    fn play_mut(&mut self) -> Result<&mut Play, EditError> {
        self.play.as_mut().ok_or(EditError::NotPlaying)
    }

    fn play_ref(&self) -> Result<&Play, EditError> {
        self.play.as_ref().ok_or(EditError::NotPlaying)
    }

    pub fn play_advance(&mut self, dt: f32) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.advance(dt))
    }

    pub fn play_pointer(&mut self, kind: u32, x: f32, y: f32) -> Result<bool, EditError> {
        let p = self.play_mut()?;
        let kind = match kind {
            0 => PointerKind::Down,
            1 => PointerKind::Up,
            2 => PointerKind::Move,
            3 => PointerKind::Leave,
            _ => {
                return Err(EditError::BadCommand(format!(
                    "unknown pointer kind {kind}"
                )));
            }
        };
        Ok(p.instance.pointer(kind, x, y))
    }

    pub fn play_set_bool(&mut self, name: &str, value: bool) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.set_bool(name, value))
    }

    pub fn play_set_number(&mut self, name: &str, value: f32) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.set_number(name, value))
    }

    pub fn play_fire_trigger(&mut self, name: &str) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.fire_trigger(name))
    }

    pub fn play_inputs(&self) -> Result<String, EditError> {
        Ok(inputs_json(&self.play_ref()?.instance.inputs()))
    }

    pub fn play_events(&mut self) -> Result<String, EditError> {
        let events = self.play_mut()?.instance.drain_events();
        Ok(events_json(&events))
    }

    pub fn play_current_states(&self) -> Result<Vec<Option<u32>>, EditError> {
        Ok(self.play_ref()?.instance.current_states())
    }

    pub fn play_key(&mut self, key_code: &str, down: bool) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.key(key_code, down))
    }

    pub fn play_layer_debug_states(&self) -> Result<serde_json::Value, EditError> {
        let states: Vec<serde_json::Value> = self
            .play_ref()?
            .instance
            .layer_debug_states()
            .into_iter()
            .map(|s| {
                serde_json::json!({
                    "layerIndex": s.layer_index,
                    "activeStateId": s.active_state_id,
                    "activeStateName": s.active_state_name,
                    "mixFromStateId": s.mix_from_state_id,
                    "mixProgress": s.mix_progress,
                })
            })
            .collect();
        Ok(serde_json::Value::Array(states))
    }

    pub fn play_force_state(
        &mut self,
        layer_index: usize,
        state_id: u32,
    ) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.force_state(layer_index, state_id))
    }

    pub fn play_vm_properties(&self) -> Result<String, EditError> {
        Ok(vm_properties_json(
            &self.play_ref()?.instance.vm_properties(),
        ))
    }

    pub fn play_vm_set_number(&mut self, name: &str, value: f32) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.vm_set_number(name, value))
    }

    pub fn play_vm_set_bool(&mut self, name: &str, value: bool) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.vm_set_bool(name, value))
    }

    pub fn play_vm_set_string(&mut self, name: &str, value: &str) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.vm_set_string(name, value))
    }

    pub fn play_vm_set_color(&mut self, name: &str, value: u32) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.vm_set_color(name, value))
    }

    pub fn play_vm_fire_trigger(&mut self, name: &str) -> Result<bool, EditError> {
        Ok(self.play_mut()?.instance.vm_fire_trigger(name))
    }

    pub fn play_draw(&mut self) -> Result<usize, EditError> {
        let p = self.play.as_mut().ok_or(EditError::NotPlaying)?;
        self.out.clear();
        p.instance.draw(p.view, &mut self.out);
        Ok(self.out.as_bytes().len())
    }
}
