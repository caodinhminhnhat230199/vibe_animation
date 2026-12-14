//! Transitions, conditions, event keys and widened keyframe commands.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use super::{assert_same, by_id, err, ids, ok, open, query};
use serde_json::json;
use vbie_editor_core::parse_commands;
use vbie_schema::props;

#[test]
fn add_transition_rules() {
    let mut e = open("button");
    assert_eq!(
        ok(
            &mut e,
            json!({"op": "addTransition", "fromId": 65, "toId": 67})
        ),
        [94]
    );
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let transitions = machines[0]["layers"][0]["transitions"].as_array().unwrap();
    assert_same(
        by_id(transitions, 94),
        &json!({
            "id": 94,
            "from": 65,
            "to": 67,
            "duration": 0,
            "exitTime": 0,
            "interruptible": false,
            "interpolation": { "type": "linear" },
            "conditions": []
        }),
    );
    let raw94 = e.document().objects.iter().find(|o| o.id() == 94).unwrap();
    assert!(raw94.get(props::EXIT_TIME).is_none());
    assert!(raw94.get(props::INTERRUPTIBLE).is_none());

    let t95 = ok(
        &mut e,
        json!({
            "op": "addTransition",
            "fromId": 65,
            "toId": 65,
            "duration": 0.3,
            "exitTime": 0.5,
            "interruptible": true
        }),
    )[0];
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let transitions = machines[0]["layers"][0]["transitions"].as_array().unwrap();
    assert_same(
        by_id(transitions, u64::from(t95)),
        &json!({
            "id": t95,
            "from": 65,
            "to": 65,
            "duration": 0.3,
            "exitTime": 0.5,
            "interruptible": true,
            "interpolation": { "type": "linear" },
            "conditions": []
        }),
    );

    let bad_from = err(
        &mut e,
        json!({"op": "addTransition", "fromId": 59, "toId": 65}),
    );
    assert_eq!(
        bad_from.to_string(),
        "bad command: object 59 cannot start a transition"
    );

    for bad_to in [63u32, 64u32] {
        let out = err(
            &mut e,
            json!({"op": "addTransition", "fromId": 65, "toId": bad_to}),
        );
        assert_eq!(
            out.to_string(),
            "bad command: a transition must end at an animation, blend or exit state of the same layer"
        );
    }

    let other_layer = ok(&mut e, json!({"op": "addLayer", "stateMachineId": 58}))[0];
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let layer2 = by_id(
        machines[0]["layers"].as_array().unwrap(),
        u64::from(other_layer),
    );
    let other_exit = layer2["states"][2]["id"].as_u64().unwrap();
    let cross_layer = err(
        &mut e,
        json!({"op": "addTransition", "fromId": 65, "toId": other_exit}),
    );
    assert_eq!(
        cross_layer.to_string(),
        "bad command: a transition must end at an animation, blend or exit state of the same layer"
    );

    let neg_dur = err(
        &mut e,
        json!({"op": "addTransition", "fromId": 65, "toId": 67, "duration": -1}),
    );
    assert_eq!(
        neg_dur.to_string(),
        "bad command: duration must not be negative"
    );

    let neg_exit = err(
        &mut e,
        json!({"op": "addTransition", "fromId": 65, "toId": 67, "exitTime": -0.5}),
    );
    assert_eq!(
        neg_exit.to_string(),
        "bad command: exitTime must not be negative"
    );

    let inf_dur = err(
        &mut e,
        json!({"op": "addTransition", "fromId": 65, "toId": 67, "duration": 1e39}),
    );
    assert_eq!(inf_dur.code(), "nonFinite");

    let inf_exit = err(
        &mut e,
        json!({"op": "addTransition", "fromId": 65, "toId": 67, "exitTime": 1e39}),
    );
    assert_eq!(inf_exit.code(), "nonFinite");
}

