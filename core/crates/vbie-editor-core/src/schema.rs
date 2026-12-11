//! `command_schema` (P2c Call 15): the JSON Schema (2020-12) of `Command`, derived with
//! `schemars` so it tracks the serde attributes, and `Key` names from the registry.

use crate::Command;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vbie_schema::{PROPS, TYPES, prop_by_name};

/// The schema of one command; `apply` takes an array of them. The string branch of `Key`
/// lists every registry type and property name, sorted, and the elastic interpolation's
/// `easing` lists the registry's easings.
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
    let easings = prop_by_name("easing").map_or(&[][..], |d| d.enum_values);
    let mut easings: Vec<Value> = easings.iter().map(|e| json!(e.name)).collect();
    easings.push(Value::Null); // optional: the registry default
    let variants = schema.pointer_mut("/$defs/Interpolation/oneOf");
    for v in variants.and_then(Value::as_array_mut).into_iter().flatten() {
        if v["properties"]["type"]["const"] == "elastic" {
            v["properties"]["easing"]["enum"] = json!(easings);
        }
    }
    schema
}
