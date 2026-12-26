#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn exchange(args: &[&str], lines: &[String]) -> Vec<Value> {
    exchange_input(args, &(lines.join("\n") + "\n"))
}

fn exchange_input(args: &[&str], input: &str) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vbie"))
        .arg("mcp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn request(id: u32, method: &str, params: Value) -> String {
    json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}).to_string()
}

fn setup(version: &str) -> Vec<String> {
    vec![
        request(
            1,
            "initialize",
            json!({"protocolVersion":version,"capabilities":{},
        "clientInfo":{"name":"test","version":"1.0"}}),
        ),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string(),
    ]
}

fn tool(id: u32, name: &str, args: Value) -> String {
    request(id, "tools/call", json!({"name":name,"arguments":args}))
}

#[test]
fn stdio_lists_shared_tools_and_edits_and_renders_a_draft() {
    let mut lines = setup("2024-11-05");
    lines.extend([
        request(2, "tools/list", json!({})),
        tool(
            3,
            "create_shape",
            json!({"parentId":1,"kind":"ellipse","rect":[40,40,80,80]}),
        ),
        tool(
            4,
            "apply_commands",
            json!({"commands":[{"op":"addAnimation","duration":1}]}),
        ),
        tool(
            5,
            "add_keyframes",
            json!({"animationId":6,"keyframes":[{"id":2,"key":"x","time":0,"value":16}]}),
        ),
        tool(
            6,
            "render_frame",
            json!({"animation":6,"time":0,"width":32,"height":32}),
        ),
        tool(
            7,
            "create_shape",
            json!({"parentId":99,"kind":"ellipse","rect":[0,0,80,80]}),
        ),
        tool(8, "missing", json!({})),
    ]);
    let replies = exchange(&[], &lines);
    assert_eq!(replies.len(), 8);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2024-11-05");
    let mut expected_tools = vbie_editor_core::tools::tool_definitions()
        .as_array()
        .unwrap()
        .clone();
    expected_tools.retain(|tool| {
        !tool["name"]
            .as_str()
            .is_some_and(vbie_editor_core::tools::is_reference_tool)
    });
    assert_eq!(replies[1]["result"]["tools"], Value::Array(expected_tools));
    assert!(
        !replies[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| matches!(
                tool["name"].as_str(),
                Some("trace_reference" | "import_reference_parts")
            ))
    );
    assert_eq!(
        replies[2]["result"]["content"][0]["text"],
        r#"{"created":[2]}"#
    );
    assert_eq!(
        replies[3]["result"]["content"][0]["text"],
        r#"{"created":[6],"nextFreeId":7}"#
    );
    assert_eq!(
        replies[4]["result"]["content"][0]["text"],
        r#"{"created":[8]}"#
    );
    let image = &replies[5]["result"]["content"][0];
    assert_eq!(image["type"], "image");
    assert_eq!(image["mimeType"], "image/png");
    assert!(image["data"].as_str().unwrap().starts_with("iVBORw0KGgo"));
    assert_eq!(replies[6]["result"]["isError"], true);
    assert_eq!(replies[7]["error"]["code"], -32602);
}

#[test]
fn stdio_handles_bad_json_batches_and_oversized_frames() {
    let mut lines = setup("future-version");
    lines.extend([
        "{".into(),
        format!(
            "[{},{}]",
            request(2, "ping", json!({})),
            request(3, "unknown", json!({}))
        ),
        tool(4, "render_frame", json!({"width":1025,"height":1024})),
        " ".repeat(1024 * 1024 + 1),
    ]);
    let replies = exchange(&[], &lines);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!(replies[2][0]["result"], json!({}));
    assert_eq!(replies[2][1]["error"]["code"], -32601);
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(replies[4]["error"]["code"], -32600);
}

