#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value as Json, json};
use vbie_editor_core::tools::{ToolResult, call_tool};
use vbie_editor_core::{Command, Editor, parse_commands};

fn validate(editor: &mut Editor) -> Json {
    match call_tool(editor, "validate", &json!({}), &[]).expect("validate succeeds") {
        ToolResult::Json(v) => v,
        _ => panic!("expected JSON"),
    }
}

fn apply(editor: &mut Editor, cmds: Json) {
    let parsed: Vec<Command> = parse_commands(&cmds.to_string()).expect("parse commands");
    editor.apply(&parsed).expect("apply commands");
}

fn setup_shape_and_anim(loop_mode: &str, duration: f32) -> Editor {
    let mut editor = Editor::new();
    apply(
        &mut editor,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 10, "parentId": 1, "props": { "name": "Box" } } },
            { "op": "addAnimation", "name": "Move", "duration": duration, "loop": loop_mode }
        ]),
    );
    editor
}

fn anim_id(editor: &Editor) -> u32 {
    editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == vbie_schema::types::ANIMATION)
        .expect("animation")
        .id()
}

fn warnings_of<'a>(report: &'a Json, kind: &str) -> Vec<&'a Json> {
    report["motion"]["warnings"]
        .as_array()
        .expect("motion.warnings array")
        .iter()
        .filter(|w| w["kind"] == kind)
        .collect()
}

#[test]
fn linear_warning_triggers_above_half_linear_and_stays_quiet_for_cubic() {
    let mut bad = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&bad);
    // 2 linear segments out of 2 (100% > 50%).
    apply(
        &mut bad,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0 },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.5, "value": 50.0 },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 100.0 }
        ]),
    );
    let r = validate(&mut bad);
    assert_eq!(r["valid"], true);
    let ws = warnings_of(&r, "linear");
    assert_eq!(ws.len(), 1);
    assert_eq!(ws[0]["object"], "Box");
    assert_eq!(ws[0]["property"], "x");
    assert!(ws[0]["fix"].as_str().is_some_and(|s| !s.is_empty()));

    let mut good = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&good);
    let cubic = json!({ "type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 });
    apply(
        &mut good,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.5, "value": 50.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 100.0, "interpolation": cubic }
        ]),
    );
    assert!(warnings_of(&validate(&mut good), "linear").is_empty());
}

#[test]
fn abrupt_warning_catches_fast_sign_flip_and_speed_spike() {
    let cubic = json!({ "type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 });
    // Case 1: sign flip within < 80 ms segment.
    let mut flip = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&flip);
    apply(
        &mut flip,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.05, "value": 20.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.2, "value": 0.0, "interpolation": cubic }
        ]),
    );
    assert_eq!(warnings_of(&validate(&mut flip), "abrupt").len(), 1);

    // Case 2: >4x speed change between neighboring segments.
    let mut spike = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&spike);
    apply(
        &mut spike,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.5, "value": 10.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 100.0, "interpolation": cubic }
        ]),
    );
    assert_eq!(warnings_of(&validate(&mut spike), "abrupt").len(), 1);

    // Smooth reversal over 250 ms each with matching speeds stays quiet.
    let mut smooth = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&smooth);
    apply(
        &mut smooth,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.25, "value": 40.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.5, "value": 0.0, "interpolation": cubic }
        ]),
    );
    assert!(warnings_of(&validate(&mut smooth), "abrupt").is_empty());
}

#[test]
fn loop_seam_warning_only_fires_on_mismatched_looping_animations() {
    let cubic = json!({ "type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 });
    let mut bad = setup_shape_and_anim("loop", 1.0);
    let a = anim_id(&bad);
    apply(
        &mut bad,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.5, "value": 100.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 10.0, "interpolation": cubic }
        ]),
    );
    assert_eq!(warnings_of(&validate(&mut bad), "loopSeam").len(), 1);

    // Same mismatch on oneShot is allowed.
    let mut one_shot = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&one_shot);
    apply(
        &mut one_shot,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 100.0, "interpolation": cubic }
        ]),
    );
    assert!(warnings_of(&validate(&mut one_shot), "loopSeam").is_empty());

    // Matched start and end on loop stays quiet.
    let mut good = setup_shape_and_anim("loop", 1.0);
    let a = anim_id(&good);
    apply(
        &mut good,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.5, "value": 100.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 1.5, "interpolation": cubic }
        ]),
    );
    assert!(warnings_of(&validate(&mut good), "loopSeam").is_empty());
}

