//! Pointer input and listeners (plan Calls 8–9): queued pointer events are
//! hit-tested against the last pose at step 1 of the next advance.

use std::collections::HashMap;

use vbie_schema::{BoolChange, ListenerEvent};

use super::{Event, Fired, InputValue, MAX_POINTER_EVENTS, StateMachineRun};
use crate::NodeView;
use crate::hit::{P, node_hit};
use crate::model::state_machine::{ActionDef, EventDef, StateMachineDef};

/// What the pointer did. `Leave`: it left the view or a touch ended; a miss
/// for every listener.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Down = 0,
    Up = 1,
    Move = 2,
    Leave = 3,
}

impl PointerKind {
    pub fn from_u32(v: u32) -> Option<PointerKind> {
        Some(match v {
            0 => PointerKind::Down,
            1 => PointerKind::Up,
            2 => PointerKind::Move,
            3 => PointerKind::Leave,
            _ => return None,
        })
    }
}

impl StateMachineRun {
    /// Queues an event at artboard point `p`; a `Move` replaces a `Move` at
    /// the tail. `false` when the queue is full.
    pub fn queue_pointer(&mut self, kind: PointerKind, p: P) -> bool {
        if self.hovered.is_empty() {
            return true; // no listener: nothing to hit-test
        }
        let full = self.pointers.len() >= MAX_POINTER_EVENTS;
        match self.pointers.last_mut() {
            Some(last) if kind == PointerKind::Move && last.0 == PointerKind::Move => {
                *last = (kind, p);
            }
            _ if full => return false,
            _ => self.pointers.push((kind, p)),
        }
        true
    }

    pub fn has_pointers(&self) -> bool {
        !self.pointers.is_empty()
    }

    /// Step 1 of an advance: applies the queued events in order against
    /// `views` (the last pose), changing inputs and queueing events.
    pub fn apply_pointers(
        &mut self,
        sm: &StateMachineDef,
        views: &[NodeView],
        events: &mut Vec<Event>,
        file_events: &[EventDef],
    ) {
        let at: HashMap<u32, usize> = views.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        // Per event: each node is hit-tested at most once, on first use, and each
        // target's subtree is scanned once (`nodes` starts with the target id).
        let mut memo: Vec<Option<bool>> = vec![None; views.len()];
        let mut by_target: HashMap<u32, bool> = HashMap::new();
        let mut fired = Fired::default();
        fired.start(events.len());
        for (kind, p) in self.pointers.drain(..) {
            memo.fill(None);
            by_target.clear();
            for (l, hovered) in sm.listeners.iter().zip(&mut self.hovered) {
                let hit = kind != PointerKind::Leave
                    && l.nodes.first().is_some_and(|target| {
                        *by_target.entry(*target).or_insert_with(|| {
                            l.nodes.iter().any(|id| {
                                at.get(id).is_some_and(|&i| {
                                    *memo[i].get_or_insert_with(|| node_hit(&views[i], p, 0.0))
                                })
                            })
                        })
                    });
                let fires = match l.event {
                    ListenerEvent::Enter => hit && !*hovered,
                    ListenerEvent::Exit => !hit && *hovered,
                    ListenerEvent::Down => hit && kind == PointerKind::Down,
                    ListenerEvent::Up => hit && kind == PointerKind::Up,
                    ListenerEvent::Move => hit && kind == PointerKind::Move,
                };
                *hovered = hit;
                if fires {
                    for a in &l.actions {
                        act(*a, &mut self.values, &mut self.triggers, &mut fired);
                    }
                }
            }
        }
        fired.queue(events, file_events);
    }
}

/// Runs one listener action; build checked the input kinds (Call 5).
fn act(a: ActionDef, values: &mut [InputValue], triggers: &mut [bool], fired: &mut Fired) {
    match a {
        ActionDef::Bool { input, change } => {
            if let Some(InputValue::Bool(v)) = values.get_mut(input) {
                *v = match change {
                    BoolChange::SetFalse => false,
                    BoolChange::SetTrue => true,
                    BoolChange::Toggle => !*v,
                };
            }
        }
        ActionDef::Number { input, value } => {
            if let Some(InputValue::Number(v)) = values.get_mut(input) {
                *v = value;
            }
        }
        ActionDef::Trigger { input } => {
            if let Some(t) = triggers.get_mut(input) {
                *t = true;
            }
        }
        ActionDef::Fire { event } => fired.extend([event]),
    }
}
