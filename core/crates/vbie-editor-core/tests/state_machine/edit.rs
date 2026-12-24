//! Structure commands for state machines, layers, states, inputs, listeners, events,
//! and cascading deletes.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use super::{assert_same, by_id, err, ids, ok, open, query};
use serde_json::json;
use std::collections::HashSet;
use vbie_editor_core::Editor;
use vbie_format::Value;
use vbie_schema::props;

#[test]
fn add_state_machine_makes_a_ready_layer() {
    let mut e = Editor::new();
    assert_eq!(ok(&mut e, json!({"op": "addStateMachine"})), [2]);
    assert_same(
        &query(&mut e, r#"{"query":"stateMachines"}"#),
        &json!([{
            "id": 2,
            "name": "State Machine 1",
            "inputs": [],
            "layers": [{
                "id": 3,
                "name": "Layer 1",
                "states": [
                    { "id": 4, "kind": "entry", "x": 80, "y": 60 },
                    { "id": 5, "kind": "any", "x": 80, "y": 160 },
                    { "id": 6, "kind": "exit", "x": 560, "y": 60 }
                ],
                "transitions": []
            }],
            "listeners": []
        }]),
    );

    let added_layer = ok(&mut e, json!({"op": "addLayer", "stateMachineId": 2}));
    assert_eq!(added_layer, [7]);
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let layer2 = &machines[0]["layers"][1];
    assert_same(
        layer2,
        &json!({
            "id": 7,
            "name": "Layer 2",
            "states": [
                { "id": 8, "kind": "entry", "x": 80, "y": 60 },
                { "id": 9, "kind": "any", "x": 80, "y": 160 },
                { "id": 10, "kind": "exit", "x": 560, "y": 60 }
            ],
            "transitions": []
        }),
    );

    let not_sm = err(&mut e, json!({"op": "addLayer", "stateMachineId": 1}));
    assert_eq!(not_sm.code(), "notStateMachine");
    assert_eq!(not_sm.to_string(), "object 1 is not a state machine");

    let mut named = Editor::new();
    assert_eq!(
        ok(
            &mut named,
            json!({"op": "addStateMachine", "name": "Button"})
        ),
        [2]
    );
    assert_eq!(
        query(&mut named, r#"{"query":"stateMachines"}"#)[0]["name"],
        "Button"
    );
}

#[test]
fn add_state_kinds() {
    let mut e = open("button");
    assert_eq!(
        ok(&mut e, json!({"op": "addAnimation", "duration": 1})),
        [94]
    );
    assert_eq!(
        ok(
            &mut e,
            json!({"op": "addState", "layerId": 62, "kind": "animation", "x": 1, "y": 2, "animationId": 94})
        ),
        [95]
    );
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let s95 = by_id(machines[0]["layers"][0]["states"].as_array().unwrap(), 95);
    assert_same(
        s95,
        &json!({
            "id": 95,
            "kind": "animation",
            "x": 1,
            "y": 2,
            "animationId": 94,
            "speed": 1,
            "events": []
        }),
    );

    let missing_anim = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "animation", "x": 0, "y": 0}),
    );
    assert_eq!(missing_anim.code(), "badCommand");
    assert_eq!(
        missing_anim.to_string(),
        "bad command: animationId is required for animation states"
    );

    let bad_anim_on_exit = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "exit", "x": 0, "y": 0, "animationId": 16}),
    );
    assert_eq!(
        bad_anim_on_exit.to_string(),
        "bad command: animationId does not apply to exit states"
    );

    let missing_input = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "blend1D", "x": 0, "y": 0}),
    );
    assert_eq!(
        missing_input.to_string(),
        "bad command: inputId is required for blend1D states"
    );

    let extra_input = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "animation", "x": 0, "y": 0, "animationId": 94, "inputId": 59}),
    );
    assert_eq!(
        extra_input.to_string(),
        "bad command: inputId does not apply to animation states"
    );

    let dup_entry = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "entry", "x": 0, "y": 0}),
    );
    assert_eq!(
        dup_entry.to_string(),
        "bad command: the layer already has an entry state"
    );

    assert_eq!(
        ok(
            &mut e,
            json!({"op": "addState", "layerId": 62, "kind": "exit", "x": 10, "y": 20})
        ),
        [96]
    );
    let dup_exit = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "exit", "x": 10, "y": 20}),
    );
    assert_eq!(
        dup_exit.to_string(),
        "bad command: the layer already has an exit state"
    );

    let not_layer = err(
        &mut e,
        json!({"op": "addState", "layerId": 58, "kind": "exit", "x": 0, "y": 0}),
    );
    assert_eq!(
        not_layer.to_string(),
        "bad command: object 58 is not a state machine layer"
    );

    let not_anim = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "animation", "x": 0, "y": 0, "animationId": 2}),
    );
    assert_eq!(not_anim.code(), "notAnimation");

    let non_finite = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "animation", "x": 1e39, "y": 0, "animationId": 94}),
    );
    assert_eq!(non_finite.code(), "nonFinite");
    let non_finite_y = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "animation", "x": 0, "y": 1e39, "animationId": 94}),
    );
    assert_eq!(non_finite_y.code(), "nonFinite");

    let num_input = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number"}),
    )[0];
    let blend_id = ok(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "blend1D", "x": 3, "y": 4, "inputId": num_input}),
    )[0];
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let blend = by_id(
        machines[0]["layers"][0]["states"].as_array().unwrap(),
        u64::from(blend_id),
    );
    assert_same(
        blend,
        &json!({
            "id": blend_id,
            "kind": "blend1D",
            "x": 3,
            "y": 4,
            "inputId": num_input,
            "blend": [],
            "events": []
        }),
    );

    let wrong_input = err(
        &mut e,
        json!({"op": "addState", "layerId": 62, "kind": "blend1D", "x": 0, "y": 0, "inputId": 59}),
    );
    assert_eq!(
        wrong_input.to_string(),
        "bad command: input 59 is not a number input of this state machine"
    );
}