#[test]
fn loop_seam_lets_hold_keys_cut_by_one_step_but_not_snap_back() {
    let seams = |values: &[f32]| {
        let mut editor = setup_shape_and_anim("loop", 1.0);
        let a = anim_id(&editor);
        let keys: Vec<Json> = values
            .iter()
            .enumerate()
            .map(|(i, value)| {
                json!({ "op": "setKeyframe", "animationId": a, "id": 10, "key": "x",
                    "time": i as f32 * 0.2, "value": value, "interpolation": { "type": "hold" } })
            })
            .collect();
        apply(&mut editor, Json::Array(keys));
        warnings_of(&validate(&mut editor), "loopSeam").len()
    };
    assert_eq!(seams(&[0.0, 100.0]), 0, "two drawings flip");
    assert_eq!(
        seams(&[0.0, 20.0, 40.0, 60.0]),
        1,
        "a slide on twos snaps back"
    );
}

#[test]
fn tiny_warning_checks_pixels_and_degrees_but_ignores_unitless_ratios() {
    let cubic = json!({ "type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 });
    let mut bad = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&bad);
    apply(
        &mut bad,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 1.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "rotation", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "rotation", "time": 1.0, "value": 0.02, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "opacity", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "opacity", "time": 1.0, "value": 1.0, "interpolation": cubic }
        ]),
    );
    let report = validate(&mut bad);
    let ws = warnings_of(&report, "tiny");
    let mut props: Vec<_> = ws.iter().map(|w| w["property"].as_str().unwrap()).collect();
    props.sort_unstable();
    assert_eq!(props, vec!["rotation", "x"]);

    let mut good = setup_shape_and_anim("oneShot", 1.0);
    let a = anim_id(&good);
    apply(
        &mut good,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "x", "time": 1.0, "value": 10.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "rotation", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "rotation", "time": 1.0, "value": 0.2, "interpolation": cubic }
        ]),
    );
    assert!(warnings_of(&validate(&mut good), "tiny").is_empty());
}

#[test]
fn no_secondary_warning_fires_when_rig_children_never_follow() {
    let cubic = json!({ "type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 });
    let mut bad = Editor::new();
    apply(
        &mut bad,
        json!([
            { "op": "create", "object": { "type": "Bone", "id": 10, "parentId": 1, "props": { "name": "Root" } } },
            { "op": "create", "object": { "type": "Bone", "id": 11, "parentId": 10, "props": { "name": "Mid" } } },
            { "op": "create", "object": { "type": "Bone", "id": 12, "parentId": 11, "props": { "name": "Tip" } } },
            { "op": "addAnimation", "name": "Wag", "duration": 1.0, "loop": "oneShot" }
        ]),
    );
    let a = anim_id(&bad);
    apply(
        &mut bad,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "rotation", "time": 0.0, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 10, "key": "rotation", "time": 0.5, "value": 0.4, "interpolation": cubic }
        ]),
    );
    assert_eq!(warnings_of(&validate(&mut bad), "noSecondary").len(), 1);

    // Adding delayed child motion clears noSecondary.
    apply(
        &mut bad,
        json!([
            { "op": "setKeyframe", "animationId": a, "id": 11, "key": "rotation", "time": 0.08, "value": 0.0, "interpolation": cubic },
            { "op": "setKeyframe", "animationId": a, "id": 11, "key": "rotation", "time": 0.62, "value": 0.35, "interpolation": cubic }
        ]),
    );
    assert!(warnings_of(&validate(&mut bad), "noSecondary").is_empty());
}

#[test]
fn motion_lint_caps_warnings_at_32_and_keeps_valid_true() {
    let mut editor = Editor::new();
    let mut cmds =
        vec![json!({ "op": "addAnimation", "name": "Many", "duration": 1.0, "loop": "loop" })];
    for id in 10..50u32 {
        cmds.push(json!({ "op": "create", "object": { "type": "Shape", "id": id, "parentId": 1, "props": { "name": format!("S{id}") } } }));
    }
    apply(&mut editor, Json::Array(cmds));
    let a = anim_id(&editor);
    let mut keys = Vec::new();
    for id in 10..50u32 {
        keys.push(json!({ "op": "setKeyframe", "animationId": a, "id": id, "key": "x", "time": 0.0, "value": 0.0 }));
        keys.push(json!({ "op": "setKeyframe", "animationId": a, "id": id, "key": "x", "time": 1.0, "value": 1.0 }));
    }
    apply(&mut editor, Json::Array(keys));
    let r = validate(&mut editor);
    assert_eq!(r["valid"], true);
    let ws = r["motion"]["warnings"].as_array().expect("warnings array");
    assert_eq!(ws.len(), 32);
    assert!(r["motion"]["totalWarnings"].as_u64().unwrap() > 32);
}

