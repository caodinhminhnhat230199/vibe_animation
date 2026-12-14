//! State machine and events queries (`stateMachines`, `events`).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

#[path = "state_machine/edit.rs"]
mod edit;
#[path = "state_machine/link.rs"]
mod link;

use serde_json::{Value, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};
use vbie_format::{validate, write_json};

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn query(e: &mut Editor, q: &str) -> Value {
    e.query(&parse_query(q).unwrap()).unwrap()
}

fn apply(e: &mut Editor, cmds: Value) -> Vec<u32> {
    e.apply(&parse_commands(&cmds.to_string()).unwrap())
        .unwrap()
}

/// `a == b`, numbers within 1e-6.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

#[track_caller]
fn assert_same(got: &Value, want: &Value) {
    assert!(same(got, want), "got {got}\nwant {want}");
}

fn by_id(arr: &[Value], id: u64) -> &Value {
    arr.iter().find(|o| o["id"] == id).unwrap()
}

fn ok(e: &mut Editor, cmd: Value) -> Vec<u32> {
    let before = write_json(e.document());
    let created = e
        .apply(&parse_commands(&json!([cmd]).to_string()).unwrap())
        .unwrap();
    validate(&mut e.document().clone()).unwrap();
    assert!(e.undo().unwrap());
    assert_eq!(write_json(e.document()), before);
    assert!(e.redo().unwrap());
    created
}

fn err(e: &mut Editor, cmd: Value) -> EditError {
    let before = write_json(e.document());
    let r = e.apply(&parse_commands(&json!([cmd]).to_string()).unwrap());
    assert_eq!(write_json(e.document()), before);
    r.unwrap_err()
}

fn ids(e: &Editor) -> Vec<u32> {
    e.document().objects.iter().map(|o| o.id()).collect()
}

