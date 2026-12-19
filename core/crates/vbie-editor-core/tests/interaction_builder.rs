//! `build_interaction` builds a working click toggle with a loop layer in one undo step.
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

fn scene() -> (Editor, Value) {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "create", "ref": "$lock", "object": {"type": "Shape", "parentId": board, "props": {"name": "lock", "x": 200, "y": 200}, "children": [
            {"type": "Rect", "props": {"width": 100, "height": 100}},
            {"type": "Fill", "children": [{"type": "SolidColor", "props": {"color": "#FFFF7A33"}}]}
        ]}},
        {"op": "addAnimation", "ref": "$rest", "name": "rest", "duration": 0.1},
        {"op": "addAnimation", "ref": "$open", "name": "unlock", "duration": 0.6},
        {"op": "addAnimation", "ref": "$close", "name": "lock", "duration": 0.5},
        {"op": "addAnimation", "ref": "$twinkle", "name": "twinkle", "duration": 1, "loop": "loop"}
    ]})).unwrap();
    (editor, out["refs"].clone())
}

#[test]
fn toggle_with_rest_pose_and_loop_layer_switches_on_click_and_reverses_mid_transition() {
    let (mut editor, refs) = scene();
    let before = editor.save_json();
    let built = call(&mut editor, "build_interaction", json!({"kind": "toggle", "targetId": refs["$lock"],
        "onAnimationId": refs["$open"], "offAnimationId": refs["$close"], "restAnimationId": refs["$rest"],
        "loopAnimationId": refs["$twinkle"], "name": "Lock", "inputName": "open"})).unwrap();
    let state = |name: &str| built["states"][name].as_u64().unwrap() as u32;
    let machine = built["stateMachineId"].as_u64().unwrap() as u32;
    let report = call(&mut editor, "validate", json!({})).unwrap();
    assert_eq!(report["valid"], true, "{report}");

    editor.play_start(machine).unwrap();
    editor.play_advance(0.016).unwrap();
    let current = |e: &Editor| e.play_current_states().unwrap();
    assert_eq!(current(&editor)[0], Some(state("rest")));
    assert_ne!(current(&editor)[1], Some(state("loop")));

    editor.play_draw().unwrap(); // pointer input maps through the last drawn view
    assert!(editor.play_pointer(0, 200.0, 200.0).unwrap());
    editor.play_pointer(1, 200.0, 200.0).unwrap();
    editor.play_advance(0.3).unwrap();
    assert_eq!(current(&editor), [Some(state("on")), Some(state("loop"))]);

    // Click again mid-way through closing, then once more: it reopens without waiting.
    editor.play_pointer(0, 200.0, 200.0).unwrap();
    editor.play_advance(0.04).unwrap();
    assert_eq!(current(&editor)[0], Some(state("off")));
    editor.play_pointer(0, 200.0, 200.0).unwrap();
    editor.play_advance(0.04).unwrap();
    assert_eq!(current(&editor)[0], Some(state("on")));
    editor.play_stop();

    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
}

#[test]
fn hover_uses_enter_and_exit_and_bad_input_changes_nothing() {
    let (mut editor, refs) = scene();
    let before = editor.save_json();
    let err = call(
        &mut editor,
        "build_interaction",
        json!({"kind": "hover", "targetId": refs["$lock"],
        "onAnimationId": refs["$open"], "offAnimationId": 9999}),
    )
    .unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(editor.save_json(), before);
    let built = call(
        &mut editor,
        "build_interaction",
        json!({"kind": "hover", "targetId": refs["$lock"],
        "onAnimationId": refs["$open"], "offAnimationId": refs["$close"]}),
    )
    .unwrap();
    let machines = call(&mut editor, "get_state_machines", json!({})).unwrap();
    let machine = machines
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == built["stateMachineId"])
        .unwrap();
    let events: Vec<_> = machine["listeners"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["pointerEvent"].clone())
        .collect();
    assert_eq!(events, [json!("enter"), json!("exit")]);
    assert_eq!(machine["inputs"][0]["name"], "hover");
    assert!(built["layers"]["loop"].is_null());
}