#[test]
fn add_condition_by_input_kind() {
    let mut e = open("button");
    let c_bool = ok(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 59}),
    )[0];
    let c_neq = ok(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 59, "operator": "notEqual"}),
    )[0];
    let c_trig = ok(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 61}),
    )[0];
    let n = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": 58, "kind": "number"}),
    )[0];
    let c_num = ok(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": n, "operator": "greaterOrEqual", "value": 2}),
    )[0];
    let c_num_def = ok(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": n}),
    )[0];

    let raw_bool = e
        .document()
        .objects
        .iter()
        .find(|o| o.id() == c_bool)
        .unwrap();
    assert!(raw_bool.get(props::OP).is_none());

    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let t70 = by_id(
        machines[0]["layers"][0]["transitions"].as_array().unwrap(),
        70,
    );
    assert_same(
        &t70["conditions"],
        &json!([
            { "id": c_bool, "type": "bool", "inputId": 59, "op": "equal" },
            { "id": c_neq, "type": "bool", "inputId": 59, "op": "notEqual" },
            { "id": c_trig, "type": "trigger", "inputId": 61 },
            { "id": c_num, "type": "number", "inputId": n, "op": "greaterOrEqual", "value": 2 },
            { "id": c_num_def, "type": "number", "inputId": n, "op": "equal", "value": 0 }
        ]),
    );

    let not_tr = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 65, "inputId": 59}),
    );
    assert_eq!(
        not_tr.to_string(),
        "bad command: object 65 is not a transition"
    );

    let trig_op = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 61, "operator": "equal"}),
    );
    assert_eq!(
        trig_op.to_string(),
        "bad command: a trigger condition takes no operator or value"
    );

    let trig_val = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 61, "value": 1}),
    );
    assert_eq!(
        trig_val.to_string(),
        "bad command: a trigger condition takes no operator or value"
    );

    let bool_val = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 59, "value": 1}),
    );
    assert_eq!(
        bool_val.to_string(),
        "bad command: a bool condition takes no value"
    );

    let num_inf = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": n, "value": 1e39}),
    );
    assert_eq!(num_inf.code(), "nonFinite");

    let sm2 = ok(&mut e, json!({"op": "addStateMachine"}))[0];
    let other_in = ok(
        &mut e,
        json!({"op": "addInput", "stateMachineId": sm2, "kind": "bool"}),
    )[0];
    let wrong_sm = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": other_in}),
    );
    assert_eq!(
        wrong_sm.to_string(),
        format!("bad command: input {other_in} is not an input of this state machine")
    );

    let bad_op = err(
        &mut e,
        json!({"op": "addCondition", "transitionId": 70, "inputId": 59, "operator": "is"}),
    );
    assert_eq!(bad_op.code(), "wrongKind");
}

