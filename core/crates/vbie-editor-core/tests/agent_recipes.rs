//! The command recipes the DeepSeek instructions teach (packages/agent-gateway/src/providers.ts) run as written.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool};

fn apply(editor: &mut Editor, commands: Value) -> Value {
    match call_tool(
        editor,
        "apply_commands",
        &json!({ "commands": commands }),
        &[],
    )
    .unwrap()
    {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!("expected JSON"),
    }
}

fn object(editor: &Editor, id: u64) -> Value {
    let doc: Value = serde_json::from_str(&editor.save_json()).unwrap();
    doc["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
        .clone()
}

#[test]
fn keyframe_refs_take_named_easings_in_the_same_batch() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = apply(
        &mut editor,
        json!([
            {"op": "create", "ref": "$shackle", "object": {"type": "Shape", "parentId": board, "props": {"name": "shackle", "originX": 0, "originY": 40}}},
            {"op": "addAnimation", "ref": "$open", "name": "unlock", "duration": 0.6},
            {"op": "setKeyframe", "animationId": "$open", "id": "$shackle", "key": "rotation", "time": 0.12, "value": 0, "ref": "$k0"},
            {"op": "setKeyframe", "animationId": "$open", "id": "$shackle", "key": "rotation", "time": 0.35, "value": -0.384, "ref": "$k1"},
            {"op": "setInterpolation", "ids": ["$k0"], "interpolation": {"type": "cubic", "x1": 0.34, "y1": 1.56, "x2": 0.64, "y2": 1}},
            {"op": "setInterpolation", "ids": ["$k1"], "interpolation": {"type": "spring", "mass": 1, "stiffness": 260, "damping": 18}}
        ]),
    );
    let refs = &out["refs"];
    let k0 = refs["$k0"].as_u64().unwrap();
    let k1 = refs["$k1"].as_u64().unwrap();
    assert_eq!(object(&editor, k0)["type"], "Keyframe");
    assert_eq!(object(&editor, k1)["type"], "Keyframe");
    assert_eq!(object(&editor, k0)["value"], 0.0);
    let interp = |k: u64| object(&editor, object(&editor, k)["interp"].as_u64().unwrap());
    assert_eq!(interp(k0)["type"], "CubicInterpolator");
    assert_eq!(interp(k0)["y1"], 1.56);
    assert_eq!(interp(k1)["type"], "SpringInterpolator");
    assert_eq!(interp(k1)["stiffness"], 260.0);
}

