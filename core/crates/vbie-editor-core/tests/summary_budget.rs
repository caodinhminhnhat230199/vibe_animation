//! `get_document_summary` stays small enough for an agent's context on traced artwork.
#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool};

fn call(editor: &mut Editor, name: &str, args: Value) -> Value {
    match call_tool(editor, name, &args, &[]).unwrap() {
        ToolResult::Json(value) => value,
        ToolResult::Png(_) => panic!("expected JSON"),
    }
}

#[test]
fn summary_counts_path_vertices_instead_of_listing_them() {
    let mut editor = Editor::new();
    // Four traced contours of 1,000 points each, as trace_reference or import_svg produce them.
    let contour = |row: usize| {
        let points: Vec<String> = (0..1000)
            .map(|i| format!("{} {}", i % 100, row * 10 + i / 100))
            .collect();
        format!("<path d=\"M{}Z\" fill=\"#ff7a33\"/>", points.join(" L"))
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 40\">{}</svg>",
        (0..4).map(contour).collect::<String>()
    );
    call(
        &mut editor,
        "import_svg",
        json!({"svg": svg, "name": "traced"}),
    );
    let summary = call(&mut editor, "get_document_summary", json!({}));
    let text = summary.to_string();
    assert!(text.len() < 4096, "summary is {} bytes", text.len());
    let counts: Vec<u64> = text
        .match_indices("\"vertexCount\":")
        .map(|(i, _)| {
            text[i + 14..]
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    assert_eq!(counts.iter().sum::<u64>(), 4000, "{counts:?}");
    assert!(!text.contains("\"Vertex\""));

    // query_nodes still finds parts by name.
    let found = call(&mut editor, "query_nodes", json!({"nameContains": "trace"}));
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
}