#[test]
fn event_keys() {
    let mut e = open("button");
    assert_eq!(
        ok(
            &mut e,
            json!({"op": "addEventKey", "animationId": 19, "eventId": 14, "time": 0.2})
        ),
        [94]
    );
    let anims = query(&mut e, r#"{"query":"animations"}"#);
    let a19 = by_id(anims.as_array().unwrap(), 19);
    assert_same(
        &a19["events"],
        &json!([
            { "id": 94, "eventId": 14, "time": 0.2 },
            { "id": 56, "eventId": 15, "time": 0.4 }
        ]),
    );

    let rev = e.revision();
    let reused = e
        .apply(
            &parse_commands(
                &json!([{"op": "addEventKey", "animationId": 19, "eventId": 14, "time": 0.20005}])
                    .to_string(),
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(reused, [94]);
    assert_eq!(e.revision(), rev);
    // Undo removes 94 directly, confirming no extra undo step was pushed.
    assert!(e.undo().unwrap());
    assert!(!ids(&e).contains(&94));

    let outside = err(
        &mut e,
        json!({"op": "addEventKey", "animationId": 19, "eventId": 14, "time": 0.6}),
    );
    assert_eq!(
        outside.to_string(),
        "bad command: keyframe time is outside the animation"
    );

    let bad_ev = err(
        &mut e,
        json!({"op": "addEventKey", "animationId": 19, "eventId": 2, "time": 0.1}),
    );
    assert_eq!(bad_ev.to_string(), "bad command: object 2 is not an event");

    let not_anim = err(
        &mut e,
        json!({"op": "addEventKey", "animationId": 62, "eventId": 14, "time": 0.1}),
    );
    assert_eq!(not_anim.code(), "notAnimation");
}

#[test]
fn widened_keyframe_commands() {
    let mut e = open("button");
    ok(
        &mut e,
        json!({"op": "moveKeyframe", "ids": [56], "delta": 0.5}),
    );
    let anims = query(&mut e, r#"{"query":"animations"}"#);
    let a19 = by_id(anims.as_array().unwrap(), 19);
    assert_same(&a19["events"][0]["time"], &json!(0.5));

    // Moving two EventKeys to the same time keeps both.
    let ek2 = ok(
        &mut e,
        json!({"op": "addEventKey", "animationId": 19, "eventId": 14, "time": 0.1}),
    )[0];
    ok(
        &mut e,
        json!({"op": "moveKeyframe", "ids": [ek2], "delta": 0.4}),
    );
    assert!(ids(&e).contains(&56));
    assert!(ids(&e).contains(&ek2));

    ok(
        &mut e,
        json!({"op": "moveKeyframe", "ids": [56, 53], "delta": -1}),
    );
    let anims = query(&mut e, r#"{"query":"animations"}"#);
    let a19 = by_id(anims.as_array().unwrap(), 19);
    assert_same(
        &by_id(a19["events"].as_array().unwrap(), 56)["time"],
        &json!(0),
    );
    let p52 = by_id(a19["properties"].as_array().unwrap(), 52);
    assert_same(
        &by_id(p52["keyframes"].as_array().unwrap(), 53)["time"],
        &json!(0),
    );

    let props_before = a19["properties"].clone();
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [56]}));
    assert!(!ids(&e).contains(&56));
    let anims = query(&mut e, r#"{"query":"animations"}"#);
    let a19 = by_id(anims.as_array().unwrap(), 19);
    assert_eq!(a19["properties"], props_before);

    // Deleting the sole EventKey on an Animation leaves the Animation intact.
    let anim2 = ok(&mut e, json!({"op": "addAnimation", "duration": 1}))[0];
    let sole_ek = ok(
        &mut e,
        json!({"op": "addEventKey", "animationId": anim2, "eventId": 14, "time": 0.5}),
    )[0];
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [sole_ek]}));
    assert!(ids(&e).contains(&anim2));
    assert!(!ids(&e).contains(&sole_ek));

    let cubic = json!({"type": "cubic", "x1": 0.42, "y1": 0, "x2": 0.58, "y2": 1});
    ok(
        &mut e,
        json!({"op": "setInterpolation", "ids": [70], "interpolation": cubic}),
    );
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let t70 = by_id(
        machines[0]["layers"][0]["transitions"].as_array().unwrap(),
        70,
    );
    assert_same(&t70["interpolation"], &cubic);

    ok(
        &mut e,
        json!({"op": "setInterpolation", "ids": [71], "interpolation": {"type": "linear"}}),
    );
    let machines = query(&mut e, r#"{"query":"stateMachines"}"#);
    let t71 = by_id(
        machines[0]["layers"][0]["transitions"].as_array().unwrap(),
        71,
    );
    assert_eq!(t71["interpolation"], json!({"type": "linear"}));
    assert!(ids(&e).contains(&57)); // 73 still uses 57
    ok(
        &mut e,
        json!({"op": "setInterpolation", "ids": [73], "interpolation": {"type": "linear"}}),
    );
    assert!(!ids(&e).contains(&57));

    assert_eq!(
        err(
            &mut e,
            json!({"op": "moveKeyframe", "ids": [65], "delta": 0.1})
        )
        .code(),
        "notKeyframe"
    );
    assert_eq!(
        err(
            &mut e,
            json!({"op": "setInterpolation", "ids": [ek2], "interpolation": {"type": "linear"}})
        )
        .code(),
        "notKeyframe"
    );
}