/// An Intro state (2.4 s) that moves on to a second state through one transition with `exit_time`.
fn machine_with_exit(loop_mode: &str, exit_time: f32) -> Editor {
    let mut editor = setup_shape_and_anim(loop_mode, 2.4);
    let a = anim_id(&editor);
    apply(
        &mut editor,
        json!([{ "op": "addStateMachine", "name": "Main" }]),
    );
    let layer = editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == vbie_schema::types::STATE_MACHINE_LAYER)
        .expect("layer")
        .id();
    let state = json!({ "op": "addState", "layerId": layer, "kind": "animation", "x": 0, "y": 0, "animationId": a });
    apply(&mut editor, json!([state, state]));
    let states: Vec<u32> = editor
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == vbie_schema::types::ANIMATION_STATE)
        .map(vbie_format::Object::id)
        .collect();
    apply(
        &mut editor,
        json!([{ "op": "addTransition", "fromId": states[0], "toId": states[1], "exitTime": exit_time }]),
    );
    editor
}

#[test]
fn exit_time_in_seconds_warns_on_a_one_shot_and_stays_quiet_for_fractions_and_loops() {
    // 2.4 meant as seconds waits 2.4 x 2.4 s and freezes on the last pose.
    let mut bad = machine_with_exit("oneShot", 2.4);
    let transition = bad
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == vbie_schema::types::STATE_TRANSITION)
        .expect("transition")
        .id();
    let r = validate(&mut bad);
    assert_eq!(r["valid"], true);
    assert_eq!(r["motion"]["totalWarnings"], 1);
    let ws = warnings_of(&r, "exitTime");
    assert_eq!(ws.len(), 1);
    assert_eq!(ws[0]["objectId"], transition);
    assert_eq!(ws[0]["animation"], "Move");
    assert_eq!(ws[0]["property"], "exitTime");
    assert_eq!(
        ws[0]["message"],
        "exitTime 2.4 is a multiple of the 2.4 s one-shot Move, not seconds: it holds until 5.76 s of animation time, 3.36 s past its end"
    );

    for (loop_mode, exit_time) in [
        ("oneShot", 1.0),
        ("oneShot", 0.5),
        ("oneShot", 0.0),
        ("loop", 2.4),
        ("pingPong", 2.4),
    ] {
        let r = validate(&mut machine_with_exit(loop_mode, exit_time));
        assert!(
            warnings_of(&r, "exitTime").is_empty(),
            "{loop_mode} {exit_time}"
        );
    }
}

#[test]
fn exit_time_warning_follows_the_runtime_speed_gate() {
    for (state_speed, anim_speed, expected) in [
        (2.0, 1.0, 1),
        (-1.0, -1.0, 1),
        (0.0, 1.0, 0),
        (-1.0, 1.0, 0),
        (1.0, 0.0, 0),
    ] {
        let mut editor = machine_with_exit("oneShot", 2.4);
        let a = anim_id(&editor);
        let state = editor
            .document()
            .objects
            .iter()
            .find(|o| o.type_key == vbie_schema::types::ANIMATION_STATE)
            .expect("state")
            .id();
        apply(
            &mut editor,
            json!([
                { "op": "set", "id": state, "key": "speed", "value": state_speed },
                { "op": "set", "id": a, "key": "speed", "value": anim_speed }
            ]),
        );
        let r = validate(&mut editor);
        assert_eq!(
            warnings_of(&r, "exitTime").len(),
            expected,
            "state {state_speed}, animation {anim_speed}"
        );
    }
}

#[test]
fn agent_tools_say_that_exit_time_is_a_fraction() {
    let tools = vbie_editor_core::tools::tool_definitions().to_string();
    assert_eq!(
        tools
            .matches("not seconds: 1 leaves when the animation ends")
            .count(),
        2
    );
}
