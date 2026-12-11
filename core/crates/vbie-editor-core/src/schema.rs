//! `command_schema` (P2c Call 15): the JSON Schema (2020-12) of `Command`, derived with
//! `schemars` so it tracks the serde attributes, and `Key` names from the registry.

use crate::Command;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vbie_schema::{PROPS, TYPES};

/// The schema of one command; `apply` takes an array of them. The string branch of `Key`
/// lists every registry type and property name, sorted.
pub fn command_schema() -> Value {
    let mut schema = schemars::schema_for!(Command).to_value();
    let types = TYPES.iter().map(|t| t.name);
    let names: BTreeSet<&str> = types.chain(PROPS.iter().map(|p| p.name)).collect();
    let branches = schema
        .pointer_mut("/$defs/Key/anyOf")
        .and_then(Value::as_array_mut);
    for b in branches.into_iter().flatten() {
        if b["type"] == "string" {
            b["enum"] = json!(names);
        }
    }
    schema
}