#[test]
fn file_tools_only_use_the_paths_granted_at_launch() {
    let dir = std::env::temp_dir().join(format!("vbie-mcp-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let input = dir.join("source.vbie.json");
    let output = dir.join("draft.vbie");
    let original = include_bytes!("../../../../fixtures/bounce.vbie.json");
    std::fs::write(&input, original).unwrap();
    // Existing output must be replaced with a complete valid file.
    std::fs::write(&output, b"previous output").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&output, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mut lines = setup("2025-03-26");
    lines.extend([
        request(2, "tools/list", json!({})),
        tool(
            3,
            "set_property",
            json!({"id":2,"key":"name","value":"Draft"}),
        ),
        tool(4, "save_document", json!({"path": input})),
        tool(5, "save_document", json!({})),
        tool(6, "open_document", json!({})),
        tool(7, "get_document_summary", json!({})),
    ]);
    let replies = exchange(
        &[
            "--file",
            input.to_str().unwrap(),
            "--save",
            output.to_str().unwrap(),
        ],
        &lines,
    );
    let names: Vec<_> = replies[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 43);
    assert!(names.contains(&"quality_report"));
    assert_eq!(
        &names[18..],
        [
            "import_svg",
            "clone_subtree",
            "measure_text",
            "get_visual_bounds",
            "layout_nodes",
            "render_state_machine",
            "verify_motion",
            "animate_preset",
            "build_interaction",
            "morph_path",
            "repeat_node",
            "particle_burst",
            "follow_through",
            "motion_blur",
            "sheen",
            "import_figma",
            "mesh_image_part",
            "draw_pixels",
            "brush_stroke",
            "place_icon",
            "draw_line",
            "arrange_nodes",
            "copy_style",
            "open_document",
            "save_document"
        ]
    );
    assert_eq!(replies[3]["error"]["code"], -32602);
    assert_eq!(
        replies[4]["result"]["content"][0]["text"],
        r#"{"saved":true}"#
    );
    assert_eq!(
        replies[5]["result"]["content"][0]["text"],
        r#"{"opened":true}"#
    );
    let summary: Value =
        serde_json::from_str(replies[6]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(summary["artboards"][0]["children"][0]["name"], "Box");
    assert_eq!(std::fs::read(&input).unwrap(), original);
    let saved = vbie_editor_core::Editor::open(&std::fs::read(&output).unwrap()).unwrap();
    assert!(saved.save_json().contains("\"Draft\""));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&output).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let saved_bytes = std::fs::read(&output).unwrap();
    let mut partial = setup("2025-03-26");
    partial.push(tool(2, "save_document", json!({})));
    let replies = exchange_input(&["--save", output.to_str().unwrap()], &partial.join("\n"));
    assert_eq!(replies.len(), 1, "an unterminated save must not run");
    assert_eq!(std::fs::read(&output).unwrap(), saved_bytes);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repeated_edits_cannot_exceed_the_session_document_budget() {
    let mut lines = setup("2025-03-26");
    lines.push(tool(2, "apply_commands", json!({"commands": (0..17).map(|_|
        json!({"op":"addShape","kind":"rect","parentId":1,"rect":[0,0,10,10]})).collect::<Vec<_>>() })));
    let tail = "x".repeat(999_990);
    for i in 0..17 {
        lines.push(tool(
            i + 3,
            "set_property",
            json!({"id":2 + i * 4,"key":"name","value":format!("name{i}:{tail}")}),
        ));
    }
    lines.push(tool(20, "query_nodes", json!({"nameContains":"name16:"})));
    let replies = exchange(&[], &lines);
    assert_eq!(replies[17]["result"]["isError"], false);
    assert_eq!(replies[18]["result"]["isError"], true);
    assert_eq!(replies[19]["result"]["content"][0]["text"], "[]");
}

#[test]
fn each_tool_call_can_copy_existing_subtrees_at_most_once() {
    let mut lines = setup("2025-03-26");
    let duplicate = json!({"op":"duplicate","ids":[2]});
    lines.extend([
        tool(
            2,
            "create_shape",
            json!({"parentId":1,"kind":"rect","rect":[0,0,10,10]}),
        ),
        tool(
            3,
            "apply_commands",
            json!({"commands":[duplicate, duplicate]}),
        ),
        tool(4, "query_nodes", json!({"typeName":"Shape"})),
        tool(5, "apply_commands", json!({"commands":[duplicate]})),
    ]);
    let replies = exchange(&[], &lines);
    assert_eq!(replies[2]["result"]["isError"], true);
    let shapes: Value =
        serde_json::from_str(replies[3]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(shapes.as_array().unwrap().len(), 1);
    assert_eq!(replies[4]["result"]["isError"], false);
}
