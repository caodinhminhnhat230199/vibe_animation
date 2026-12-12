//! State machine playback state owned by an `Instance`, and its public types.

use crate::RuntimeError;
use crate::model::state_machine::StateMachineDef;

/// Most states (Entry, Any and Exit included) in one state machine.
pub const MAX_STATES: usize = 1024;
/// Most listeners in one state machine.
pub const MAX_LISTENERS: usize = 256;
/// Most events waiting to be drained.
pub const MAX_EVENTS: usize = 64;
/// Most pointer events waiting for the next advance.
pub const MAX_POINTER_EVENTS: usize = 32;

/// An Event object fired by the state machine.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub payload: String,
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
}

impl StateMachineRun {
    pub fn new(def: usize, sm: &StateMachineDef) -> StateMachineRun {
        StateMachineRun {
            def,
            values: sm.inputs.iter().map(|i| i.default).collect(),
            triggers: vec![false; sm.inputs.len()],
        }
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
