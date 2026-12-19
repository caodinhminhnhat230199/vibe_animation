//! `follow_through` bakes a damped spring that trails a driver's motion into the follower's keys.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool};

fn call(editor: &mut Editor, name: &str, args: Value) -> Result<Value, String> {
    match call_tool(editor, name, &args, &[]) {
        Ok(ToolResult::Json(value)) => Ok(value),
        Ok(ToolResult::Png(_)) => Err("png".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// A body that turns 1 rad over 0.4 s and holds, with an antenna (its child) at rotation 0.2.
fn scene() -> (Editor, Value) {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "addAnimation", "ref": "$a", "name": "turn", "duration": 2.0},
        {"op": "create", "ref": "$body", "object": {"type": "Group", "parentId": board, "props": {"name": "body", "x": 200, "y": 200},
            "children": [{"type": "Shape", "children": [{"type": "Rect", "props": {"width": 40, "height": 40}}]}]}},
        {"op": "create", "ref": "$antenna", "object": {"type": "Shape", "parentId": "$body", "props": {"name": "antenna", "y": -20, "rotation": 0.2},
            "children": [{"type": "Rect", "props": {"width": 4, "height": 30}}]}},
        {"op": "setKeyframe", "animationId": "$a", "id": "$body", "key": "rotation", "time": 0, "value": 0, "interpolation": {"type": "linear"}},
        {"op": "setKeyframe", "animationId": "$a", "id": "$body", "key": "rotation", "time": 0.4, "value": 1},
        // The antenna's own keys: at rest at 0 s, and a stale key the tool replaces.
        {"op": "setKeyframe", "animationId": "$a", "id": "$antenna", "key": "rotation", "time": 0, "value": 0.2},
        {"op": "setKeyframe", "animationId": "$a", "id": "$antenna", "key": "rotation", "time": 1.01, "value": 5}
    ]})).unwrap();
    (editor, out["refs"].clone())
}

fn track(editor: &mut Editor, anim: &Value, id: &Value, key: &str) -> Vec<(f64, f64)> {
    let animation = call(editor, "get_animation", json!({"id": anim})).unwrap();
    animation["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| &p["objectId"] == id && p["key"] == key)
        .map(|t| {
            t["keyframes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| (k["time"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_child_lags_the_turn_overshoots_and_settles_back_to_rest() {
    let (mut editor, refs) = scene();
    let before = editor.save_json();
    let out = call(
        &mut editor,
        "follow_through",
        json!({"animationId": refs["$a"], "driverId": refs["$body"],
        "followerId": refs["$antenna"], "stiffness": 120, "damping": 8}),
    )
    .unwrap();
    assert_eq!(out["keys"], 61, "30 fps over 2 s");
    let keys = track(&mut editor, &refs["$a"], &refs["$antenna"], "rotation");
    assert_eq!(keys.len(), 61, "the stale key at 1.01 s is gone");
    assert!(
        keys[0].0 == 0.0 && (keys[0].1 - 0.2).abs() < 1e-6,
        "starts at rest"
    );
    // While the body turns forward the antenna trails (counter-rotates), then swings past rest.
    let lag = keys.iter().find(|k| (k.0 - 0.4).abs() < 1e-3).unwrap().1 - 0.2;
    // A ramp of 2.5 rad/s leaves a spring behind by damping x rate / stiffness = 0.167 rad, give or take its ring.
    assert!((-0.25..-0.1).contains(&lag), "trails by {lag}");
    let swing = keys.iter().map(|k| k.1 - 0.2).fold(f64::MIN, f64::max);
    assert!(swing > 0.05, "overshoots by {swing}");
    let end = keys.last().unwrap();
    assert!(
        (end.0 - 2.0).abs() < 1e-4 && (end.1 - 0.2).abs() < 0.02,
        "settles: {end:?}"
    );

    editor.undo().unwrap();
    assert_eq!(editor.save_json(), before, "one undo step");
}

#[test]
fn a_free_follower_trails_the_driver_with_a_gain_on_another_property() {
    let (mut editor, refs) = scene();
    let board = editor.active_artboard().unwrap();
    let tail = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "create", "ref": "$t", "object": {"type": "Shape", "parentId": board, "props": {"x": 100}}}
    ]})).unwrap()["refs"]["$t"].clone();
    call(&mut editor, "follow_through", json!({"animationId": refs["$a"], "driverId": refs["$body"], "followerId": tail,
        "key": "rotation", "followerKey": "x", "inherit": false, "gain": 50, "stiffness": 200, "damping": 30,
        "startTime": 0, "endTime": 1, "fps": 10})).unwrap();
    let keys = track(&mut editor, &refs["$a"], &tail, "x");
    assert_eq!(keys.len(), 11);
    assert_eq!(keys[0].1, 100.0);
    // Without the driver's own motion inherited, the follower moves the full 1 rad x 50 px, late.
    assert!(
        keys[4].1 > 100.0 && keys[4].1 < 140.0,
        "behind at 0.4 s: {}",
        keys[4].1
    );
    assert!((keys[10].1 - 150.0).abs() < 3.0, "arrives: {}", keys[10].1);
}

