//! State machine definitions (plan Contracts, "Runtime model"). Indices point
//! into the owning `Vec`; an animation index points into
//! `ArtboardDef::animations`, an event index into `File::events`.

use std::sync::Arc;

use vbie_schema::{BoolChange, ConditionOp, LayerBlendMode, ListenerEvent, StateEventWhen};

use crate::animation::Interpolator;
use crate::state_machine::InputValue;

pub(crate) struct StateMachineDef {
    pub name: String,
    pub inputs: Vec<InputDef>,
    pub layers: Vec<LayerDef>,
    pub listeners: Vec<ListenerDef>,
    pub key_listeners: Vec<KeyListenerDef>,
}

pub(crate) struct KeyListenerDef {
    pub key_code: String,
    pub down: bool,
    pub actions: Vec<ActionDef>,
}

/// File order of the machine's input children.
pub(crate) struct InputDef {
    pub name: String,
    pub default: InputValue,
}

pub(crate) struct LayerDef {
    /// The first EntryState; `None` = an inert layer.
    pub entry: Option<usize>,
    /// The first AnyState.
    pub any: Option<usize>,
    pub blend: LayerBlendMode,
    pub states: Vec<StateDef>,
}

pub(crate) struct StateDef {
    /// The state's object id.
    pub id: u32,
    pub name: String,
    pub kind: StateKind,
    pub transitions: Vec<TransitionDef>,
    pub events: Vec<(StateEventWhen, usize)>,
}

pub(crate) enum StateKind {
    Entry,
    Any,
    Exit,
    /// `animation` is `None` when it is not owned by the machine's artboard.
    Animation {
        animation: Option<usize>,
        speed: f32,
        /// A NumberInput of this machine whose value multiplies `speed` (format 1.9).
        speed_input: Option<usize>,
    },
    /// `input`: a NumberInput of this machine, else `None` (reads 0).
    /// `animations`: `(value, animation)` sorted by value, ties in file order.
    Blend1D {
        input: Option<usize>,
        animations: Vec<(f32, usize)>,
    },
    Blend2D {
        x_input: Option<usize>,
        y_input: Option<usize>,
        animations: Vec<([f32; 2], usize)>,
    },
}

pub(crate) struct TransitionDef {
    /// A state of the same layer; `None` = disabled.
    pub target: Option<usize>,
    pub duration: f32,
    pub exit_time: f32,
    pub interruptible: bool,
    pub interp: Option<Arc<dyn Interpolator + Send + Sync>>,
    pub conditions: Vec<ConditionDef>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ConditionDef {
    Bool {
        input: usize,
        op: ConditionOp,
    },
    Number {
        input: usize,
        op: ConditionOp,
        value: f32,
    },
    Trigger {
        input: usize,
    },
    /// Its input is missing, of the wrong kind or of another machine.
    Never,
}

pub(crate) struct ListenerDef {
    /// The target node id, then its descendants (depth-first, file order);
    /// empty = disabled.
    pub nodes: Vec<u32>,
    pub event: ListenerEvent,
    pub actions: Vec<ActionDef>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ActionDef {
    Bool { input: usize, change: BoolChange },
    Number { input: usize, value: f32 },
    Trigger { input: usize },
    Fire { event: usize },
}

pub(crate) type EventDef = crate::state_machine::Event;
