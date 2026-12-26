//! `repeat_node` builds a ring of 8 dots whose pulse ripples around it, in one undo step.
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

#[test]
fn ring_of_dots_with_a_rippling_pulse() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "addAnimation", "ref": "$spin", "name": "loader", "duration": 1.2, "loop": "loop"},
        {"op": "create", "ref": "$dot", "object": {"type": "Shape", "parentId": board, "props": {"name": "dot", "x": 200, "y": 200},
            "children": [{"type": "Ellipse", "props": {"width": 10, "height": 10}}]}},
        {"op": "setKeyframe", "animationId": "$spin", "id": "$dot", "key": "scaleX", "time": 0, "value": 1, "interpolation": {"type": "preset", "name": "easeInOut"}},
        {"op": "setKeyframe", "animationId": "$spin", "id": "$dot", "key": "scaleX", "time": 0.2, "value": 1.6},
        {"op": "setKeyframe", "animationId": "$spin", "id": "$dot", "key": "scaleX", "time": 0.4, "value": 1}
    ]})).unwrap();
    let (anim, dot) = (out["refs"]["$spin"].clone(), out["refs"]["$dot"].clone());
    let before = editor.save_json();
    let made = call(
        &mut editor,
        "repeat_node",
        json!({"sourceId": dot, "count": 8, "layout": "ring", "radius": 50,
        "animationId": anim, "delay": 0.1}),
    )
    .unwrap();
    let ids: Vec<u64> = made["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), 8);
    assert_eq!(made["keysPerCopy"], 3);
    let doc: Value = serde_json::from_str(&editor.save_json()).unwrap();
    let node = |id: u64| {
        doc["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == id)
            .unwrap()
            .clone()
    };
    let pos = |id: u64| {
        (
            node(id)["x"].as_f64().unwrap_or(0.0),
            node(id)["y"].as_f64().unwrap_or(0.0),
        )
    };
    let (x0, y0) = pos(ids[0]);
    assert!(
        (x0 - 200.0).abs() < 1e-3 && (y0 - 150.0).abs() < 1e-3,
        "the source moves to the top of the ring"
    );
    let (x2, y2) = pos(ids[2]);
    assert!(
        (x2 - 250.0).abs() < 1e-3 && (y2 - 200.0).abs() < 1e-3,
        "a quarter turn later"
    );
    let animation = call(&mut editor, "get_animation", json!({"id": anim})).unwrap();
    let starts: Vec<f64> = ids
        .iter()
        .map(|id| {
            let track = animation["properties"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["objectId"] == *id)
                .unwrap();
            (track["keyframes"][1]["time"].as_f64().unwrap() * 100.0).round() / 100.0
        })
        .collect();
    assert_eq!(starts, [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]);
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
    assert!(
        call(
            &mut editor,
            "repeat_node",
            json!({"sourceId": dot, "count": 1, "layout": "line"})
        )
        .is_err()
    );
}

fn center(editor: &mut Editor, ids: &Value) -> [f64; 2] {
    let q = serde_json::from_value(json!({"query": "bounds", "ids": ids})).unwrap();
    let b = editor.query(&q).unwrap();
    let v = |i: usize| b["aabb"][i].as_f64().unwrap();
    [v(0) + v(2) / 2.0, v(1) + v(3) / 2.0]
}

#[test]
fn a_ring_surrounds_the_middle_of_a_layer_whose_origin_is_at_its_corner() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "create", "ref": "$outer", "object": {"type": "Group", "parentId": board, "props": {"x": 200, "y": 200, "scaleX": 2, "scaleY": 2}}},
        {"op": "create", "ref": "$icon", "object": {"type": "Group", "parentId": "$outer", "props": {"rotation": 0.5},
            "children": [{"type": "Shape", "props": {"x": 30, "y": 10}, "children": [
                {"type": "Ellipse", "props": {"width": 10, "height": 10}},
                {"type": "Fill", "children": [{"type": "SolidColor", "props": {"color": "#FF000000"}}]}]}]}}
    ]})).unwrap();
    let icon = out["refs"]["$icon"].as_u64().unwrap() as u32;
    let before = center(&mut editor, &json!([icon]));
    let made = call(
        &mut editor,
        "repeat_node",
        json!({"sourceId": icon, "count": 8, "layout": "ring", "radius": 20, "rotate": true}),
    )
    .unwrap();
    let ring = center(&mut editor, &made["ids"]);
    for id in made["ids"].as_array().unwrap() {
        let c = center(&mut editor, &json!([id]));
        let r = (c[0] - before[0]).hypot(c[1] - before[1]);
        assert!((r - 40.0).abs() < 0.1, "{c:?} is {r} from {before:?}");
    }
    assert!((ring[0] - before[0]).abs() < 0.1 && (ring[1] - before[1]).abs() < 0.1);
}
