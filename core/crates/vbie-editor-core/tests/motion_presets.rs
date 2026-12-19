//! The effect presets of `animate_preset` key exact values with their easing inline.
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

/// `{property: [[time, value, easing]]}` for `object` in `animation`, times and values rounded to 3 places.
fn tracks(editor: &mut Editor, animation: u64, object: u64) -> Value {
    let anim = call(editor, "get_animation", json!({"id": animation})).unwrap();
    let round = |v: &Value| (v.as_f64().unwrap() * 1000.0).round() / 1000.0;
    let mut out = serde_json::Map::new();
    for p in anim["properties"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["objectId"] == object)
    {
        let frames: Vec<Value> = p["keyframes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| {
                json!([
                    round(&k["time"]),
                    round(&k["value"]),
                    k["interpolation"]["type"]
                ])
            })
            .collect();
        out.insert(p["key"].as_str().unwrap().to_owned(), Value::Array(frames));
    }
    Value::Object(out)
}

fn scene() -> (Editor, u64, Vec<u64>) {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "addAnimation", "ref": "$a", "name": "fx", "duration": 2},
        {"op": "create", "ref": "$s0", "object": {"type": "Shape", "parentId": board, "props": {"x": 100, "y": 0}}},
        {"op": "create", "ref": "$s1", "object": {"type": "Shape", "parentId": board, "props": {"x": -100, "y": 0}}},
        {"op": "create", "ref": "$line", "object": {"type": "Shape", "parentId": board, "children": [
            {"type": "Rect", "props": {"width": 10, "height": 10}},
            {"type": "Stroke", "children": [{"type": "SolidColor", "props": {"color": "#FFFFC000"}}, {"type": "TrimPath"}]}
        ]}}
    ]})).unwrap();
    let r = |k: &str| out["refs"][k].as_u64().unwrap();
    (editor, r("$a"), vec![r("$s0"), r("$s1"), r("$line")])
}

#[test]
fn burst_and_suck_in_move_between_the_center_and_each_target() {
    let (mut editor, anim, ids) = scene();
    call(
        &mut editor,
        "animate_preset",
        json!({"animationId": anim, "targets": [ids[0], ids[1]], "preset": "radialBurst",
        "duration": 0.4, "stagger": 0.1}),
    )
    .unwrap();
    assert_eq!(
        tracks(&mut editor, anim, ids[1]),
        json!({
            "x": [[0.1, 0.0, "cubic"], [0.5, -100.0, "cubic"]],
            "y": [[0.1, 0.0, "cubic"], [0.5, 0.0, "cubic"]],
            "scaleX": [[0.1, 0.0, "cubic"], [0.5, 1.0, "cubic"]],
            "scaleY": [[0.1, 0.0, "cubic"], [0.5, 1.0, "cubic"]],
            "rotation": [[0.1, -1.571, "cubic"], [0.5, 0.0, "cubic"]],
        })
    );
    let anim2 = call(
        &mut editor,
        "apply_commands",
        json!({"commands": [{"op": "addAnimation", "name": "in", "duration": 1}]}),
    )
    .unwrap()["created"][0]
        .as_u64()
        .unwrap();
    call(
        &mut editor,
        "animate_preset",
        json!({"animationId": anim2, "targets": [ids[0]], "preset": "suckIn",
        "duration": 0.5, "center": [10, 20]}),
    )
    .unwrap();
    assert_eq!(
        tracks(&mut editor, anim2, ids[0]),
        json!({
            "x": [[0.0, 100.0, "cubic"], [0.5, 10.0, "cubic"]],
            "y": [[0.0, 0.0, "cubic"], [0.5, 20.0, "cubic"]],
            "scaleX": [[0.0, 1.0, "cubic"], [0.5, 0.0, "cubic"]],
            "scaleY": [[0.0, 1.0, "cubic"], [0.5, 0.0, "cubic"]],
        })
    );
}

