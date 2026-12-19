//! `particle_burst` bakes a seeded, bounded burst into keys in one undo step.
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

fn burst(seed: u64) -> (Editor, Value, Vec<u64>, String) {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "addAnimation", "ref": "$a", "name": "confetti", "duration": 1.5},
        {"op": "create", "ref": "$bit", "object": {"type": "Shape", "parentId": board, "props": {"name": "bit", "x": 200, "y": 200},
            "children": [{"type": "Rect", "props": {"width": 6, "height": 10}}]}}
    ]})).unwrap();
    let before = editor.save_json();
    let made = call(&mut editor, "particle_burst", json!({"sourceId": out["refs"]["$bit"], "count": 12, "animationId": out["refs"]["$a"],
        "startTime": 0.2, "lifetime": 1.0, "speed": [100, 200], "angle": [-2.6, -0.5], "gravity": 300, "spin": 6, "seed": seed})).unwrap();
    let ids = made["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    (editor, out["refs"]["$a"].clone(), ids, before)
}

#[test]
fn particles_fly_within_their_speed_and_angle_fade_out_and_repeat_per_seed() {
    let (mut editor, anim, ids, before) = burst(3);
    assert_eq!(ids.len(), 12);
    let animation = call(&mut editor, "get_animation", json!({"id": anim})).unwrap();
    let frames = |id: u64, key: &str| -> Vec<(f64, f64)> {
        let track = animation["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["objectId"] == id && p["key"] == key)
            .unwrap();
        track["keyframes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| (k["time"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
            .collect()
    };
    for &id in &ids {
        let opacity = frames(id, "opacity");
        assert_eq!(
            (opacity[0].1, opacity.last().unwrap().1),
            (0.0, 0.0),
            "hidden before and after"
        );
        let (x, y) = (frames(id, "x"), frames(id, "y"));
        // Without gravity the end point would be speed x 1 s away; gravity adds 150 px downward.
        let (dx, dy) = (x[1].1 - 200.0, y[2].1 - 200.0 - 150.0);
        let distance = (dx * dx + dy * dy).sqrt();
        assert!((99.0..=201.0).contains(&distance), "speed {distance}");
        let heading = dy.atan2(dx);
        assert!((-2.61..=-0.49).contains(&heading), "angle {heading}");
    }
    let (_, _, again, _) = burst(3);
    let (mut other, anim2, ids2, _) = burst(4);
    assert_eq!(again.len(), ids.len());
    let first_x = |editor: &mut Editor, anim: &Value, id: u64| {
        let a = call(editor, "get_animation", json!({"id": anim})).unwrap();
        a["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["objectId"] == id && p["key"] == "x")
            .unwrap()["keyframes"][1]["value"]
            .clone()
    };
    assert_ne!(
        first_x(&mut editor, &anim, ids[1]),
        first_x(&mut other, &anim2, ids2[1]),
        "another seed, another burst"
    );
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
}
