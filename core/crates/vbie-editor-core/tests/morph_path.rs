//! `morph_path` morphs a 4-point square into an 8-point octagon in one undo step.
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

fn path(points: &[[f32; 2]]) -> Value {
    let vertices: Vec<Value> = points
        .iter()
        .map(|[x, y]| json!({"type": "Vertex", "props": {"x": x, "y": y}}))
        .collect();
    json!({"type": "PointsPath", "props": {"closed": true}, "children": vertices})
}

#[test]
fn morphs_a_square_into_an_octagon_with_matched_samples() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let octagon: Vec<[f32; 2]> = (0..8)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            [50.0 * a.cos(), 50.0 * a.sin()]
        })
        .collect();
    let out = call(&mut editor, "apply_commands", json!({"commands": [
        {"op": "addAnimation", "ref": "$a", "name": "morph", "duration": 1},
        {"op": "create", "ref": "$shape", "object": {"type": "Shape", "parentId": board, "props": {"x": 100, "y": 100}, "children": [
            path(&[[-40.0, -40.0], [40.0, -40.0], [40.0, 40.0], [-40.0, 40.0]]),
            {"type": "Fill", "children": [{"type": "SolidColor", "props": {"color": "#FF000000"}}]}
        ]}},
        {"op": "create", "ref": "$target", "object": {"type": "Shape", "parentId": board, "props": {"opacity": 0}, "children": [path(&octagon)]}}
    ]})).unwrap();
    let doc: Value = serde_json::from_str(&editor.save_json()).unwrap();
    let paths: Vec<u64> = doc["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["type"] == "PointsPath")
        .map(|o| o["id"].as_u64().unwrap())
        .collect();
    let before = editor.save_json();
    let anim = out["refs"]["$a"].clone();

    let report = call(
        &mut editor,
        "morph_path",
        json!({"animationId": anim, "pathId": paths[0], "targetPathId": paths[1],
        "startTime": 0.2, "duration": 0.6, "samples": 16}),
    )
    .unwrap();
    assert_eq!(report["vertices"], 16);
    let doc: Value = serde_json::from_str(&editor.save_json()).unwrap();
    let vertices: Vec<&Value> = doc["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["type"] == "Vertex" && o["parentId"] == paths[0])
        .collect();
    assert_eq!(vertices.len(), 16);
    // The first sample starts at the square's first corner; every sample lies on the square.
    assert_eq!(
        (
            vertices[0]["x"].as_f64().unwrap(),
            vertices[0]["y"].as_f64().unwrap()
        ),
        (-40.0, -40.0)
    );
    assert!(vertices.iter().all(|v| {
        let (x, y) = (v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap());
        (x.abs() - 40.0).abs() < 1e-3 || (y.abs() - 40.0).abs() < 1e-3
    }));
    let animation = call(&mut editor, "get_animation", json!({"id": anim})).unwrap();
    let tracks = animation["properties"].as_array().unwrap();
    assert_eq!(tracks.len(), 32);
    for track in tracks {
        let frames = track["keyframes"].as_array().unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!((frames[0]["time"].as_f64().unwrap() * 10.0).round(), 2.0);
        assert_eq!((frames[1]["time"].as_f64().unwrap() * 10.0).round(), 8.0);
    }
    // Every end point lies on the octagon (within the resampling error).
    let ends: Vec<f64> = tracks
        .iter()
        .map(|t| t["keyframes"][1]["value"].as_f64().unwrap())
        .collect();
    for pair in ends.chunks(2) {
        let r = (pair[0].powi(2) + pair[1].powi(2)).sqrt();
        assert!((46.0..=50.01).contains(&r), "radius {r}");
    }
    editor
        .draw(Some(anim.as_u64().unwrap() as u32), 0.5)
        .unwrap();
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
    assert!(
        call(
            &mut editor,
            "morph_path",
            json!({"animationId": anim, "pathId": paths[0], "targetPathId": board, "duration": 1})
        )
        .is_err()
    );
    assert_eq!(editor.save_json(), before);
}