#[test]
fn toggle_machine_with_interruptible_transitions_and_a_loop_layer() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = apply(
        &mut editor,
        json!([
            {"op": "create", "ref": "$lock", "object": {"type": "Shape", "parentId": board, "props": {"name": "lock"}}},
            {"op": "addAnimation", "ref": "$unlock", "name": "unlock", "duration": 0.6},
            {"op": "addAnimation", "ref": "$lockAnim", "name": "lock", "duration": 0.5},
            {"op": "addAnimation", "ref": "$twinkle", "name": "twinkle", "duration": 1.2, "loop": "loop"},
            {"op": "addStateMachine", "ref": "$sm", "name": "Lock"},
            {"op": "addInput", "ref": "$open", "stateMachineId": "$sm", "kind": "bool", "name": "open"},
            {"op": "addLayer", "ref": "$fx", "stateMachineId": "$sm", "name": "Sparkles"},
            {"op": "addListener", "stateMachineId": "$sm", "targetId": "$lock", "pointerEvent": "down",
             "actions": [{"type": "setBool", "inputId": "$open", "change": "toggle"}]}
        ]),
    );
    let refs = &out["refs"];
    let sm = refs["$sm"].as_u64().unwrap();
    let machines = match call_tool(&mut editor, "get_state_machines", &json!({}), &[]).unwrap() {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!(),
    };
    let machine = machines
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == sm)
        .unwrap()
        .clone();
    let layers = machine["layers"].as_array().unwrap();
    assert_eq!(layers.len(), 2);
    let main = layers[0]["id"].as_u64().unwrap();
    let entry = layers[0]["states"]
        .as_array()
        .unwrap()
        .iter()
        .find(|st| st["kind"] == "entry")
        .unwrap()["id"]
        .clone();
    let fx = refs["$fx"].as_u64().unwrap();
    let out = apply(
        &mut editor,
        json!([
            {"op": "addState", "ref": "$locked", "layerId": main, "kind": "animation", "x": 0, "y": 0, "animationId": refs["$lockAnim"]},
            {"op": "addState", "ref": "$opened", "layerId": main, "kind": "animation", "x": 200, "y": 0, "animationId": refs["$unlock"]},
            {"op": "addTransition", "fromId": entry, "toId": "$locked"},
            {"op": "addTransition", "ref": "$toOpen", "fromId": "$locked", "toId": "$opened", "duration": 0.08, "interruptible": true},
            {"op": "addCondition", "transitionId": "$toOpen", "inputId": refs["$open"], "operator": "equal"},
            {"op": "addTransition", "ref": "$toLocked", "fromId": "$opened", "toId": "$locked", "duration": 0.08, "interruptible": true},
            {"op": "addCondition", "transitionId": "$toLocked", "inputId": refs["$open"], "operator": "notEqual"},
            {"op": "addState", "ref": "$sparkle", "layerId": fx, "kind": "animation", "x": 0, "y": 0, "animationId": refs["$twinkle"]}
        ]),
    );
    for name in ["$toOpen", "$toLocked"] {
        let id = out["refs"][name].as_u64().unwrap();
        assert_eq!(object(&editor, id)["interruptible"], true, "{name}");
    }
    let report = match call_tool(&mut editor, "validate", &json!({}), &[]).unwrap() {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!(),
    };
    assert_eq!(report["valid"], true, "{report}");

    // The toggle opens, and toggling again mid-transition returns to Locked.
    let locked = out["refs"]["$locked"].as_u64().unwrap() as u32;
    let opened = out["refs"]["$opened"].as_u64().unwrap() as u32;
    editor.play_start(sm as u32).unwrap();
    editor.play_advance(0.016).unwrap();
    assert_eq!(editor.play_current_states().unwrap()[0], Some(locked));
    editor.play_set_bool("open", true).unwrap();
    editor.play_advance(0.3).unwrap();
    assert_eq!(editor.play_current_states().unwrap()[0], Some(opened));
    editor.play_set_bool("open", false).unwrap();
    editor.play_advance(0.04).unwrap();
    editor.play_set_bool("open", true).unwrap();
    editor.play_advance(0.04).unwrap();
    assert_eq!(editor.play_current_states().unwrap()[0], Some(opened));
    editor.play_set_bool("open", false).unwrap();
    editor.play_advance(0.3).unwrap();
    assert_eq!(editor.play_current_states().unwrap()[0], Some(locked));
}