#[test]
fn state_machines_query_reports_the_button() {
    let mut e = open("button");
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let list = machines.as_array().unwrap();
    assert_eq!(list.len(), 1);
    let sm = &list[0];
    assert_eq!(sm["id"], 58);
    assert_eq!(sm["name"], "Button");

    assert_same(
        &sm["inputs"],
        &json!([
            { "id": 59, "type": "bool", "name": "hover", "value": false },
            { "id": 60, "type": "bool", "name": "pressed", "value": false },
            { "id": 61, "type": "trigger", "name": "success" }
        ]),
    );

    let layers = sm["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 1);
    let layer = &layers[0];
    assert_eq!(layer["id"], 62);
    assert_eq!(layer["name"], "Main");

    let states = layer["states"].as_array().unwrap();
    let summary: Vec<(u64, &str, f64, f64)> = states
        .iter()
        .map(|s| {
            (
                s["id"].as_u64().unwrap(),
                s["kind"].as_str().unwrap(),
                s["x"].as_f64().unwrap(),
                s["y"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (63, "entry", 80.0, 60.0),
            (64, "any", 240.0, 60.0),
            (65, "animation", 400.0, 60.0),
            (66, "animation", 560.0, 60.0),
            (67, "animation", 80.0, 160.0),
            (69, "animation", 240.0, 160.0),
        ]
    );

    let s65 = states.iter().find(|s| s["id"] == 65).unwrap();
    assert_eq!(s65["animationId"], 16);
    assert_same(&s65["speed"], &json!(1));
    assert_eq!(s65["events"], json!([]));

    let s67 = states.iter().find(|s| s["id"] == 67).unwrap();
    assert_eq!(
        s67["events"],
        json!([{"id": 68, "eventId": 14, "when": "enter"}])
    );

    let transitions = layer["transitions"].as_array().unwrap();
    let t_ids: Vec<u64> = transitions
        .iter()
        .map(|t| t["id"].as_u64().unwrap())
        .collect();
    assert_eq!(t_ids, vec![70, 71, 73, 75, 77, 80, 82, 84]);

    assert_same(
        by_id(transitions, 71),
        &json!({
            "id": 71,
            "from": 65,
            "to": 66,
            "duration": 0.1,
            "exitTime": 0,
            "interruptible": true,
            "interpolation": { "type": "cubic", "x1": 0.25, "y1": 0.1, "x2": 0.25, "y2": 1 },
            "conditions": [ { "id": 72, "type": "bool", "inputId": 59, "op": "equal" } ]
        }),
    );
    assert_same(
        by_id(transitions, 82),
        &json!({
            "id": 82,
            "from": 64,
            "to": 69,
            "duration": 0.15,
            "exitTime": 0,
            "interruptible": false,
            "interpolation": { "type": "linear" },
            "conditions": [ { "id": 83, "type": "trigger", "inputId": 61 } ]
        }),
    );
    assert_same(
        by_id(transitions, 84),
        &json!({
            "id": 84,
            "from": 69,
            "to": 65,
            "duration": 0.2,
            "exitTime": 1,
            "interruptible": true,
            "interpolation": { "type": "linear" },
            "conditions": []
        }),
    );
    assert_same(
        &by_id(transitions, 77)["conditions"],
        &json!([
            { "id": 78, "type": "bool", "inputId": 60, "op": "notEqual" },
            { "id": 79, "type": "bool", "inputId": 59, "op": "equal" }
        ]),
    );

    let listeners = sm["listeners"].as_array().unwrap();
    let l_ids: Vec<u64> = listeners
        .iter()
        .map(|l| l["id"].as_u64().unwrap())
        .collect();
    assert_eq!(l_ids, vec![85, 87, 90, 92]);
    assert_same(
        by_id(listeners, 87),
        &json!({
            "id": 87,
            "targetId": 2,
            "pointerEvent": "exit",
            "actions": [
                { "id": 88, "type": "setBool", "inputId": 59, "change": "setFalse" },
                { "id": 89, "type": "setBool", "inputId": 60, "change": "setFalse" }
            ]
        }),
    );
    assert_eq!(by_id(listeners, 85)["pointerEvent"], "enter");
}

#[test]
fn positions_prefer_stored_values() {
    let mut e = open("button");
    apply(
        &mut e,
        json!([
            { "op": "set", "id": 65, "key": "x", "value": 10 },
            { "op": "set", "id": 66, "key": "y", "value": 20 }
        ]),
    );
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let states = machines[0]["layers"][0]["states"].as_array().unwrap();
    let s65 = states.iter().find(|s| s["id"] == 65).unwrap();
    let s66 = states.iter().find(|s| s["id"] == 66).unwrap();
    assert_same(&json!([s65["x"], s65["y"]]), &json!([10, 60]));
    assert_same(&json!([s66["x"], s66["y"]]), &json!([560, 20]));
}

#[test]
fn number_and_blend_shapes() {
    let mut e = open("button");
    let created = apply(
        &mut e,
        json!([
            {
                "op": "create",
                "object": {
                    "type": "NumberInput",
                    "parentId": 58,
                    "props": { "name": "level", "value": 0.5 }
                }
            },
            {
                "op": "create",
                "object": {
                    "type": "BlendState1D",
                    "parentId": 62,
                    "props": { "inputId": 94, "x": 5, "y": 6 },
                    "children": [
                        {
                            "type": "BlendAnimation",
                            "props": { "animationId": 16, "value": 0 }
                        }
                    ]
                }
            },
            {
                "op": "create",
                "object": {
                    "type": "StateTransition",
                    "parentId": 65,
                    "props": { "targetId": 95, "duration": 0 },
                    "children": [
                        {
                            "type": "NumberCondition",
                            "props": { "inputId": 94, "op": "greater", "value": 0.25 }
                        }
                    ]
                }
            },
            {
                "op": "create",
                "object": {
                    "type": "Listener",
                    "parentId": 58,
                    "props": { "targetId": 6 },
                    "children": [
                        {
                            "type": "ListenerNumberChange",
                            "props": { "inputId": 94, "value": 1 }
                        },
                        {
                            "type": "ListenerTriggerChange",
                            "props": { "inputId": 61 }
                        },
                        {
                            "type": "ListenerFireEvent",
                            "props": { "eventId": 14 }
                        }
                    ]
                }
            },
            {
                "op": "create",
                "object": { "type": "ExitState", "parentId": 62 }
            }
        ]),
    );
    assert_eq!(created, vec![94, 95, 97, 99, 103]);

    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let sm = &machines[0];
    let inputs = sm["inputs"].as_array().unwrap();
    let i94 = inputs.iter().find(|i| i["id"] == 94).unwrap();
    assert_same(
        i94,
        &json!({ "id": 94, "type": "number", "name": "level", "value": 0.5 }),
    );

    let layer = &sm["layers"][0];
    let states = layer["states"].as_array().unwrap();
    let s95 = states.iter().find(|s| s["id"] == 95).unwrap();
    assert_same(
        s95,
        &json!({
            "id": 95,
            "kind": "blend1D",
            "x": 5,
            "y": 6,
            "inputId": 94,
            "blend": [{ "id": 96, "animationId": 16, "value": 0 }],
            "events": []
        }),
    );

    let s103 = states.iter().find(|s| s["id"] == 103).unwrap();
    assert_same(
        s103,
        &json!({ "id": 103, "kind": "exit", "x": 560, "y": 160 }),
    );

    let transitions = layer["transitions"].as_array().unwrap();
    let t97 = transitions.iter().find(|t| t["id"] == 97).unwrap();
    assert_same(
        &t97["conditions"],
        &json!([{ "id": 98, "type": "number", "inputId": 94, "op": "greater", "value": 0.25 }]),
    );

    let listeners = sm["listeners"].as_array().unwrap();
    let l99 = listeners.iter().find(|l| l["id"] == 99).unwrap();
    assert_same(
        l99,
        &json!({
            "id": 99,
            "targetId": 6,
            "pointerEvent": "down",
            "actions": [
                { "id": 100, "type": "setNumber", "inputId": 94, "value": 1 },
                { "id": 101, "type": "fireTrigger", "inputId": 61 },
                { "id": 102, "type": "fireEvent", "eventId": 14 }
            ]
        }),
    );
}

#[test]
fn events_query() {
    let mut e = open("button");
    assert_eq!(
        query(&mut e, r#"{"query":"events"}"#),
        json!([
            { "id": 14, "name": "press", "payload": "" },
            { "id": 15, "name": "success", "payload": "done" }
        ])
    );

    let mut empty = Editor::new();
    assert_eq!(query(&mut empty, r#"{"query":"events"}"#), json!([]));
    assert_eq!(query(&mut empty, r#"{"query":"stateMachines"}"#), json!([]));
}
