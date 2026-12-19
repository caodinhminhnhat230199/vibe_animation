//! `motion_blur` keys a LayerBlur from a node's speed; `sheen` sweeps a highlight band across a shape.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::tools::{ToolResult, call_tool};
use vbie_editor_core::{Editor, parse_query};

fn call(editor: &mut Editor, name: &str, args: Value) -> Result<Value, String> {
    match call_tool(editor, name, &args, &[]) {
        Ok(ToolResult::Json(value)) => Ok(value),
        Ok(ToolResult::Png(_)) => Err("png".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// A 100 x 40 card that slides 300 px in 0.5 s and rests until 1 s.
fn scene() -> (Editor, Value) {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "addAnimation", "ref": "$a", "name": "slide", "duration": 1.0},
        {"op": "create", "ref": "$card", "object": {"type": "Shape", "parentId": board, "props": {"name": "card", "x": 50, "y": 100},
            "children": [{"type": "Rect", "props": {"width": 100, "height": 40}},
                {"type": "Fill", "children": [{"type": "SolidColor", "props": {"color": "#FF3366CC"}}]}]}},
        {"op": "setKeyframe", "animationId": "$a", "id": "$card", "key": "x", "time": 0, "value": 50, "interpolation": {"type": "linear"}},
        {"op": "setKeyframe", "animationId": "$a", "id": "$card", "key": "x", "time": 0.5, "value": 350}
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
fn blur_follows_speed_up_to_the_cap_and_clears_at_rest() {
    let (mut editor, refs) = scene();
    let before = editor.save_json();
    let out = call(
        &mut editor,
        "motion_blur",
        json!({"animationId": refs["$a"], "id": refs["$card"],
        "strength": 0.02, "maxRadius": 10}),
    )
    .unwrap();
    let blur = &out["blurId"];
    let keys = track(&mut editor, &refs["$a"], blur, "blurRadius");
    // 600 px/s x 0.02 = 12, capped at 10, while sliding; 0 once at rest. Runs of equal values keep only their ends.
    let at = |t: f64| keys.iter().find(|k| (k.0 - t).abs() < 1e-3).map(|k| k.1);
    assert_eq!(at(0.2), None, "inside a run");
    assert!(keys.iter().all(|k| (0.0..=10.0).contains(&k.1)));
    assert!(
        keys.iter()
            .filter(|k| k.0 > 0.05 && k.0 < 0.45)
            .all(|k| k.1 == 10.0)
    );
    assert_eq!(keys.last().unwrap(), &(1.0, 0.0));
    assert!(keys.len() < 10, "{keys:?}");

    editor.undo().unwrap();
    assert_eq!(editor.save_json(), before, "one undo step");
}

#[test]
fn a_sheen_band_crosses_the_shape_once_inside_its_own_fill() {
    let (mut editor, refs) = scene();
    let before = editor.save_json();
    let out = call(
        &mut editor,
        "sheen",
        json!({"animationId": refs["$a"], "id": refs["$card"], "startTime": 0.2,
        "duration": 0.6, "angle": 0, "width": 40, "color": "#FFFFFF", "opacity": 0.5}),
    )
    .unwrap();
    let paint = &out["gradientId"];
    let q = parse_query(&json!({"query": "shape", "id": refs["$card"]}).to_string()).unwrap();
    let shape = editor.query(&q).unwrap();
    let fills = shape["fills"].as_array().unwrap();
    assert_eq!(fills.len(), 2, "a second fill over the first");
    let stops: Vec<_> = fills[1]["paint"]["stops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["color"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(stops, ["#00FFFFFF", "#7FFFFFFF", "#00FFFFFF"]);
    let start_x = track(&mut editor, &refs["$a"], paint, "startX");
    let end_x = track(&mut editor, &refs["$a"], paint, "endX");
    // The band starts fully left of the 100 px box and ends fully right of it.
    assert_eq!(start_x, [(0.2, -90.0), (0.8, 50.0)]);
    assert_eq!(end_x, [(0.2, -50.0), (0.8, 90.0)]);
    assert_eq!(track(&mut editor, &refs["$a"], paint, "startY")[0].1, 0.0);

    editor.undo().unwrap();
    assert_eq!(editor.save_json(), before, "one undo step");
}

#[test]
fn bad_arguments_are_refused() {
    let (mut editor, refs) = scene();
    let board = editor.active_artboard().unwrap();
    for (tool, bad) in [
        ("motion_blur", json!({"maxRadius": 0})),
        ("motion_blur", json!({"strength": -1})),
        (
            "motion_blur",
            json!({"startTime": 0.4, "endTime": 0, "fps": -30}),
        ),
        ("motion_blur", json!({"fps": 0})),
        ("sheen", json!({"duration": 0})),
        ("sheen", json!({"color": "white"})),
        ("sheen", json!({"opacity": 2})),
        ("sheen", json!({"id": board})),
    ] {
        let mut args = json!({"animationId": refs["$a"], "id": refs["$card"]});
        args.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        assert!(
            call(&mut editor, tool, args.clone()).is_err(),
            "{tool} {args}"
        );
    }
}