#[test]
fn set_keyframe_eases_inline_and_stagger_offsets_objects_in_one_undo_step() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let mut cmds =
        vec![json!({"op": "addAnimation", "ref": "$burst", "name": "burst", "duration": 1})];
    for i in 0..3 {
        let star = format!("$star{i}");
        cmds.push(json!({"op": "create", "ref": star, "object": {"type": "Shape", "parentId": board, "props": {"name": format!("star {i}")}}}));
        cmds.push(json!({"op": "setKeyframe", "animationId": "$burst", "id": star, "key": "scaleX", "time": 0, "value": 0,
            "interpolation": {"type": "cubic", "x1": 0.34, "y1": 1.56, "x2": 0.64, "y2": 1}}));
        cmds.push(json!({"op": "setKeyframe", "animationId": "$burst", "id": star, "key": "scaleX", "time": 0.2, "value": 1}));
    }
    let out = apply(&mut editor, json!(cmds));
    let anim = out["refs"]["$burst"].as_u64().unwrap();
    let stars: Vec<u64> = (0..3)
        .map(|i| out["refs"][format!("$star{i}")].as_u64().unwrap())
        .collect();
    let before = editor.save_json();

    apply(
        &mut editor,
        json!([{"op": "staggerKeyframes", "animationId": anim, "ids": stars, "delay": 0.1}]),
    );
    let animation =
        match call_tool(&mut editor, "get_animation", &json!({"id": anim}), &[]).unwrap() {
            ToolResult::Json(value) => value,
            ToolResult::Png(_) => panic!(),
        };
    let property = |star: u64| {
        animation["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["objectId"] == star)
            .unwrap()
            .clone()
    };
    let times = |star: u64| -> Vec<f64> {
        property(star)["keyframes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| (k["time"].as_f64().unwrap() * 1000.0).round() / 1000.0)
            .collect()
    };
    assert_eq!(times(stars[0]), [0.0, 0.2]);
    assert_eq!(times(stars[1]), [0.1, 0.3]);
    assert_eq!(times(stars[2]), [0.2, 0.4]);
    assert_eq!(
        property(stars[2])["keyframes"][0]["interpolation"],
        json!({"type": "cubic", "x1": 0.34, "x2": 0.64, "y1": 1.56, "y2": 1.0})
    );

    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
}

#[test]
fn a_state_speed_bound_to_a_number_input_needs_format_1_9() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = apply(
        &mut editor,
        json!([
            {"op": "create", "ref": "$dot", "object": {"type": "Shape", "parentId": board}},
            {"op": "addAnimation", "ref": "$spin", "name": "spin", "duration": 1, "loop": "loop"},
            {"op": "addStateMachine", "ref": "$sm", "name": "Speed"},
            {"op": "addInput", "ref": "$rate", "stateMachineId": "$sm", "kind": "number", "name": "rate", "value": 1}
        ]),
    );
    let validate =
        |editor: &mut Editor| match call_tool(editor, "validate", &json!({}), &[]).unwrap() {
            ToolResult::Json(value) => value,
            ToolResult::Png(_) => panic!(),
        };
    assert_eq!(
        validate(&mut editor)["minRuntime"],
        json!({"major": 1, "minor": 0})
    );
    let machines = match call_tool(&mut editor, "get_state_machines", &json!({}), &[]).unwrap() {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!(),
    };
    let layer = machines[0]["layers"][0]["id"].clone();
    apply(
        &mut editor,
        json!([
            {"op": "addState", "ref": "$play", "layerId": layer, "kind": "animation", "x": 0, "y": 0, "animationId": out["refs"]["$spin"]},
            {"op": "set", "id": "$play", "key": "speedInputId", "value": out["refs"]["$rate"]}
        ]),
    );
    let report = validate(&mut editor);
    assert_eq!(report["valid"], true, "{report}");
    assert_eq!(report["minRuntime"], json!({"major": 1, "minor": 9}));
}

#[test]
fn named_easings_store_cubics_and_a_settling_spring_needs_format_1_9() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let out = apply(
        &mut editor,
        json!([
            {"op": "create", "ref": "$dot", "object": {"type": "Shape", "parentId": board}},
            {"op": "addAnimation", "ref": "$a", "name": "a", "duration": 1},
            {"op": "setKeyframe", "animationId": "$a", "id": "$dot", "key": "x", "time": 0, "value": 0,
             "interpolation": {"type": "preset", "name": "overshoot"}},
            {"op": "setKeyframe", "animationId": "$a", "id": "$dot", "key": "y", "time": 0, "value": 0,
             "interpolation": {"type": "preset", "name": "easeInBack"}},
            {"op": "setKeyframe", "animationId": "$a", "id": "$dot", "key": "x", "time": 1, "value": 10}
        ]),
    );
    let animation = match call_tool(
        &mut editor,
        "get_animation",
        &json!({"id": out["refs"]["$a"]}),
        &[],
    )
    .unwrap()
    {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!(),
    };
    let first = |key: &str| {
        animation["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == key)
            .unwrap()["keyframes"][0]["interpolation"]
            .clone()
    };
    assert_eq!(
        first("x"),
        json!({"type": "cubic", "x1": 0.34, "y1": 1.56, "x2": 0.64, "y2": 1.0})
    );
    assert_eq!(
        first("y"),
        json!({"type": "cubic", "x1": 0.36, "y1": 0.0, "x2": 0.66, "y2": -0.56})
    );
    let validate =
        |editor: &mut Editor| match call_tool(editor, "validate", &json!({}), &[]).unwrap() {
            ToolResult::Json(value) => value,
            ToolResult::Png(_) => panic!(),
        };
    assert_ne!(
        validate(&mut editor)["minRuntime"],
        json!({"major": 1, "minor": 9})
    );

    let keyframe = animation["properties"][0]["keyframes"][0]["id"].clone();
    apply(
        &mut editor,
        json!([{"op": "setInterpolation", "ids": [keyframe],
        "interpolation": {"type": "spring", "stiffness": 40, "damping": 2, "settle": true}}]),
    );
    assert_eq!(
        validate(&mut editor)["minRuntime"],
        json!({"major": 1, "minor": 9})
    );
    let summary = match call_tool(&mut editor, "get_document_summary", &json!({}), &[]).unwrap() {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!(),
    };
    assert!(
        summary.to_string().contains("spring(1,40,2,settle)"),
        "{summary}"
    );
}

