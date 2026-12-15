//! Agent tool descriptions and JSON input schemas, shared by browser and MCP hosts.

use serde_json::{Value as Json, json};

fn def(name: &str, description: &str, properties: Json, required: &[&str]) -> Json {
    json!({"name": name, "description": description, "inputSchema": {
        "type": "object", "properties": properties, "required": required,
        "additionalProperties": false,
    }})
}

pub fn tool_definitions() -> Json {
    let empty = json!({});
    let pose = json!({"animation":{"type":"integer"}, "time":{"type":"number"}});
    Json::Array(vec![
        def(
            "get_document_summary",
            "Compact document tree and animation keys",
            empty.clone(),
            &[],
        ),
        def(
            "get_selection",
            "IDs selected by the host editor",
            empty.clone(),
            &[],
        ),
        def(
            "query_nodes",
            "Scene nodes and posed bounds",
            json!({
                "typeName":{"type":"string"}, "nameContains":{"type":"string"},
                "animation":{"type":"integer"}, "time":{"type":"number"}
            }),
            &[],
        ),
        def(
            "get_animation",
            "One animation and its keyed properties",
            json!({"id":{"type":"integer"}}),
            &["id"],
        ),
        def(
            "get_state_machines",
            "State machines, layers, inputs and transitions",
            empty.clone(),
            &[],
        ),
        def(
            "get_rig",
            "Bones, skins and constraints at a pose",
            pose.clone(),
            &[],
        ),
        def(
            "render_frame",
            "Render one frame as PNG",
            json!({
                "animation":{"type":"integer"}, "time":{"type":"number"},
                "width":{"type":"integer","minimum":1,"maximum":8192},
                "height":{"type":"integer","minimum":1,"maximum":8192}
            }),
            &["width", "height"],
        ),
        def(
            "render_strip",
            "Render evenly spaced PNG frames side by side",
            json!({
                "animation":{"type":"integer"}, "from":{"type":"number"}, "to":{"type":"number"},
                "count":{"type":"integer","minimum":1,"maximum":16},
                "width":{"type":"integer","minimum":1,"maximum":8192},
                "height":{"type":"integer","minimum":1,"maximum":8192}
            }),
            &["count", "width", "height"],
        ),
        def(
            "validate",
            "Check document structure and minimum runtime",
            empty,
            &[],
        ),
        def(
            "perf_report",
            "Measure one fresh frame draw list",
            pose,
            &[],
        ),
    ])
}
