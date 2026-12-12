//! Event queueing and the JSON drain encodings (plan Call 7, Contracts).

use std::fmt::Write;

use super::{Event, InputInfo, InputValue, MAX_EVENTS};
use crate::model::state_machine::EventDef;

/// Queues `File::events[i]` for each `i` in order, while fewer than
/// `MAX_EVENTS` wait; the rest are dropped.
pub(crate) fn queue(events: &mut Vec<Event>, defs: &[EventDef], fired: &[usize]) {
    for def in fired.iter().filter_map(|&i| defs.get(i)) {
        if events.len() >= MAX_EVENTS {
            return;
        }
        events.push(Event {
            name: def.name.clone(),
            payload: def.payload.clone(),
        });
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