#[test]
fn art_style_examples_draw_as_written() {
    let recipes =
        include_str!("../../../../packages/agent-gateway/src/recipes.ts").replace("'\n  + '", "");
    for (tool, frames) in [("draw_pixels", 2), ("brush_stroke", 3)] {
        let start = recipes.find(&format!("{tool} {{\"name\"")).unwrap() + tool.len() + 1;
        let args: Value = serde_json::Deserializer::from_str(&recipes[start..])
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        let mut editor = Editor::new();
        let ToolResult::Json(out) = call_tool(&mut editor, tool, &args, &[]).unwrap() else {
            panic!("expected JSON")
        };
        assert_eq!(out["frameIds"].as_array().unwrap().len(), frames);
        let ToolResult::Json(report) = call_tool(&mut editor, "validate", &json!({}), &[]).unwrap()
        else {
            panic!("expected JSON")
        };
        assert_eq!(report["valid"], true);
        assert_eq!(report["motion"]["totalWarnings"], 0, "{tool}: {report}");
        let ToolResult::Json(quality) =
            call_tool(&mut editor, "quality_report", &json!({}), &[]).unwrap()
        else {
            panic!("expected JSON")
        };
        assert_eq!(quality["stillness"]["passed"], true, "{tool}: {quality}");
    }
}

#[test]
fn the_text_on_a_path_example_runs_as_written_and_a_circle_starts_at_its_top() {
    let recipes =
        include_str!("../../../../packages/agent-gateway/src/recipes.ts").replace("'\n  + '", "");
    let at = recipes.find("TEXT ON A PATH").unwrap();
    let call = "apply_commands ";
    let start = at + recipes[at..].find(&format!("{call}{{")).unwrap() + call.len();
    let args: Value = serde_json::Deserializer::from_str(&recipes[start..])
        .into_iter()
        .next()
        .unwrap()
        .unwrap();
    // It embeds a font, as the editor does before the first addText.
    let mut editor = Editor::open(include_bytes!("../../../../fixtures/text.vbie.json")).unwrap();
    let ToolResult::Json(out) = call_tool(&mut editor, "apply_commands", &args, &[]).unwrap()
    else {
        panic!("expected JSON")
    };
    let mut ask = |q: Value| editor.query(&serde_json::from_value(q).unwrap()).unwrap();
    let text = ask(json!({"query": "text", "id": out["refs"]["$words"]}));
    assert_eq!(text["textPathId"], out["refs"]["$ring"]);
    let samples = ask(json!({"query": "pathSamples", "id": out["refs"]["$ring"]}));
    let point = |i: usize| [0, 1].map(|k| samples[i][k].as_f64().unwrap());
    let quarter = point((samples.as_array().unwrap().len() - 1) / 4);
    assert!((point(0)[0] - 200.0).abs() < 1.0 && (point(0)[1] - 100.0).abs() < 1.0);
    assert!(quarter[0] > 290.0, "clockwise: {quarter:?}");
}