#[test]
fn add_inputs_and_events() {
    let mut e = open("button");
    let b = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "bool"}),
    )[0];
    let n = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number", "value": 2.5}),
    )[0];
    let t = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "trigger"}),
    )[0];

    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let inputs = machines[0]["inputs"].as_array().unwrap();
    assert_same(
        by_id(inputs, u64::from(b)),
        &json!({ "id": b, "type": "bool", "name": "Bool 1", "value": false }),
    );
    assert!(
        e.document()
            .objects
            .iter()
            .find(|o| o.id() == b)
            .unwrap()
            .get(props::BOOL_VALUE)
            .is_none()
    );
    assert_same(
        by_id(inputs, u64::from(n)),
        &json!({ "id": n, "type": "number", "name": "Number 1", "value": 2.5 }),
    );
    assert_same(
        by_id(inputs, u64::from(t)),
        &json!({ "id": t, "type": "trigger", "name": "Trigger 1" }),
    );

    let trig_val = err(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "trigger", "value": 1}),
    );
    assert_eq!(
        trig_val.to_string(),
        "bad command: a trigger input takes no value"
    );

    let bad_bool = err(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "bool", "value": 3}),
    );
    assert_eq!(bad_bool.code(), "wrongKind");

    let bad_num = err(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number", "value": 1e39}),
    );
    assert_eq!(bad_num.code(), "nonFinite");
    let bad_num_kind = err(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number", "value": "bad"}),
    );
    assert_eq!(bad_num_kind.code(), "wrongKind");
    let default_num = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number"}),
    )[0];
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    assert_same(
        by_id(
            machines[0]["inputs"].as_array().unwrap(),
            u64::from(default_num),
        ),
        &json!({ "id": default_num, "type": "number", "name": "Number 2", "value": 0 }),
    );

    let ev1 = ok(&mut e, json!({"op": "addEvent"}))[0];
    let ev2 = ok(
        &mut e,
        json!({"op": "addEvent", "name": "tap", "payload": "x"}),
    )[0];
    assert_eq!(
        query(&mut e, r#"{"query":"events"}"#),
        json!([
            { "id": 14, "name": "press", "payload": "" },
            { "id": 15, "name": "success", "payload": "done" },
            { "id": ev1, "name": "Event 1", "payload": "" },
            { "id": ev2, "name": "tap", "payload": "x" }
        ])
    );
}

#[test]
fn add_listener_and_actions() {
    let mut e = open("button");
    let created = ok(
        &mut e,
        json!({
            "op": "addListener",
            "stateMachineId": 58,
            "targetId": 6,
            "pointerEvent": "up",
            "actions": [
                { "type": "setBool", "inputId": 60, "change": "toggle" },
                { "type": "fireEvent", "eventId": 15 }
            ]
        }),
    );
    assert_eq!(created, [94]);

    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let l94 = by_id(machines[0]["listeners"].as_array().unwrap(), 94);
    assert_same(
        l94,
        &json!({
            "id": 94,
            "targetId": 6,
            "pointerEvent": "up",
            "actions": [
                { "id": 95, "type": "setBool", "inputId": 60, "change": "toggle" },
                { "id": 96, "type": "fireEvent", "eventId": 15 }
            ]
        }),
    );

    let wrong_num = err(
        &mut e,
        json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "setNumber", "inputId": 59, "value": 1}}),
    );
    assert_eq!(
        wrong_num.to_string(),
        "bad command: input 59 is not a number input of this state machine"
    );

    assert_eq!(
        ok(
            &mut e,
            json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "fireTrigger", "inputId": 61}})
        ),
        [97]
    );
    let num_id = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number"}),
    )[0];
    assert_eq!(
        ok(
            &mut e,
            json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "setNumber", "inputId": num_id, "value": 1.5}})
        ),
        [99]
    );
    assert_eq!(
        err(
            &mut e,
            json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "setNumber", "inputId": num_id, "value": 1e39}})
        )
        .code(),
        "nonFinite"
    );
    assert_eq!(
        err(
            &mut e,
            json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "setBool", "inputId": num_id}})
        )
        .to_string(),
        format!("bad command: input {num_id} is not a bool input of this state machine")
    );
    assert_eq!(
        err(
            &mut e,
            json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "fireTrigger", "inputId": 59}})
        )
        .to_string(),
        "bad command: input 59 is not a trigger input of this state machine"
    );

    let bad_target = err(
        &mut e,
        json!({"op": "addListener", "stateMachineId": 58, "targetId": 13}),
    );
    assert_eq!(
        bad_target.to_string(),
        "bad command: object 13 is not a Shape, Group, Image or Text of the active artboard"
    );

    let not_listener = err(
        &mut e,
        json!({"op": "addListenerAction", "listenerId": 58, "action": {"type": "fireEvent", "eventId": 14}}),
    );
    assert_eq!(
        not_listener.to_string(),
        "bad command: object 58 is not a listener"
    );

    let not_event = err(
        &mut e,
        json!({"op": "addListenerAction", "listenerId": 94, "action": {"type": "fireEvent", "eventId": 2}}),
    );
    assert_eq!(
        not_event.to_string(),
        "bad command: object 2 is not an event"
    );

    let bad_pe = err(
        &mut e,
        json!({"op": "addListener", "stateMachineId": 58, "targetId": 6, "pointerEvent": "hover"}),
    );
    assert_eq!(bad_pe.code(), "wrongKind");
}

