//! State machine definitions (plan Contracts, "Runtime model"). Indices point
//! into the owning `Vec`; an animation index points into
//! `ArtboardDef::animations`, an event index into `File::events`.

use std::sync::Arc;

use vbie_schema::{BoolChange, ConditionOp, ListenerEvent, StateEventWhen};

use crate::animation::Interpolator;
use crate::state_machine::InputValue;

pub(crate) struct StateMachineDef {
    pub name: String,
    pub inputs: Vec<InputDef>,
    pub layers: Vec<LayerDef>,
    pub listeners: Vec<ListenerDef>,
}

/// File order of the machine's input children.
pub(crate) struct InputDef {
    pub name: String,
    pub default: InputValue,
}

pub(crate) struct LayerDef {
    /// The first EntryState; `None` = an inert layer.
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub entry: Option<usize>,
    /// The first AnyState.
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub any: Option<usize>,
    pub states: Vec<StateDef>,
}

pub(crate) struct StateDef {
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub kind: StateKind,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub transitions: Vec<TransitionDef>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 5"))]
    pub events: Vec<(StateEventWhen, usize)>,
}

pub(crate) enum StateKind {
    Entry,
    Any,
    Exit,
    /// `animation` is `None` when it is not owned by the machine's artboard.
    Animation {
        #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
        animation: Option<usize>,
        #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
        speed: f32,
    },
    /// `input`: a NumberInput of this machine, else `None` (reads 0).
    /// `animations`: `(value, animation)` sorted by value, ties in file order.
    Blend1D {
        #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 4"))]
        input: Option<usize>,
        #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 4"))]
        animations: Vec<(f32, usize)>,
    },
}

pub(crate) struct TransitionDef {
    /// A state of the same layer; `None` = disabled.
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub target: Option<usize>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub duration: f32,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub exit_time: f32,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
    pub interruptible: bool,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 4"))]
    pub interp: Option<Arc<dyn Interpolator + Send + Sync>>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 3"))]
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
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 6"))]
    pub nodes: Vec<u32>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 6"))]
    pub event: ListenerEvent,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 6"))]
    pub actions: Vec<ActionDef>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ActionDef {
    Bool { input: usize, change: BoolChange },
    Number { input: usize, value: f32 },
    Trigger { input: usize },
    Fire { event: usize },
}

pub(crate) struct EventDef {
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 5"))]
    pub name: String,
    #[cfg_attr(not(test), expect(dead_code, reason = "read from Task 5"))]
    pub payload: String,
}
