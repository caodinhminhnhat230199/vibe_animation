#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool, tool_definitions};
use vbie_raster::Pixmap;

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn data(editor: &mut Editor, name: &str, args: Value, selection: &[u32]) -> Value {
    match call_tool(editor, name, &args, selection).unwrap() {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!("expected JSON from {name}"),
    }
}

#[test]
fn read_and_check_tools_share_core_queries() {
    let defs = tool_definitions();
    let names: Vec<_> = defs
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "get_document_summary",
            "get_selection",
            "query_nodes",
            "get_animation",
            "get_state_machines",
            "get_rig",
            "render_frame",
            "render_strip",
            "validate",
            "perf_report"
        ]
    );
    assert!(
        defs.as_array()
            .unwrap()
            .iter()
            .all(|d| d["inputSchema"].is_object())
    );
    assert_eq!(defs[3]["inputSchema"]["properties"]["id"]["minimum"], 0);
    assert_eq!(
        defs[3]["inputSchema"]["properties"]["id"]["maximum"],
        u32::MAX
    );
    assert_eq!(defs[3]["inputSchema"]["required"], json!(["id"]));
    assert_eq!(defs[3]["inputSchema"]["additionalProperties"], false);

    let mut editor = open("bounce");
    assert_eq!(
        data(&mut editor, "get_selection", json!({}), &[2, 99]),
        json!({"ids":[2]})
    );
    let summary = data(&mut editor, "get_document_summary", json!({}), &[]);
    assert_eq!(summary["artboards"][0]["children"][0]["name"], "Box");
    let nodes = data(
        &mut editor,
        "query_nodes",
        json!({"typeName":"shape","nameContains":"BOX"}),
        &[],
    );
    assert_eq!(
        nodes,
        json!([{"id":2,"type":"Shape","name":"Box","parentId":1,
        "bounds":[50.0,15.0,100.0,50.0]}])
    );
    assert_eq!(
        data(&mut editor, "get_animation", json!({"id":6}), &[])["name"],
        "Bounce"
    );
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);
    assert_eq!(
        data(
            &mut editor,
            "perf_report",
            json!({"animation":6,"time":0.5}),
            &[]
        )["drawListBytes"],
        114
    );
    assert_eq!(
        data(&mut open("button"), "get_state_machines", json!({}), &[])
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        data(&mut open("rig-ik"), "get_rig", json!({}), &[])["bones"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
}

#[test]
fn see_tools_return_png_and_reject_bad_arguments() {
    let mut editor = open("bounce");
    let frame = call_tool(
        &mut editor,
        "render_frame",
        &json!({"animation":6,"time":0.5,"width":20,"height":10}),
        &[],
    )
    .unwrap();
    let ToolResult::Png(png) = frame else {
        panic!("expected PNG")
    };
    assert_eq!(Pixmap::decode_png(&png).unwrap().width(), 20);
    let strip = call_tool(
        &mut editor,
        "render_strip",
        &json!({"animation":6,"from":0,"to":1,"count":3,"width":20,"height":10}),
        &[],
    )
    .unwrap();
    let ToolResult::Png(png) = strip else {
        panic!("expected PNG")
    };
    assert_eq!(
        (
            Pixmap::decode_png(&png).unwrap().width(),
            Pixmap::decode_png(&png).unwrap().height()
        ),
        (62, 10)
    );
    assert_eq!(
        call_tool(
            &mut editor,
            "render_strip",
            &json!({"count":17,"width":20,"height":10}),
            &[]
        )
        .unwrap_err()
        .code(),
        "render"
    );
    assert_eq!(
        call_tool(&mut editor, "unknown", &json!({}), &[])
            .unwrap_err()
            .code(),
        "badQuery"
    );
    assert_eq!(
        call_tool(&mut editor, "get_animation", &json!({"id":99}), &[])
            .unwrap_err()
            .code(),
        "notAnimation"
    );
    assert_eq!(
        call_tool(
            &mut editor,
            "get_document_summary",
            &json!({"query":"tree"}),
            &[]
        )
        .unwrap_err()
        .code(),
        "badQuery"
    );
    assert_eq!(
        call_tool(&mut editor, "get_selection", &json!({}), &vec![1; 1025])
            .unwrap_err()
            .code(),
        "badQuery"
    );
}

#[test]
fn tool_arguments_are_bounded_before_cloning() {
    let mut editor = Editor::new();
    let oversized = json!({"nameContains": "x".repeat(1024 * 1024)});
    assert_eq!(
        call_tool(&mut editor, "query_nodes", &oversized, &[])
            .unwrap_err()
            .code(),
        "badQuery"
    );
    let mut deep = json!(null);
    for _ in 0..65 {
        deep = json!([deep]);
    }
    assert_eq!(
        call_tool(&mut editor, "get_animation", &deep, &[])
            .unwrap_err()
            .code(),
        "badQuery"
    );
}

#[test]
fn validate_reports_an_invalid_draft_without_committing_it() {
    let mut editor = open("bounce");
    editor.begin().unwrap();
    editor
        .apply(
            &vbie_editor_core::parse_commands(
                r#"[{"op":"create","object":{"type":"Rect","parentId":2}}]"#,
            )
            .unwrap(),
        )
        .unwrap();
    let report = data(&mut editor, "validate", json!({}), &[]);
    assert_eq!(report["valid"], false);
    assert_eq!(report["issues"].as_array().unwrap().len(), 1);
    editor.rollback().unwrap();
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);
}