fn check_delete(id: u32) -> Editor {
    let mut e = open("button");
    ok(&mut e, json!({"op": "delete", "id": id}));
    let live: HashSet<u32> = ids(&e).into_iter().collect();
    for o in &e.document().objects {
        for p in &o.properties {
            if p.key != props::ID
                && let Value::Id(target) = p.value
            {
                assert!(
                    live.contains(&target),
                    "dangling reference on {} -> {target} after deleting {id}",
                    o.id()
                );
            }
        }
    }
    e
}

#[test]
fn deletes_cascade_cleanly() {
    let e66 = ids(&check_delete(66));
    for gone in [66, 71, 72, 73, 74, 75, 76, 77, 78, 79] {
        assert!(!e66.contains(&gone), "{gone} should be gone");
    }
    for kept in [70, 80, 82, 84] {
        assert!(e66.contains(&kept), "{kept} should remain");
    }

    let mut e59 = check_delete(59);
    let remaining59 = ids(&e59);
    for gone in [59, 72, 74, 79, 81, 86, 88] {
        assert!(!remaining59.contains(&gone), "{gone} should be gone");
    }
    let machines = query(&mut e59, r#"{"query":"stateMachines"}"#);
    let t71 = by_id(
        machines[0]["layers"][0]["transitions"].as_array().unwrap(),
        71,
    );
    assert_eq!(t71["conditions"], json!([]));

    let e14 = ids(&check_delete(14));
    assert!(!e14.contains(&68));
    let e15 = ids(&check_delete(15));
    assert!(!e15.contains(&56));

    let e16 = ids(&check_delete(16));
    for gone in [16, 65, 70, 71, 73, 80, 84] {
        assert!(!e16.contains(&gone), "{gone} should be gone");
    }

    let e2 = ids(&check_delete(2));
    for gone in [2, 85, 86, 87, 88, 89, 90, 91, 92, 93] {
        assert!(!e2.contains(&gone), "{gone} should be gone");
    }

    let e62 = ids(&check_delete(62));
    for gone in [62, 63, 64, 65, 66, 67, 69, 70, 71, 73, 75, 77, 80, 82, 84] {
        assert!(!e62.contains(&gone), "{gone} should be gone");
    }

    let e58 = ids(&check_delete(58));
    for gone in 58..=93 {
        assert!(!e58.contains(&gone), "{gone} should be gone");
    }
}

#[test]
fn keyed_passes_machine_commands_through() {
    let mut e = open("bounce");
    assert_eq!(
        ok(
            &mut e,
            json!({
                "op": "keyed",
                "animationId": 6,
                "time": 0.5,
                "commands": [{"op": "addStateMachine"}]
            })
        ),
        [14]
    );
    let anims = query(&mut e, r#"{"query":"animations"}"#);
    let kp_count = anims[0]["properties"].as_array().unwrap().len();
    assert_eq!(kp_count, 2);

    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let entry_id = machines[0]["layers"][0]["states"][0]["id"]
        .as_u64()
        .unwrap();
    ok(
        &mut e,
        json!({
            "op": "keyed",
            "animationId": 6,
            "time": 0.5,
            "commands": [{"op": "set", "id": entry_id, "key": "x", "value": 300}]
        }),
    );
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    assert_same(&machines[0]["layers"][0]["states"][0]["x"], &json!(300));
    let anims = query(&mut e, r#"{"query":"animations"}"#);
    assert_eq!(anims[0]["properties"].as_array().unwrap().len(), kp_count);
}
