//! State machine playback state owned by an `Instance`, and its public types.

mod events;
mod layer;
mod listener;
mod pose;

pub(crate) use events::Fired;
pub use events::{events_json, inputs_json};
use layer::LayerRun;
pub use listener::PointerKind;

use std::collections::HashSet;
use std::sync::Arc;

use crate::RuntimeError;
use crate::hit::HitScene;
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::{EventDef, StateMachineDef};

/// Most states (Entry, Any and Exit included) in one state machine.
pub const MAX_STATES: usize = 1024;
/// Most listeners in one state machine.
pub const MAX_LISTENERS: usize = 256;
/// Most events waiting to be drained.
pub const MAX_EVENTS: usize = 64;
/// Most pointer events waiting for the next advance.
pub const MAX_POINTER_EVENTS: usize = 32;
/// Longest Event name, in UTF-8 bytes; a longer one drops the Event at build.
pub const MAX_EVENT_NAME: usize = 1024;
/// Longest Event payload, in UTF-8 bytes; a longer one drops the Event at build.
pub const MAX_EVENT_PAYLOAD: usize = 64 * 1024;

/// An Event object fired by the state machine. The strings are shared with
/// the file, so queueing does not copy them.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: Arc<str>,
    pub payload: Arc<str>,
}

/// The value of an input; a trigger carries none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputValue {
    Bool(bool),
    Number(f32),
    Trigger,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputInfo {
    pub name: String,
    pub value: InputValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerDebugState {
    pub layer_index: usize,
    pub active_state_id: Option<u32>,
    pub active_state_name: String,
    pub mix_from_state_id: Option<u32>,
    pub mix_progress: Option<f32>,
}

/// Refuses a machine over the state or listener budget (Call 5).
pub(crate) fn check_budgets(sm: &StateMachineDef) -> Result<(), RuntimeError> {
    if sm.layers.iter().map(|l| l.states.len()).sum::<usize>() > MAX_STATES {
        return Err(RuntimeError::NotSupported(
            "state machine with more than 1024 states",
        ));
    }
    if sm.listeners.len() > MAX_LISTENERS {
        return Err(RuntimeError::NotSupported(
            "state machine with more than 256 listeners",
        ));
    }
    Ok(())
}

/// The playing state of one state machine (Call 4).
pub(crate) struct StateMachineRun {
    /// Index in `ArtboardDef::state_machines`.
    pub def: usize,
    /// Current input values, in the def's input order.
    pub values: Vec<InputValue>,
    /// Fired since the last advance, per input.
    pub triggers: Vec<bool>,
    /// Per layer of the def.
    layers: Vec<LayerRun>,
    /// Slots at the start of an advance, kept to avoid per-frame allocation.
    old_floats: Vec<f32>,
    old_colors: Vec<u32>,
    /// Waiting for the next advance (artboard space), at most `MAX_POINTER_EVENTS`.
    pointers: Vec<(PointerKind, [f32; 2])>,
    /// Per listener: the pointer was over its target at the last event.
    hovered: Vec<bool>,
    /// Union of node IDs referenced by any listener on this state machine.
    interactive: HashSet<u32>,
}

impl StateMachineRun {
    pub fn new(def: usize, sm: &StateMachineDef, board: &ArtboardDef) -> StateMachineRun {
        let interactive = sm
            .listeners
            .iter()
            .flat_map(|l| l.nodes.iter().copied())
            .collect();
        let input_count = sm.inputs.len();
        StateMachineRun {
            def,
            values: sm.inputs.iter().map(|i| i.default).collect(),
            triggers: vec![false; input_count],
            layers: sm
                .layers
                .iter()
                .map(|l| LayerRun::new(l, board, input_count))
                .collect(),
            old_floats: Vec::new(),
            old_colors: Vec::new(),
            pointers: Vec::new(),
            hovered: vec![false; sm.listeners.len()],
            interactive,
        }
    }

    /// Runs ordered pointer sub-steps (if any queued), layer transitions, playback (`dt`),
    /// and pose updates. `dt` that is not finite or is negative counts as 0. Queues events
    /// into `events`, capped at `MAX_EVENTS`. Returns true iff a float or color slot changed.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        board: &ArtboardDef,
        dt: f32,
        floats: &mut [f32],
        colors: &mut [u32],
        events: &mut Vec<Event>,
        file_events: &[EventDef],
        hit: Option<&HitScene<'_>>,
    ) -> bool {
        let dt = if dt.is_finite() && dt > 0.0 { dt } else { 0.0 };
        self.old_floats.clear();
        self.old_floats.extend_from_slice(floats);
        self.old_colors.clear();
        self.old_colors.extend_from_slice(colors);
        let def = &board.state_machines[self.def];
        if !self.pointers.is_empty()
            && let Some(scene) = hit
        {
            let mut ptrs = std::mem::take(&mut self.pointers);
            for (kind, p) in ptrs.drain(..) {
                self.apply_one_pointer(def, scene, kind, p, events, file_events);
                for (run, layer) in self.layers.iter_mut().zip(&def.layers) {
                    run.fired.start(events.len());
                    run.transition(layer, board, &self.values, &self.triggers);
                    run.fired.queue(events, file_events);
                }
                self.triggers.fill(false);
            }
            self.pointers = ptrs;
            for (run, layer) in self.layers.iter_mut().zip(&def.layers) {
                run.fired.start(events.len());
                run.play(layer, board, &self.values, dt, floats, colors);
                run.fired.queue(events, file_events);
            }
        } else {
            self.pointers.clear();
            for (run, layer) in self.layers.iter_mut().zip(&def.layers) {
                // Per layer: its transition's StateEvents, then its EventKeys.
                run.fired.start(events.len());
                run.transition(layer, board, &self.values, &self.triggers);
                run.play(layer, board, &self.values, dt, floats, colors);
                run.fired.queue(events, file_events);
            }
            self.triggers.fill(false);
        }
        // Bits, so a NaN base slot does not count as a change.
        self.old_colors != colors
            || (self.old_floats)
                .iter()
                .zip(&*floats)
                .any(|(a, b)| a.to_bits() != b.to_bits())
    }

    /// The first input named `name` (Call 4: duplicates, first wins).
    fn index(&self, sm: &StateMachineDef, name: &str) -> Option<usize> {
        sm.inputs.iter().position(|i| i.name == name)
    }

    pub fn set_bool(&mut self, sm: &StateMachineDef, name: &str, value: bool) -> bool {
        match self.index(sm, name).and_then(|i| self.values.get_mut(i)) {
            Some(InputValue::Bool(v)) => {
                *v = value;
                true
            }
            _ => false,
        }
    }

    pub fn set_number(&mut self, sm: &StateMachineDef, name: &str, value: f32) -> bool {
        match self.index(sm, name).and_then(|i| self.values.get_mut(i)) {
            Some(InputValue::Number(v)) if value.is_finite() => {
                *v = value;
                true
            }
            _ => false,
        }
    }

    pub fn fire_trigger(&mut self, sm: &StateMachineDef, name: &str) -> bool {
        let Some(i) = self.index(sm, name) else {
            return false;
        };
        match (self.values.get(i), self.triggers.get_mut(i)) {
            (Some(InputValue::Trigger), Some(t)) => {
                *t = true;
                true
            }
            _ => false,
        }
    }

    pub fn get(&self, sm: &StateMachineDef, name: &str) -> Option<InputValue> {
        self.values.get(self.index(sm, name)?).copied()
    }

    /// Per layer, the current state's object id (Exit included); `None` inert.
    pub fn current_states(&self, sm: &StateMachineDef) -> Vec<Option<u32>> {
        (self.layers.iter().zip(&sm.layers))
            .map(|(run, layer)| run.state_id(layer))
            .collect()
    }

    pub fn layer_debug_states(&self, sm: &StateMachineDef) -> Vec<LayerDebugState> {
        self.layers
            .iter()
            .zip(&sm.layers)
            .enumerate()
            .map(|(i, (run, layer))| run.debug_state(layer, i))
            .collect()
    }

    pub fn force_state(
        &mut self,
        sm: &StateMachineDef,
        board: &ArtboardDef,
        layer_index: usize,
        state_id: u32,
    ) -> bool {
        match (self.layers.get_mut(layer_index), sm.layers.get(layer_index)) {
            (Some(run), Some(layer)) => run.force_state(layer, board, state_id),
            _ => false,
        }
    }

    pub fn inputs(&self, sm: &StateMachineDef) -> Vec<InputInfo> {
        sm.inputs
            .iter()
            .zip(&self.values)
            .map(|(d, &value)| InputInfo {
                name: d.name.clone(),
                value,
            })
            .collect()
    }
}