#[test]
fn bad_arguments_are_refused_without_a_change() {
    let (mut editor, refs) = scene();
    let before = editor.save_json();
    for bad in [
        json!({"stiffness": 0}),
        json!({"stiffness": 20000}),
        json!({"damping": -1}),
        json!({"damping": 1001}),
        json!({"fps": 0}),
        json!({"startTime": 1.5, "endTime": 1.0}),
        json!({"key": "name"}),
        json!({"followerKey": "opacityX"}),
    ] {
        let mut args = json!({"animationId": refs["$a"], "driverId": refs["$body"], "followerId": refs["$antenna"]});
        args.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        assert!(
            call(&mut editor, "follow_through", args.clone()).is_err(),
            "{args}"
        );
    }
    assert!(call(&mut editor, "follow_through", json!({"animationId": refs["$body"], "driverId": refs["$body"], "followerId": refs["$antenna"]})).is_err());
    assert_eq!(editor.save_json(), before);
}

#[test]
fn a_partial_range_keeps_the_follower_motion_before_it() {
    let (mut editor, refs) = scene();
    // The antenna turns on its own from 0.2 to 1.5 over the first second.
    call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "setKeyframe", "animationId": refs["$a"], "id": refs["$antenna"], "key": "rotation", "time": 1.0, "value": 1.5}
    ]})).unwrap();
    call(
        &mut editor,
        "follow_through",
        json!({"animationId": refs["$a"], "driverId": refs["$body"],
        "followerId": refs["$antenna"], "startTime": 1.0, "endTime": 2.0}),
    )
    .unwrap();
    let keys = track(&mut editor, &refs["$a"], &refs["$antenna"], "rotation");
    assert!((keys[0].1 - 0.2).abs() < 1e-6, "its own start is kept");
    // The body is at rest after 0.4 s, so the follower holds its own value from 1 s on.
    let at_one = keys.iter().find(|k| (k.0 - 1.0).abs() < 1e-4).unwrap().1;
    assert!((at_one - 1.5).abs() < 1e-5, "{keys:?}");
    assert!((keys.last().unwrap().1 - 1.5).abs() < 1e-5);
}

#[test]
fn stiff_heavily_damped_springs_stay_finite_and_bounded() {
    let (mut editor, refs) = scene();
    for (stiffness, damping) in [(120, 1000), (10000, 0), (10000, 1000)] {
        call(&mut editor, "follow_through", json!({"animationId": refs["$a"], "driverId": refs["$body"],
            "followerId": refs["$antenna"], "stiffness": stiffness, "damping": damping, "endTime": 0.5})).unwrap();
        let keys = track(&mut editor, &refs["$a"], &refs["$antenna"], "rotation");
        // The lag can never exceed the driver's whole 1 rad turn.
        assert!(
            keys.iter()
                .filter(|k| k.0 <= 0.5)
                .all(|k| (k.1 - 0.2).abs() <= 1.0 + 1e-3),
            "{stiffness} {damping}: {keys:?}"
        );
    }
}
