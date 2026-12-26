//! The hand tools the agent shares: icons, lines and arrows, flip and stacking order, copy style.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool, tool_definitions};

fn call(editor: &mut Editor, name: &str, args: Value) -> Result<Value, String> {
    match call_tool(editor, name, &args, &[]) {
        Ok(ToolResult::Json(value)) => Ok(value),
        Ok(ToolResult::Png(_)) => Err("png".into()),
        Err(e) => Err(e.to_string()),
    }
}

fn query(editor: &mut Editor, q: Value) -> Value {
    editor.query(&serde_json::from_value(q).unwrap()).unwrap()
}

/// `[x, y, w, h]` of `id` on the artboard.
fn bounds(editor: &mut Editor, id: &Value) -> [f64; 4] {
    let b = query(editor, json!({"query": "bounds", "ids": [id]}));
    [0, 1, 2, 3].map(|i| b["aabb"][i].as_f64().unwrap())
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

fn order(editor: &mut Editor) -> Vec<u64> {
    query(editor, json!({"query": "tree"}))["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_u64().unwrap())
        .collect()
}

fn rect(editor: &mut Editor, x: f32) -> u64 {
    let board = editor.active_artboard().unwrap();
    call(
        editor,
        "create_shape",
        json!({"parentId": board, "kind": "rect", "rect": [x, 10, 20, 20]}),
    )
    .unwrap()["created"][0]
        .as_u64()
        .unwrap()
}

#[test]
fn every_icon_in_the_schema_is_placed_around_its_middle_in_one_undo_step() {
    let defs = tool_definitions();
    let tool = defs
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "place_icon")
        .unwrap();
    let names = tool["inputSchema"]["properties"]["name"]["enum"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(names.len(), 52);
    let mut editor = Editor::new();
    let empty = editor.save_json();
    for name in &names {
        let args = json!({"name": name, "at": [200, 100], "size": 48, "color": "#ff0000"});
        let id = call(&mut editor, "place_icon", args).unwrap()["id"].clone();
        let [x, y, w, h] = bounds(&mut editor, &id);
        assert!(x >= 175.9 && x + w <= 224.1, "{name}: {x} {w}");
        assert!(y >= 75.9 && y + h <= 124.1, "{name}: {y} {h}");
        assert!(editor.save_json().contains("#FFFF0000"), "{name}");
        assert!(editor.undo().unwrap());
        assert_eq!(editor.save_json(), empty);
    }
    for bad in [
        json!({"name": "Unicorn", "at": [0, 0], "size": 48}),
        json!({"name": "Heart", "at": [0, 0], "size": 0}),
        json!({"name": "Heart", "at": [0, 0], "size": 48, "color": "red\"/><use"}),
    ] {
        assert!(call(&mut editor, "place_icon", bad).is_err());
    }
    assert_eq!(editor.save_json(), empty);
}

#[test]
fn a_line_and_an_arrow_run_between_their_points() {
    let mut editor = Editor::new();
    let line = json!({"from": [10, 20], "to": [110, 20], "thickness": 4, "color": "#00FF00"});
    let id = call(&mut editor, "draw_line", line).unwrap()["id"].clone();
    let [x, y, w, h] = bounds(&mut editor, &id);
    assert!(close(x + w / 2.0, 60.0) && close(y + h / 2.0, 20.0));
    assert!((100.0..=104.1).contains(&w) && h <= 4.1, "{w} {h}");
    let arrow = json!({"from": [200, 300], "to": [200, 100], "arrow": "both", "thickness": 10});
    let id = call(&mut editor, "draw_line", arrow).unwrap()["id"].clone();
    // The head of a thick arrow is wider than its line.
    let [x, _, w, h] = bounds(&mut editor, &id);
    assert!(
        w > 50.0 && close(x + w / 2.0, 200.0) && h < 225.0,
        "{w} {h}"
    );
    let report = call(&mut editor, "validate", json!({})).unwrap();
    assert_eq!(report["valid"], true);
    for bad in [
        json!({"from": [0, 0], "to": [0, 0]}),
        json!({"from": [0, 0], "to": [1, 0], "thickness": -1}),
        json!({"from": [0, 0], "to": [1, 0], "color": "red"}),
        json!({"from": [0, 0], "to": [1, 0], "parentId": 9999}),
    ] {
        assert!(call(&mut editor, "draw_line", bad).is_err());
    }
}

#[test]
fn layers_flip_about_their_common_box_and_change_places() {
    let mut editor = Editor::new();
    let ids = [0.0, 40.0, 100.0].map(|x| rect(&mut editor, x));
    let [a, b, c] = ids;
    call(
        &mut editor,
        "arrange_nodes",
        json!({"ids": [a, b], "action": "flipHorizontal"}),
    )
    .unwrap();
    assert!(close(bounds(&mut editor, &json!(a))[0], 40.0));
    assert!(close(bounds(&mut editor, &json!(b))[0], 0.0));
    assert!(editor.undo().unwrap());
    assert!(close(bounds(&mut editor, &json!(a))[0], 0.0));
    for (moved, action, want) in [
        (vec![a], "bringToFront", [b, c, a]),
        (vec![a], "sendToBack", [a, b, c]),
        (vec![a, b], "bringForward", [c, a, b]),
        (vec![a, b], "bringForward", [c, a, b]),
        (vec![b], "sendBackward", [c, b, a]),
    ] {
        let args = json!({"ids": moved, "action": action});
        call(&mut editor, "arrange_nodes", args).unwrap();
        assert_eq!(order(&mut editor), want, "{action}");
    }
    let animation = json!({"commands": [{"op": "addAnimation", "duration": 1}]});
    let animation = call(&mut editor, "apply_commands", animation).unwrap()["created"][0].clone();
    for bad in [json!([]), json!([9999]), json!([animation])] {
        let args = json!({"ids": bad, "action": "bringToFront"});
        assert!(call(&mut editor, "arrange_nodes", args).is_err());
    }
}

#[test]
fn style_goes_from_one_layer_to_others_in_one_undo_step() {
    let mut editor = Editor::open(include_bytes!("../../../../fixtures/text.vbie.json")).unwrap();
    let [a, b] = [0.0, 40.0].map(|x| rect(&mut editor, x));
    let made = call(
        &mut editor,
        "apply_commands",
        json!({"commands": [
            {"op": "create", "object": {"type": "Stroke", "parentId": a, "props": {"thickness": 7},
                "children": [{"type": "SolidColor", "props": {"color": "#FF123456"}}]}},
            {"op": "create", "object": {"type": "LayerBlur", "parentId": a, "props": {"blurRadius": 3}}},
        ]}),
    );
    assert!(made.is_ok());
    let fonts = json!([{"op": "addText", "ref": "$t", "parentId": 1, "rect": [0, 100, 200, 60], "text": "Hi"}]);
    let made = call(&mut editor, "apply_commands", json!({"commands": fonts})).unwrap();
    let text = made["refs"]["$t"].as_u64().unwrap();
    let before = editor.save_json();
    let look = |editor: &mut Editor, id: u64| {
        let s = query(editor, json!({"query": "shape", "id": id}));
        (
            s["fills"].as_array().unwrap().len(),
            s["strokes"][0]["thickness"].clone(),
            s["strokes"][0]["paint"]["color"].clone(),
        )
    };
    let args = json!({"sourceId": a, "targetIds": [a, b]});
    assert_eq!(call(&mut editor, "copy_style", args).unwrap()["styled"], 1);
    assert_eq!(look(&mut editor, b), look(&mut editor, a));
    assert_eq!(editor.save_json().matches("LayerBlur").count(), 2);
    // A second time replaces instead of adding.
    let args = json!({"sourceId": a, "targetIds": [b]});
    call(&mut editor, "copy_style", args).unwrap();
    assert_eq!(editor.save_json().matches("LayerBlur").count(), 2);
    assert!(editor.undo().unwrap() && editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
    // A text takes the fill color and the effects, and gives its color as a fill.
    let args = json!({"sourceId": a, "targetIds": [text]});
    call(&mut editor, "copy_style", args).unwrap();
    let runs = |editor: &mut Editor| {
        query(editor, json!({"query": "text", "id": text}))["runs"][0]["color"].clone()
    };
    let fill = query(&mut editor, json!({"query": "shape", "id": a}))["fills"][0].clone();
    assert_eq!(runs(&mut editor), fill["paint"]["color"]);
    let recolor = json!({"commands": [{"op": "set", "id": query(&mut editor, json!({"query": "text", "id": text}))["runs"][0]["id"], "key": "color", "value": "#FF00AA11"}]});
    call(&mut editor, "apply_commands", recolor).unwrap();
    let args = json!({"sourceId": text, "targetIds": [b]});
    call(&mut editor, "copy_style", args).unwrap();
    let shape = query(&mut editor, json!({"query": "shape", "id": b}));
    assert_eq!(shape["fills"][0]["paint"]["color"], "#FF00AA11");
    assert_eq!(shape["strokes"], json!([]));
    let missing = json!({"sourceId": 9999, "targetIds": [b]});
    assert!(call(&mut editor, "copy_style", missing).is_err());
}

#[test]
fn a_ref_works_where_an_object_id_goes_and_a_price_stays_a_text() {
    let mut editor = Editor::open(include_bytes!("../../../../fixtures/text.vbie.json")).unwrap();
    let board = editor.active_artboard().unwrap();
    let made = call(
        &mut editor,
        "apply_commands",
        json!({"commands": [
            {"op": "create", "ref": "$ring", "object": {"type": "Shape", "parentId": board, "props": {"name": "$9.99"},
                "children": [{"type": "Ellipse", "props": {"width": 50, "height": 50}}]}},
            {"op": "addText", "ref": "$t", "parentId": board, "rect": [0, 0, 90, 30], "text": "$9.99"},
            {"op": "set", "id": "$t", "key": "textPathId", "value": "$ring"},
            {"op": "set", "id": "$t", "key": "name", "value": "$t"},
        ]}),
    )
    .unwrap();
    let text = query(
        &mut editor,
        json!({"query": "text", "id": made["refs"]["$t"]}),
    );
    assert_eq!(text["textPathId"], made["refs"]["$ring"]);
    assert_eq!(text["runs"][0]["text"], "$9.99");
    // The number of a key works like its name.
    let numeric = json!({"commands": [
        {"op": "create", "ref": "$other", "object": {"type": "Shape", "parentId": board}},
        {"op": "set", "id": made["refs"]["$t"], "key": vbie_schema::props::TEXT_PATH_ID, "value": "$other"}]});
    call(&mut editor, "apply_commands", numeric).unwrap();
    let unknown = json!({"commands": [{"op": "set", "id": made["refs"]["$t"], "key": "textPathId", "value": "$no"}]});
    assert!(
        call(&mut editor, "apply_commands", unknown)
            .unwrap_err()
            .contains("$no")
    );
}

/// The document's values of `key` keyed by `animation`, with their object.
fn tracks(editor: &mut Editor, key: &str) -> usize {
    query(editor, json!({"query": "animations"}))[0]["properties"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["key"] == key)
        .count()
}

fn animation(editor: &mut Editor) -> Value {
    let add = json!({"commands": [{"op": "addAnimation", "duration": 1}]});
    call(editor, "apply_commands", add).unwrap()["created"][0].clone()
}

#[test]
fn icons_and_lines_draw_on_and_an_icon_grows_in_place() {
    let mut editor = Editor::new();
    let bell = json!({"name": "Bell", "at": [200, 200], "size": 100});
    let bell = call(&mut editor, "place_icon", bell).unwrap()["id"].clone();
    let line = json!({"from": [0, 0], "to": [90, 0], "arrow": "end"});
    let line = call(&mut editor, "draw_line", line).unwrap()["id"].clone();
    let anim = animation(&mut editor);
    let before = editor.save_json();
    let preset = |preset: &str, targets: Value| json!({"animationId": anim, "targets": targets, "preset": preset, "duration": 1});
    call(
        &mut editor,
        "animate_preset",
        preset("drawOn", json!([bell, line])),
    )
    .unwrap();
    assert!(tracks(&mut editor, "end") >= 2);
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
    // A refused call leaves an open draft as it was.
    editor.begin().unwrap();
    let unknown = preset("drawOn", json!([bell, 9999]));
    assert!(call(&mut editor, "animate_preset", unknown).is_err());
    assert_eq!(editor.save_json(), before);
    editor.commit().unwrap();

    let [x, y, w, h] = bounds(&mut editor, &bell);
    let grow = json!({"commands": [{"op": "set", "id": bell, "key": "scaleX", "value": 2}, {"op": "set", "id": bell, "key": "scaleY", "value": 2}]});
    call(&mut editor, "apply_commands", grow).unwrap();
    let [gx, gy, gw, gh] = bounds(&mut editor, &bell);
    assert!(gw > w * 1.9);
    let off = |a: f64, b: f64| (a - 200.0) - (b - 200.0) / 2.0;
    assert!(off(x + w / 2.0, gx + gw / 2.0).abs() < 0.1);
    assert!(off(y + h / 2.0, gy + gh / 2.0).abs() < 0.1);
}

#[test]
fn a_clone_flipped_about_the_body_becomes_the_other_wing() {
    let mut editor = Editor::new();
    let wing = rect(&mut editor, 100.0);
    let clone = json!({"sourceId": wing, "count": 1});
    let clone = call(&mut editor, "clone_subtree", clone).unwrap();
    let twin = query(&mut editor, json!({"query": "tree"}))["children"][1]["id"].clone();
    assert!(clone.to_string().contains(&twin.to_string()));
    let flip = json!({"ids": [twin], "action": "flipHorizontal", "axis": 200});
    let out = call(&mut editor, "arrange_nodes", flip).unwrap();
    assert!(out["warning"].is_null());
    assert!(close(bounds(&mut editor, &twin)[0], 280.0));
    assert!(close(bounds(&mut editor, &json!(wing))[0], 100.0));

    // As the recipe says: the twin of a wing with a pivot turns about the mirrored pivot with the opposite sign.
    let hinged = json!({"commands": [{"op": "set", "id": wing, "key": "rotation", "value": 0.4}, {"op": "set", "id": wing, "key": "originX", "value": 10}]});
    call(&mut editor, "apply_commands", hinged).unwrap();
    let rest = json!({"commands": [{"op": "set", "id": wing, "key": "rotation", "value": 0}]});
    call(&mut editor, "apply_commands", rest).unwrap();
    let args = json!({"sourceId": wing, "count": 1});
    call(&mut editor, "clone_subtree", args).unwrap();
    let hinge = *order(&mut editor).last().unwrap();
    let args = json!({"ids": [hinge], "action": "flipHorizontal", "axis": 200});
    call(&mut editor, "arrange_nodes", args).unwrap();
    let turn = json!({"commands": [{"op": "set", "id": wing, "key": "rotation", "value": 0.5}, {"op": "set", "id": hinge, "key": "rotation", "value": -0.5}]});
    call(&mut editor, "apply_commands", turn).unwrap();
    let [x, y, w, h] = bounds(&mut editor, &json!(wing));
    let [tx, ty, tw, th] = bounds(&mut editor, &json!(hinge));
    assert!(close(tx, 400.0 - x - w) && close(ty, y) && close(tw, w) && close(th, h));

    // Keys on the layer itself keep the old side in playback: the agent is told.
    let anim = animation(&mut editor);
    let pop = json!({"animationId": anim, "targets": [twin], "preset": "popIn", "duration": 1});
    call(&mut editor, "animate_preset", pop).unwrap();
    let flip = json!({"ids": [twin], "action": "flipHorizontal"});
    let out = call(&mut editor, "arrange_nodes", flip).unwrap();
    assert!(out["warning"].as_str().unwrap().contains(&twin.to_string()));
}

#[test]
fn a_layer_of_another_artboard_is_not_flipped_about_the_wrong_box() {
    let mut editor = Editor::new();
    let here = rect(&mut editor, 10.0);
    let board = json!({"commands": [{"op": "create", "ref": "$b", "object": {"type": "Artboard", "props": {"width": 200, "height": 200},
        "children": [{"type": "Shape", "ref": "$s", "children": [{"type": "Rect", "props": {"width": 20, "height": 20}}]}]}}]});
    let made = call(&mut editor, "apply_commands", board).unwrap();
    let there = made["refs"]["$s"].clone();
    let before = editor.save_json();
    let args = json!({"ids": [here, there], "action": "flipHorizontal"});
    let error = call(&mut editor, "arrange_nodes", args).unwrap_err();
    assert!(error.contains("open artboard"), "{error}");
    assert_eq!(editor.save_json(), before);
}

#[test]
fn style_reaches_256_layers_inside_an_open_draft_or_none_of_them() {
    let mut editor = Editor::new();
    let ids: Vec<u64> = (0..257).map(|i| rect(&mut editor, i as f32)).collect();
    let paint = json!({"commands": [{"op": "create", "object": {"type": "Stroke", "parentId": ids[0], "props": {"thickness": 3},
        "children": [{"type": "SolidColor", "props": {"color": "#FF123456"}}]}}]});
    call(&mut editor, "apply_commands", paint).unwrap();
    editor.begin().unwrap();
    let before = editor.save_json();
    let mut targets = ids[1..].to_vec();
    let args = json!({"sourceId": ids[0], "targetIds": targets});
    assert_eq!(
        call(&mut editor, "copy_style", args).unwrap()["styled"],
        256
    );
    assert_eq!(editor.save_json().matches("#FF123456").count(), 257);
    editor.rollback().unwrap();
    assert_eq!(editor.save_json(), before);
    targets[255] = 99_999;
    let args = json!({"sourceId": ids[0], "targetIds": targets});
    assert!(call(&mut editor, "copy_style", args).is_err());
    assert_eq!(editor.save_json(), before);
}

#[test]
fn a_strip_covers_the_whole_animation_unless_told_otherwise() {
    let mut editor = Editor::new();
    let shape = rect(&mut editor, 0.0);
    let anim = animation(&mut editor);
    let slide = json!({"commands": [
        {"op": "setKeyframe", "animationId": anim, "id": shape, "key": "x", "time": 0, "value": 20},
        {"op": "setKeyframe", "animationId": anim, "id": shape, "key": "x", "time": 1, "value": 300}]});
    call(&mut editor, "apply_commands", slide).unwrap();
    let mut strip = |extra: Value| {
        let mut args = json!({"animation": anim, "count": 3, "width": 40, "height": 40});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        match call_tool(&mut editor, "render_strip", &args, &[]).unwrap() {
            ToolResult::Png(png) => png,
            ToolResult::Json(_) => panic!("expected PNG"),
        }
    };
    let whole = strip(json!({"from": 0, "to": 1}));
    assert_eq!(strip(json!({})), whole);
    assert_ne!(strip(json!({"to": 0})), whole);
}
