//! Event queueing and the JSON drain encodings (plan Call 7, Contracts).

use std::fmt::Write;

use super::{Event, InputInfo, InputValue, MAX_EVENTS};
use crate::model::state_machine::EventDef;

/// `File::events` indices fired during one step, in order, at most the room
/// the queue had when the step started (`MAX_EVENTS`); the rest are dropped.
/// Reused between steps.
#[derive(Default)]
pub(crate) struct Fired {
    pub list: Vec<usize>,
    room: usize,
}

impl Fired {
    /// Starts a step with `queued` events already waiting.
    pub fn start(&mut self, queued: usize) {
        self.list.clear();
        if self.list.capacity() > 4 * MAX_EVENTS {
            self.list.shrink_to(MAX_EVENTS);
        }
        self.room = MAX_EVENTS.saturating_sub(queued);
    }

    /// How many more indices fit.
    pub fn left(&self) -> usize {
        self.room.saturating_sub(self.list.len())
    }

    pub fn extend(&mut self, fired: impl IntoIterator<Item = usize>) {
        let n = self.left();
        self.list.extend(fired.into_iter().take(n));
    }

    /// Queues `defs[i]` for each fired `i` and clears the list.
    pub fn queue(&mut self, events: &mut Vec<Event>, defs: &[EventDef]) {
        for def in self.list.drain(..).filter_map(|i| defs.get(i)) {
            events.push(Event {
                name: def.name.clone(),
                payload: def.payload.clone(),
            });
        }
    }
}

/// `[{"name":…,"payload":…},…]`, compact.
pub fn events_json(events: &[Event]) -> String {
    let mut out = String::from("[");
    for (i, e) in events.iter().enumerate() {
        out += if i == 0 { "{\"name\":" } else { ",{\"name\":" };
        string(&mut out, &e.name);
        out += ",\"payload\":";
        string(&mut out, &e.payload);
        out += "}";
    }
    out + "]"
}

/// `[{"name":…,"type":"bool"|"number"|"trigger"[,"value":…]},…]`, compact;
/// numbers in `f32` `Display` form.
pub fn inputs_json(inputs: &[InputInfo]) -> String {
    let mut out = String::from("[");
    for (i, input) in inputs.iter().enumerate() {
        out += if i == 0 { "{\"name\":" } else { ",{\"name\":" };
        string(&mut out, &input.name);
        // Writing to a String cannot fail.
        let _ = match input.value {
            InputValue::Bool(v) => write!(out, ",\"type\":\"bool\",\"value\":{v}}}"),
            InputValue::Number(v) => write!(out, ",\"type\":\"number\",\"value\":{v}}}"),
            InputValue::Trigger => write!(out, ",\"type\":\"trigger\"}}"),
        };
    }
    out + "]"
}

/// A JSON string: `"` `\` `\n` `\r` `\t` escaped, other chars below U+0020
/// as `\u00xx`, the rest verbatim.
fn string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod tests;
