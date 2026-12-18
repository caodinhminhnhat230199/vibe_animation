//! Pointer input and listeners (plan Calls 8–9): queued pointer events are
//! hit-tested in order against the pre-advance pose with occlusion/clip/opacity awareness.

use vbie_schema::{BoolChange, ListenerEvent};

use super::{Event, Fired, InputValue, MAX_POINTER_EVENTS, StateMachineRun};
use crate::hit::{HitScene, P};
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

    /// Applies one pointer event against `scene` (`winner` = top-most interactive target under `p`).
    pub(super) fn apply_one_pointer(
        &mut self,
        sm: &StateMachineDef,
        scene: &HitScene<'_>,
        kind: PointerKind,
        p: P,
        events: &mut Vec<Event>,
        file_events: &[EventDef],
    ) {
        let winner = if kind == PointerKind::Leave {
            None
        } else {
            scene.hit_top(p, |id| self.interactive.contains(&id))
        };
        let mut fired = Fired::default();
        fired.start(events.len());
        for (l, hovered) in sm.listeners.iter().zip(&mut self.hovered) {
            let hit = winner.is_some_and(|w| l.nodes.contains(&w));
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
        fired.queue(events, file_events);
    }

    pub(crate) fn apply_key(
        &mut self,
        sm: &StateMachineDef,
        key_code: &str,
        down: bool,
        events: &mut Vec<Event>,
        file_events: &[EventDef],
    ) -> bool {
        if key_code.is_empty() {
            return false;
        }
        let mut fired = Fired::default();
        fired.start(events.len());
        let mut matched = false;
        for l in &sm.key_listeners {
            if l.down == down && !l.key_code.is_empty() && l.key_code == key_code {
                matched = true;
                for &a in &l.actions {
                    act(a, &mut self.values, &mut self.triggers, &mut fired);
                }
            }
        }
        fired.queue(events, file_events);
        matched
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