#[test]
fn emphasis_presets_key_exact_values() {
    let (mut editor, anim, ids) = scene();
    call(
        &mut editor,
        "animate_preset",
        json!({"animationId": anim, "targets": [ids[0]], "preset": "squashStretch", "duration": 1}),
    )
    .unwrap();
    assert_eq!(
        tracks(&mut editor, anim, ids[0]),
        json!({
            "scaleY": [[0.0, 1.0, "cubic"], [0.25, 0.92, "cubic"], [0.6, 1.08, "spring"], [1.0, 1.0, "spring"]],
            "scaleX": [[0.0, 1.0, "cubic"], [0.25, 1.06, "cubic"], [0.6, 0.95, "spring"], [1.0, 1.0, "spring"]],
        })
    );
    call(&mut editor, "animate_preset", json!({"animationId": anim, "targets": [ids[1]], "preset": "shake", "duration": 0.08, "startTime": 1})).unwrap();
    assert_eq!(
        tracks(&mut editor, anim, ids[1])["x"],
        json!([
            [1.0, -100.0, "cubic"],
            [1.016, -98.0, "cubic"],
            [1.032, -102.0, "cubic"],
            [1.048, -98.8, "cubic"],
            [1.064, -100.8, "cubic"],
            [1.08, -100.0, "cubic"],
        ])
    );
    let (mut editor, anim, ids) = scene();
    for (preset, keys) in [
        ("anticipation", 6),
        ("overshoot", 4),
        ("twinkle", 9),
        ("shockwave", 6),
    ] {
        let out = call(&mut editor, "animate_preset", json!({"animationId": anim, "targets": [ids[0]], "preset": preset, "duration": 0.5, "startTime": 1.4})).unwrap();
        assert_eq!(out["createdKeyframes"], keys, "{preset}");
    }
    assert_eq!(
        tracks(&mut editor, anim, ids[0])["opacity"]
            .as_array()
            .unwrap()
            .last()
            .unwrap(),
        &json!([1.9, 0.0, "cubic"])
    );
}

#[test]
fn draw_on_keys_every_trim_path_and_requires_one() {
    let (mut editor, anim, ids) = scene();
    let before = editor.save_json();
    let err = call(
        &mut editor,
        "animate_preset",
        json!({"animationId": anim, "targets": [ids[0]], "preset": "drawOn", "duration": 1}),
    )
    .unwrap_err();
    assert!(err.contains("has no TrimPath child"), "{err}");
    assert_eq!(editor.save_json(), before);
    call(
        &mut editor,
        "animate_preset",
        json!({"animationId": anim, "targets": [ids[2]], "preset": "drawOn", "duration": 1}),
    )
    .unwrap();
    let anim_json = call(&mut editor, "get_animation", json!({"id": anim})).unwrap();
    let keys: Vec<_> = anim_json["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(keys, ["end", "start"]);
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
}

#[test]
fn wiggle_and_flicker_loop_seamlessly_and_repeat_for_the_same_seed() {
    let run = |seed: u64| {
        let (mut editor, anim, ids) = scene();
        call(
            &mut editor,
            "animate_preset",
            json!({"animationId": anim, "targets": [ids[0], ids[1]], "preset": "wiggle",
            "duration": 2, "intensity": 1, "seed": seed}),
        )
        .unwrap();
        call(&mut editor, "animate_preset", json!({"animationId": anim, "targets": [ids[0]], "preset": "flicker", "duration": 2, "seed": seed})).unwrap();
        (
            tracks(&mut editor, anim, ids[0]),
            tracks(&mut editor, anim, ids[1]),
        )
    };
    let (a, b) = run(7);
    for (prop, base, amp) in [("x", 100.0, 6.0), ("y", 0.0, 6.0), ("rotation", 0.0, 0.06)] {
        let frames = a[prop].as_array().unwrap();
        assert_eq!(frames.len(), 9, "{prop}");
        assert_eq!(
            frames.first().unwrap()[1],
            frames.last().unwrap()[1],
            "{prop} loops"
        );
        assert_eq!(frames.last().unwrap()[0], 2.0);
        assert!(
            frames
                .iter()
                .all(|f| (f[1].as_f64().unwrap() - base).abs() <= amp + 1e-6),
            "{prop} stays within {amp}"
        );
        assert!(
            frames
                .iter()
                .any(|f| (f[1].as_f64().unwrap() - base).abs() > amp * 0.2),
            "{prop} moves"
        );
    }
    assert_ne!(a["x"], b["x"], "targets wiggle differently");
    let opacity = a["opacity"].as_array().unwrap();
    assert!(
        opacity
            .iter()
            .all(|f| (0.4..=1.0).contains(&f[1].as_f64().unwrap()))
    );
    assert_eq!(run(7), (a.clone(), b), "same seed, same motion");
    assert_ne!(run(8).0, a, "another seed, another motion");
}
