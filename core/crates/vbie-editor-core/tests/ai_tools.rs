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
            "apply_commands",
            "create_shape",
            "set_property",
            "add_keyframes",
            "set_interpolation",
            "create_state_machine",
            "add_transition",
            "validate",
            "perf_report",
            "quality_report",
            "import_svg",
            "trace_reference",
            "analyze_reference",
            "import_reference_parts",
            "rig_character",
            "import_reference_svg",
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
    let command_input = &defs[8]["inputSchema"];
    fn check_local_refs(value: &Value, root: &Value) {
        if let Some(reference) = value.get("$ref").and_then(Value::as_str) {
            let path = reference.strip_prefix('#').unwrap();
            assert!(
                root.pointer(path).is_some(),
                "unresolved schema reference {reference}"
            );
        }
        match value {
            Value::Array(items) => items.iter().for_each(|item| check_local_refs(item, root)),
            Value::Object(items) => items.values().for_each(|item| check_local_refs(item, root)),
            _ => {}
        }
    }
    check_local_refs(command_input, command_input);
    // Refs resolve against the tool's whole input schema, where a provider resolves them.
    let interpolation = &defs[12]["inputSchema"]["properties"]["interpolation"];
    check_local_refs(interpolation, &defs[12]["inputSchema"]);
    assert!(interpolation.to_string().contains("x1"));
    assert!(interpolation.to_string().contains("stiffness"));
    let cubic = interpolation["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|variant| variant["properties"]["type"]["const"] == "cubic")
        .unwrap();
    assert_eq!(cubic["required"], json!(["type", "x1", "y1", "x2", "y2"]));
    assert!(
        serde_json::from_value::<vbie_editor_core::Interpolation>(json!({"type":"cubic"})).is_err()
    );
    assert!(
        serde_json::from_value::<vbie_editor_core::Interpolation>(json!({
            "type":"cubic","x1":0.2,"y1":0.1,"x2":0.8,"y2":1.0
        }))
        .is_ok()
    );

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
fn svg_import_tool_preserves_named_parts_and_joins_the_draft_transaction() {
    let mut editor = open("button");
    let before = editor.document().clone();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30">
        <g id="head"><rect id="face" width="12" height="12"/></g>
        <g id="tail"><path id="tip" d="M 16 12 L 30 8 L 27 17 Z"/></g>
    </svg>"#;
    editor.begin().unwrap();
    let oversized = json!({"svg":" ".repeat(65_537),"name":"Cat"});
    assert_eq!(
        call_tool(&mut editor, "import_svg", &oversized, &[])
            .unwrap_err()
            .to_string(),
        "cannot read SVG: agent SVG exceeds 64 KiB"
    );
    assert_eq!(editor.document(), &before);
    let reused = json!({
        "svg": r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:s="http://www.w3.org/2000/svg" width="40" height="30"><defs><rect id="part" width="8" height="8"/></defs><s:use href="#part"/></svg>"##,
        "name":"Cat"
    });
    assert!(matches!(
        call_tool(&mut editor, "import_svg", &reused, &[]),
        Err(vbie_editor_core::EditError::BadSvg(message)) if message.contains("<use>")
    ));
    assert_eq!(editor.document(), &before);
    let imported = data(
        &mut editor,
        "import_svg",
        json!({"svg":svg,"name":"Cat","at":[5,6]}),
        &[],
    );
    assert_eq!(
        imported["report"],
        json!({"width":40.0,"height":30.0,"paths":2,"skipped":{}})
    );
    let root = imported["id"].as_u64().unwrap();
    let groups = data(&mut editor, "query_nodes", json!({"typeName":"Group"}), &[]);
    for name in ["Cat", "head", "tail"] {
        assert!(
            groups
                .as_array()
                .unwrap()
                .iter()
                .any(|node| node["name"] == name),
            "{groups}"
        );
    }
    data(
        &mut editor,
        "set_property",
        json!({"id":root,"key":"x","value":7}),
        &[],
    );
    let after = editor.document().clone();
    editor.commit().unwrap();
    editor.undo().unwrap();
    assert_eq!(editor.document(), &before);
    editor.redo().unwrap();
    assert_eq!(editor.document(), &after);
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
    assert_eq!(
        call_tool(
            &mut editor,
            "apply_commands",
            &json!({"commands":vec![json!({"op":"delete","id":1});1025]}),
            &[]
        )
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

#[test]
fn edit_tools_use_atomic_command_batches_and_one_undo_step() {
    let mut editor = Editor::new();
    let created = data(
        &mut editor,
        "create_shape",
        json!({
            "parentId":1,"kind":"rect","rect":[10,20,80,40]
        }),
        &[],
    );
    assert_eq!(created, json!({"created":[2]}));
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);
    assert_eq!(
        data(
            &mut editor,
            "set_property",
            json!({
                "id":2,"key":"name","value":"Agent shape"
            }),
            &[]
        ),
        json!({"created":[]})
    );
    assert_eq!(
        editor.query(&vbie_editor_core::Query::Tree).unwrap()["children"][0]["name"],
        "Agent shape"
    );
    assert!(editor.undo().unwrap());
    assert_eq!(
        editor.query(&vbie_editor_core::Query::Tree).unwrap()["children"][0]["name"],
        "Rectangle 1"
    );

    let before = editor.save_json();
    let error = call_tool(
        &mut editor,
        "apply_commands",
        &json!({"commands":[
            {"op":"set","id":2,"key":"name","value":"temporary"},
            {"op":"set","id":99,"key":"name","value":"invalid"}
        ]}),
        &[],
    )
    .unwrap_err();
    assert_eq!(error.code(), "unknownId");
    assert_eq!(editor.save_json(), before);
    let nested = vec![json!({"op":"set","id":2,"key":"name","value":"x"}); 257];
    let error = call_tool(
        &mut editor,
        "apply_commands",
        &json!({"commands":[
            {"op":"keyed","animationId":999,"time":0,"commands":nested}
        ]}),
        &[],
    )
    .unwrap_err();
    assert_eq!(error.code(), "badCommand");
    let children = vec![json!({"type":"Group"}); 257];
    let error = call_tool(
        &mut editor,
        "apply_commands",
        &json!({"commands":[
            {"op":"create","object":{"type":"Group","parentId":1,"children":children}}
        ]}),
        &[],
    )
    .unwrap_err();
    assert_eq!(error.code(), "badCommand");
}

#[test]
fn animation_and_state_machine_edit_tools_are_undoable() {
    let mut editor = open("bounce");
    assert_eq!(
        data(
            &mut editor,
            "add_keyframes",
            json!({
                "animationId":6,"keyframes":[{"id":2,"key":"x","time":0.25,"value":80}]
            }),
            &[]
        ),
        json!({"created":[15]})
    );
    let props = data(&mut editor, "get_animation", json!({"id":6}), &[])["properties"].clone();
    let key_id = props
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "x")
        .unwrap()["keyframes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["time"] == 0.25)
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    assert_eq!(
        data(
            &mut editor,
            "set_interpolation",
            json!({
                "ids":[key_id],"interpolation":{"type":"hold"}
            }),
            &[]
        ),
        json!({"created":[]})
    );
    assert_eq!(
        data(
            &mut editor,
            "create_state_machine",
            json!({"name":"Agent Machine"}),
            &[]
        )["created"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        data(&mut editor, "get_state_machines", json!({}), &[])[0]["name"],
        "Agent Machine"
    );
    assert!(editor.undo().unwrap());
    assert!(
        data(&mut editor, "get_state_machines", json!({}), &[])
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn transition_tool_uses_existing_states_and_draft_commits_once() {
    let mut editor = Editor::new();
    editor.begin().unwrap();
    data(
        &mut editor,
        "create_state_machine",
        json!({"name":"Flow"}),
        &[],
    );
    data(
        &mut editor,
        "apply_commands",
        json!({"commands":[
            {"op":"addAnimation","name":"Idle","duration":1}
        ]}),
        &[],
    );
    let animation_id =
        data(&mut editor, "get_document_summary", json!({}), &[])["animations"][0]["id"]
            .as_u64()
            .unwrap();
    let machine = data(&mut editor, "get_state_machines", json!({}), &[])[0].clone();
    let layer_id = machine["layers"][0]["id"].as_u64().unwrap();
    let entry_id = machine["layers"][0]["states"][0]["id"].as_u64().unwrap();
    let state = data(&mut editor, "apply_commands", json!({"commands":[
        {"op":"addState","layerId":layer_id,"kind":"animation","x":300,"y":80,"animationId":animation_id}
    ]}), &[])["created"][0].as_u64().unwrap();
    let transition = data(
        &mut editor,
        "add_transition",
        json!({
            "fromId":entry_id,"toId":state,"duration":0.2
        }),
        &[],
    );
    assert_eq!(transition["created"].as_array().unwrap().len(), 1);
    assert_eq!(
        data(&mut editor, "get_state_machines", json!({}), &[])[0]["layers"][0]["transitions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    editor.commit().unwrap();
    assert!(editor.undo().unwrap());
    assert!(
        data(&mut editor, "get_state_machines", json!({}), &[])
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(!editor.undo().unwrap());
}

#[test]
fn reference_tools_trace_and_import_parts_within_draft_transaction() {
    use vbie_editor_core::tools::{call_reference_tool, is_reference_tool};

    assert!(is_reference_tool("trace_reference"));
    assert!(is_reference_tool("import_reference_parts"));
    assert!(!is_reference_tool("import_svg"));
    assert!(!is_reference_tool("apply_commands"));

    let mut image = Pixmap::new(24, 12).unwrap();
    for y in 2..10 {
        for x in 2..10 {
            let at = (y * 24 + x) * 4;
            image.data_mut()[at..at + 4].copy_from_slice(&[255, 80, 20, 255]);
        }
    }
    let png = image.encode_png().unwrap();

    let mut editor = Editor::new();
    editor.begin().unwrap();
    let traced = match call_reference_tool(
        &mut editor,
        "trace_reference",
        &json!({ "name": "Cat", "colors": 4 }),
        &png,
    )
    .unwrap()
    {
        ToolResult::Json(v) => v,
        ToolResult::Png(_) => panic!("expected json"),
    };
    assert!(traced["id"].as_u64().unwrap() > 1);
    assert!(traced["report"]["paths"].as_u64().unwrap() >= 1);
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);

    let parted = match call_reference_tool(
        &mut editor,
        "import_reference_parts",
        &json!({
            "name": "Rig",
            "regions": [{
                "name": "body",
                "outline": [[0.08, 0.15], [0.45, 0.15], [0.45, 0.85], [0.08, 0.85]],
                "pivot": [0.25, 0.5]
            }]
        }),
        &png,
    )
    .unwrap()
    {
        ToolResult::Json(v) => v,
        ToolResult::Png(_) => panic!("expected json"),
    };
    assert_eq!(parted["parts"][0]["name"], "body");
    assert!(parted["parts"][0]["boneId"].as_u64().is_some());
    assert!(parted["parts"][0]["imageId"].as_u64().is_some());

    assert!(call_reference_tool(&mut editor, "other", &json!({}), &png).is_err());
    assert!(call_reference_tool(&mut editor, "trace_reference", &json!({}), &png).is_err());
    assert!(
        call_reference_tool(
            &mut editor,
            "trace_reference",
            &json!({ "name": "Bad", "colors": 4 }),
            b"not-an-image"
        )
        .is_err()
    );

    editor.rollback().unwrap();
    assert!(
        editor.query(&vbie_editor_core::Query::Tree).unwrap()["children"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn apply_commands_supports_symbolic_refs_and_structured_error_diagnostics() {
    let mut editor = Editor::new();
    let res = data(
        &mut editor,
        "apply_commands",
        json!({
            "commands": [
                {
                    "op": "create",
                    "object": {
                        "type": "Group",
                        "ref": "$btn",
                        "parentId": 1,
                        "props": { "name": "Btn_Ok", "x": 100, "y": 80 },
                        "children": [
                            {
                                "type": "Shape",
                                "id": "$bg",
                                "props": { "name": "Bg" },
                                "children": [
                                    { "type": "Rect", "ref": "$rect", "props": { "width": 160, "height": 48 } },
                                    { "type": "Fill", "children": [
                                        { "type": "SolidColor", "ref": "$fill", "props": { "color": "#FF22AAFF" } }
                                    ]}
                                ]
                            }
                        ]
                    }
                },
                { "op": "set", "id": "$rect", "key": "cornerRadius", "value": 12 },
                { "op": "addAnimation", "ref": "$anim", "name": "Hover", "duration": 0.4 },
                { "op": "setKeyframe", "animationId": "$anim", "id": "$btn", "key": "x", "time": 0.0, "value": 100 },
                { "op": "setKeyframe", "animationId": "$anim", "id": "$btn", "key": "x", "time": 0.4, "value": 112 }
            ]
        }),
        &[],
    );
    let refs = res["refs"].as_object().unwrap();
    let btn_id = refs["$btn"].as_u64().unwrap();
    let bg_id = refs["$bg"].as_u64().unwrap();
    let rect_id = refs["$rect"].as_u64().unwrap();
    let fill_id = refs["$fill"].as_u64().unwrap();
    let anim_id = refs["$anim"].as_u64().unwrap();
    assert!(
        btn_id > 1 && bg_id > btn_id && rect_id > bg_id && fill_id > rect_id && anim_id > fill_id
    );
    assert!(res["nextFreeId"].as_u64().unwrap() > anim_id);
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);

    // Duplicate symbolic ref in one batch is rejected atomically.
    let before = editor.save_json();
    let dup_ref_err = call_tool(
        &mut editor,
        "apply_commands",
        &json!({
            "commands": [
                { "op": "addShape", "ref": "$dup", "parentId": 1, "kind": "rect", "rect": [0, 0, 20, 20] },
                { "op": "addShape", "ref": "$dup", "parentId": 1, "kind": "rect", "rect": [10, 10, 20, 20] }
            ]
        }),
        &[],
    )
    .unwrap_err();
    assert_eq!(dup_ref_err.code(), "badCommand");
    assert!(dup_ref_err.to_string().contains("$dup"), "{dup_ref_err}");
    assert!(dup_ref_err.to_string().contains("op #1"), "{dup_ref_err}");
    assert_eq!(editor.save_json(), before);

    // Unknown symbolic ref is rejected atomically with op index.
    let unknown_ref_err = call_tool(
        &mut editor,
        "apply_commands",
        &json!({
            "commands": [
                { "op": "set", "id": "$missing", "key": "x", "value": 5 }
            ]
        }),
        &[],
    )
    .unwrap_err();
    assert_eq!(unknown_ref_err.code(), "badCommand");
    assert!(
        unknown_ref_err.to_string().contains("$missing"),
        "{unknown_ref_err}"
    );
    assert_eq!(editor.save_json(), before);

    // Duplicate numeric ID error reports op index, conflicting object info, and nextFreeId.
    let dup_id_err = call_tool(
        &mut editor,
        "apply_commands",
        &json!({
            "commands": [
                { "op": "set", "id": btn_id, "key": "x", "value": 120 },
                { "op": "create", "object": { "type": "Group", "id": btn_id, "parentId": 1, "props": { "name": "Clash" } } }
            ]
        }),
        &[],
    )
    .unwrap_err();
    assert_eq!(dup_id_err.code(), "duplicateId");
    let msg = dup_id_err.to_string();
    assert!(msg.contains("op #1"), "{msg}");
    assert!(msg.contains("Btn_Ok"), "{msg}");
    assert!(msg.contains("nextFreeId"), "{msg}");
    assert_eq!(editor.save_json(), before);

    // Mixed explicit numeric ID + $ref avoids colliding with explicit future ID; keyed resolves $ref.
    let explicit_id = res["nextFreeId"].as_u64().unwrap();
    let mixed = data(
        &mut editor,
        "apply_commands",
        json!({
            "commands": [
                { "op": "create", "object": { "type": "Group", "ref": "$first", "parentId": 1, "props": { "name": "First" } } },
                { "op": "create", "object": { "type": "Group", "id": explicit_id, "parentId": 1, "props": { "name": "ExplicitNext" } } },
                { "op": "keyed", "animationId": anim_id, "time": 0.2, "commands": [
                    { "op": "set", "id": "$first", "key": "x", "value": 42 }
                ] }
            ]
        }),
        &[],
    );
    assert_ne!(mixed["refs"]["$first"].as_u64().unwrap(), explicit_id);

    // Invalid ref syntax, ref on non-creating command, and conflicting ref/id are rejected.
    for bad in [
        json!({ "commands": [{ "op": "addShape", "ref": "$bad name", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10] }] }),
        json!({ "commands": [{ "op": "set", "ref": "$noop", "id": btn_id, "key": "x", "value": 1 }] }),
        json!({ "commands": [{ "op": "create", "object": { "type": "Group", "ref": "$a", "id": "$b", "parentId": 1 } }] }),
        json!({ "commands": [{ "op": "keyed", "animationId": anim_id, "time": 0.1, "commands": [{ "op": "addShape", "ref": "$nested", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10] }] }] }),
    ] {
        assert_eq!(
            call_tool(&mut editor, "apply_commands", &bad, &[])
                .unwrap_err()
                .code(),
            "badCommand"
        );
    }
}

#[test]
fn clone_subtree_clones_with_overrides_enforces_budget_and_undoes_in_one_step() {
    let mut editor = Editor::new();
    let created = data(
        &mut editor,
        "apply_commands",
        json!({
            "commands": [
                {
                    "op": "create",
                    "object": {
                        "type": "Group",
                        "ref": "$tpl",
                        "parentId": 1,
                        "props": { "name": "Btn_Template", "x": 100, "y": 60 },
                        "children": [
                            {
                                "type": "Shape",
                                "props": { "name": "Glow", "effectMode": "glow", "effectRadius": 8, "effectColor": "#FF00E5FF" },
                                "children": [
                                    { "type": "Rect", "props": { "width": 160, "height": 48, "cornerRadius": 12 } },
                                    { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#FF112233" } }] },
                                    { "type": "Stroke", "props": { "thickness": 2 }, "children": [{ "type": "SolidColor", "props": { "color": "#FF00E5FF" } }] }
                                ]
                            }
                        ]
                    }
                }
            ]
        }),
        &[],
    );
    let tpl_id = created["refs"]["$tpl"].as_u64().unwrap();
    let before = editor.save_json();

    let cloned = data(
        &mut editor,
        "clone_subtree",
        json!({
            "sourceId": tpl_id,
            "count": 3,
            "overrides": [
                { "name": "Btn_Search", "x": 300, "y": 60, "fillColor": "#FF441144", "strokeColor": "#FFFF33CC", "effectColor": "#FFFF33CC" },
                { "name": "Btn_Settings", "x": 100, "y": 140, "opacity": 0.85 },
                { "name": "Btn_BuyNow", "x": 300, "y": 140, "byName": { "Glow": { "effectRadius": 14 } } }
            ]
        }),
        &[],
    );
    let roots = cloned["roots"].as_array().unwrap();
    assert_eq!(roots.len(), 3);
    assert_eq!(cloned["createdCount"].as_u64().unwrap(), 21); // 7 objects * 3 clones
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);

    let summary = data(&mut editor, "get_document_summary", json!({}), &[]);
    let children = summary["artboards"][0]["children"].as_array().unwrap();
    assert_eq!(children.len(), 4);
    assert_eq!(children[1]["name"], "Btn_Search");
    assert_eq!(children[1]["x"], 300);
    assert_eq!(children[1]["children"][0]["effectColor"], "#FFFF33CC");
    assert_eq!(
        children[1]["children"][0]["children"][1]["children"][0]["color"],
        "#FF441144"
    );
    assert_eq!(
        children[1]["children"][0]["children"][2]["children"][0]["color"],
        "#FFFF33CC"
    );
    assert_eq!(children[2]["name"], "Btn_Settings");
    assert_eq!(children[3]["children"][0]["effectRadius"], 14);

    // One single undo restores all 3 clones.
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);

    // Hostile count (>32 or >1024 nodes) rejected cleanly.
    assert_eq!(
        call_tool(
            &mut editor,
            "clone_subtree",
            &json!({"sourceId": tpl_id, "count": 33}),
            &[]
        )
        .unwrap_err()
        .code(),
        "badQuery"
    );
    assert_eq!(
        call_tool(
            &mut editor,
            "clone_subtree",
            &json!({"sourceId": tpl_id, "count": 0}),
            &[]
        )
        .unwrap_err()
        .code(),
        "badCommand"
    );
}

#[test]
fn measure_text_visual_bounds_and_layout_nodes_prevent_overlap() {
    let mut text_ed = open("text");
    let measured = data(
        &mut text_ed,
        "measure_text",
        json!({ "text": "THANK YOU", "fontSize": 18 }),
        &[],
    );
    assert_eq!(measured["measuredWithFont"], true);
    assert!(measured["width"].as_f64().unwrap() > 40.0);
    assert!(measured["height"].as_f64().unwrap() > 14.0);

    // Fallback measurement works even on an empty document without fonts.
    let mut editor = Editor::new();
    let fallback = data(
        &mut editor,
        "measure_text",
        json!({ "text": "LOG IN", "fontSize": 16 }),
        &[],
    );
    assert_eq!(fallback["measuredWithFont"], false);
    assert!(fallback["width"].as_f64().unwrap() > 20.0);

    // Create overlapping icon + label, then stackH with gap 12 to separate cleanly.
    let icon = data(
        &mut editor,
        "create_shape",
        json!({"parentId":1,"kind":"rect","rect":[50,50,24,24]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    let label = data(
        &mut editor,
        "create_shape",
        json!({"parentId":1,"kind":"rect","rect":[50,56,90,14]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    let before = editor.save_json();

    let stacked = data(
        &mut editor,
        "layout_nodes",
        json!({ "ids": [icon, label], "mode": "stackH", "gap": 12, "align": "centerY" }),
        &[],
    );
    assert_eq!(stacked["moved"].as_array().unwrap().len(), 2);

    let bounds = data(
        &mut editor,
        "get_visual_bounds",
        json!({ "ids": [icon, label] }),
        &[],
    );
    let b0 = &bounds["bounds"][0];
    let b1 = &bounds["bounds"][1];
    let icon_right = b0["x"].as_f64().unwrap() + b0["width"].as_f64().unwrap();
    let label_left = b1["x"].as_f64().unwrap();
    assert!(
        (label_left - icon_right - 12.0).abs() < 0.05,
        "bounds={bounds}"
    );
    assert!((b0["centerY"].as_f64().unwrap() - b1["centerY"].as_f64().unwrap()).abs() < 0.05);

    // Single undo restores pre-layout positions.
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);

    // Grid layout centered in artboard + distribute + align
    let c3 = data(
        &mut editor,
        "create_shape",
        json!({"parentId":1,"kind":"rect","rect":[0,0,60,30]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    let c4 = data(
        &mut editor,
        "create_shape",
        json!({"parentId":1,"kind":"rect","rect":[0,0,60,30]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    data(
        &mut editor,
        "layout_nodes",
        json!({ "ids": [icon, label, c3, c4], "mode": "grid", "columns": 2, "gap": 16, "rowGap": 20, "align": "center" }),
        &[],
    );
    let grid_bounds = data(
        &mut editor,
        "get_visual_bounds",
        json!({ "ids": [icon, label, c3, c4] }),
        &[],
    );
    let union = &grid_bounds["union"];
    assert!(
        (union["centerX"].as_f64().unwrap() - 200.0).abs() < 0.2,
        "{union}"
    );
    assert!(
        (union["centerY"].as_f64().unwrap() - 200.0).abs() < 0.2,
        "{union}"
    );

    // Also verify align, stackV, distribute, and centerInArtboard
    data(
        &mut editor,
        "layout_nodes",
        json!({ "ids": [icon, label, c3], "mode": "stackV", "gap": 8, "align": "left" }),
        &[],
    );
    data(
        &mut editor,
        "layout_nodes",
        json!({ "ids": [icon, label, c3], "mode": "distribute", "align": "y" }),
        &[],
    );
    data(
        &mut editor,
        "layout_nodes",
        json!({ "ids": [icon, label], "mode": "align", "align": "top" }),
        &[],
    );
    data(
        &mut editor,
        "layout_nodes",
        json!({ "ids": [icon], "mode": "centerInArtboard" }),
        &[],
    );
    let centered = data(
        &mut editor,
        "get_visual_bounds",
        json!({ "ids": [icon] }),
        &[],
    );
    assert!((centered["bounds"][0]["centerX"].as_f64().unwrap() - 200.0).abs() < 0.2);
    assert!((centered["bounds"][0]["centerY"].as_f64().unwrap() - 200.0).abs() < 0.2);
}

#[test]
fn render_state_machine_and_animate_preset_verify_interactive_and_staggered_motion() {
    let mut btn = open("button");
    let strip = call_tool(
        &mut btn,
        "render_state_machine",
        &json!({
            "machine": "Button",
            "width": 64,
            "height": 48,
            "steps": [
                { "kind": "advance", "dt": 0.05 },
                { "kind": "pointer", "event": "move", "x": 32, "y": 24, "dt": 0.1 },
                { "kind": "pointer", "event": "down", "x": 32, "y": 24, "dt": 0.1 }
            ]
        }),
        &[],
    )
    .unwrap();
    let ToolResult::Png(png) = strip else {
        panic!("expected PNG from render_state_machine");
    };
    let pix = Pixmap::decode_png(&png).unwrap();
    assert_eq!((pix.width(), pix.height()), (64 * 3 + 2, 48));
    // First frame (Idle) and third frame (Pressed) must differ visibly.
    let stride = pix.width() as usize * 4;
    let mut diff_bytes = 0usize;
    for y in 0..48usize {
        let a = &pix.data()[y * stride..y * stride + 64 * 4];
        let c = &pix.data()[y * stride + (64 * 2 + 2) * 4..y * stride + (64 * 3 + 2) * 4];
        for (pa, pc) in a.iter().zip(c.iter()) {
            if pa.abs_diff(*pc) > 4 {
                diff_bytes += 1;
            }
        }
    }
    assert!(
        diff_bytes > 50,
        "expected visible Idle vs Pressed diff, got {diff_bytes}"
    );

    // Hostile step count (>16) rejected.
    assert_eq!(
        call_tool(
            &mut btn,
            "render_state_machine",
            &json!({
                "width": 32,
                "height": 32,
                "steps": vec![json!({"kind":"advance","dt":0.05}); 17]
            }),
            &[],
        )
        .unwrap_err()
        .code(),
        "render"
    );

    // animate_preset creates staggered cubic/spring keyframes in 1 undo step.
    let mut editor = Editor::new();
    let s1 = data(
        &mut editor,
        "create_shape",
        json!({"parentId":1,"kind":"rect","rect":[40,40,60,30]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    let s2 = data(
        &mut editor,
        "create_shape",
        json!({"parentId":1,"kind":"rect","rect":[120,40,60,30]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    let anim = data(
        &mut editor,
        "apply_commands",
        json!({"commands":[{"op":"addAnimation","name":"Intro","duration":1.2}]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    let before = editor.save_json();

    let applied = data(
        &mut editor,
        "animate_preset",
        json!({
            "animationId": anim,
            "targets": [s1, s2],
            "preset": "popIn",
            "startTime": 0.0,
            "duration": 0.5,
            "stagger": 0.15,
            "intensity": 1.2
        }),
        &[],
    );
    assert!(applied["createdKeyframes"].as_u64().unwrap() >= 10);
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);
    let anim_info = data(&mut editor, "get_animation", json!({"id": anim}), &[]);
    let props = anim_info["properties"].as_array().unwrap();
    assert!(
        props.len() >= 4,
        "expected scaleX/scaleY/opacity properties on both targets: {anim_info}"
    );
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);

    // Exercise every remaining motion preset (fadeIn, slideUp, pulseGlow, hoverLift, pressSquish, borderSweep).
    let stroked = data(
        &mut editor,
        "apply_commands",
        json!({"commands":[{"op":"create","object":{"type":"Shape","parentId":1,"children":[
            {"type":"Rect","props":{"width":80,"height":40}},
            {"type":"Stroke","props":{"thickness":2},"children":[
                {"type":"SolidColor","props":{"color":"#FF00DFFF"}},
                {"type":"TrimPath","props":{"start":0,"end":1,"offset":0}}
            ]}
        ]}}]}),
        &[],
    )["created"][0]
        .as_u64()
        .unwrap();
    for preset in [
        "fadeIn",
        "slideUp",
        "pulseGlow",
        "hoverLift",
        "pressSquish",
        "borderSweep",
    ] {
        let target = if preset == "borderSweep" { stroked } else { s1 };
        let res = data(
            &mut editor,
            "animate_preset",
            json!({
                "animationId": anim,
                "targets": [target],
                "preset": preset,
                "startTime": 0.0,
                "duration": 0.5,
                "intensity": 1.0
            }),
            &[],
        );
        assert!(
            res["createdKeyframes"].as_u64().unwrap() > 0,
            "{preset}: {res}"
        );
        assert!(editor.undo().unwrap());
    }
}

fn open_on_second_board(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut fixture: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let objects = fixture["objects"].as_array_mut().unwrap();
    let mut first = objects[0].clone();
    first["id"] = json!(10_000);
    objects.insert(0, first);
    let mut editor = Editor::open(&serde_json::to_vec(&fixture).unwrap()).unwrap();
    editor.set_active_artboard(Some(1)).unwrap();
    editor
}

#[test]
fn motion_verification_accepts_exact_sample_times_and_reports_jumps() {
    let mut editor = open_on_second_board("bounce");
    let before = editor.document().clone();
    let input =
        json!({"animation":6,"times":[0.0,0.0,0.5],"width":64,"height":64,"thresholdPermille":0});
    let report = data(&mut editor, "verify_motion", input.clone(), &[]);
    assert_eq!(report["frames"], 3);
    assert_eq!(report["deltasPermille"][0], 0);
    assert_eq!(
        report["jumps"],
        json!([{"from":1,"to":2,"deltaPermille":report["deltasPermille"][1]}])
    );
    let mut preview = input;
    preview["output"] = json!("strip");
    let ToolResult::Png(png) = call_tool(&mut editor, "verify_motion", &preview, &[]).unwrap()
    else {
        panic!("expected a PNG strip");
    };
    let strip = Pixmap::decode_png(&png).unwrap();
    assert_eq!((strip.width(), strip.height()), (194, 64));
    assert_eq!(editor.document(), &before);
}

#[test]
fn motion_verification_primes_pointer_hit_testing_on_the_first_script_step() {
    let mut editor = open_on_second_board("button");
    let report = data(
        &mut editor,
        "verify_motion",
        json!({
            "width":200,"height":200,"thresholdPermille":0,
            "steps":[
                {"kind":"pointer","event":"move","x":100,"y":100,"dt":0.2},
                {"kind":"advance","dt":0.1},
                {"kind":"pointer","event":"down","x":100,"y":100,"dt":0.1},
                {"kind":"pointer","event":"up","x":100,"y":100,"dt":0.1}
            ]
        }),
        &[],
    );
    assert_eq!(report["frames"], 4);
    assert_eq!(report["deltasPermille"][0], 0);
    assert_eq!(report["jumps"].as_array().unwrap().len(), 2);
}

#[test]
fn motion_verification_rejects_oversized_or_ambiguous_requests() {
    let mut editor = open("bounce");
    for args in [
        json!({"times":[0.0,1.0],"width":1024,"height":1024}),
        json!({"times":[0.0,1.0],"steps":[],"width":64,"height":64}),
        json!({"times":[1.0,0.0],"width":64,"height":64}),
        json!({"times":[0.0,1.0],"width":64,"height":64,"thresholdPermille":1001}),
    ] {
        assert!(matches!(
            call_tool(&mut editor, "verify_motion", &args, &[]),
            Err(vbie_editor_core::EditError::Render(_))
        ));
    }
}

#[test]
fn motion_verification_rejects_unknown_or_incorrectly_typed_interaction_inputs() {
    let mut editor = open("button");
    for step in [
        json!({"kind":"setBool","name":"success","value":true}),
        json!({"kind":"setNumber","name":"absent","value":1.0}),
        json!({"kind":"fireTrigger","name":"absent"}),
    ] {
        let args = json!({"steps":[{"kind":"advance","dt":0.0},step],"width":64,"height":64});
        let err = call_tool(&mut editor, "verify_motion", &args, &[]).unwrap_err();
        assert!(
            matches!(err, vbie_editor_core::EditError::Render(message) if message.contains("step 1: unknown"))
        );
    }
}

/// Every `$ref` in a tool's input schema must resolve inside that schema: strict providers (for example
/// OpenAI) refuse a run whose tools hold a dangling pointer.
#[test]
fn every_tool_schema_ref_resolves_within_its_own_schema() {
    fn refs<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(target)) = map.get("$ref") {
                    out.push(target);
                }
                map.values().for_each(|v| refs(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| refs(v, out)),
            _ => {}
        }
    }
    let defs = tool_definitions();
    for tool in defs.as_array().unwrap() {
        let schema = &tool["inputSchema"];
        let mut found = Vec::new();
        refs(schema, &mut found);
        for target in found {
            let pointer = target
                .strip_prefix('#')
                .unwrap_or_else(|| panic!("{target} is not local"));
            assert!(
                schema.pointer(pointer).is_some(),
                "{}: {target} does not resolve",
                tool["name"]
            );
        }
    }
}

#[test]
fn reference_svg_imports_exact_vectors_inside_the_draft() {
    use vbie_editor_core::tools::{call_reference_tool, is_reference_tool};

    assert!(is_reference_tool("import_reference_svg"));
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
        <g id="face"><circle cx="20" cy="20" r="16" fill="#f4aad6"/><circle cx="14" cy="16" r="3" fill="#222"/></g>
        <use href="#face" x="0" y="0"/></svg>"##;
    let mut editor = Editor::new();
    editor.begin().unwrap();
    let imported = match call_reference_tool(
        &mut editor,
        "import_reference_svg",
        &json!({ "name": "Mascot", "at": [10, 20] }),
        svg,
    )
    .unwrap()
    {
        ToolResult::Json(v) => v,
        ToolResult::Png(_) => panic!("expected json"),
    };
    // The user's own file may use <use>, unlike SVG the model writes into import_svg.
    assert!(imported["report"]["paths"].as_u64().unwrap() >= 2);
    assert_eq!(data(&mut editor, "validate", json!({}), &[])["valid"], true);
    editor.rollback().unwrap();
    assert!(
        editor
            .document()
            .objects
            .iter()
            .all(|object| object.id() != imported["id"].as_u64().unwrap() as u32)
    );

    let error = call_reference_tool(
        &mut editor,
        "import_reference_svg",
        &json!({ "name": "Bad" }),
        &[0xff, 0xfe],
    )
    .unwrap_err();
    assert!(error.to_string().contains("not UTF-8"), "{error}");
}

#[test]
fn agent_keyframe_tools_default_to_cubic_ease_in_out_while_editor_apply_stays_linear() {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let created = data(
        &mut editor,
        "apply_commands",
        json!({
            "commands": [
                { "op": "addAnimation", "ref": "$anim", "name": "Move", "duration": 1.0 },
                { "op": "create", "ref": "$shape", "object": { "type": "Shape", "parentId": board } },
                { "op": "setKeyframe", "animationId": "$anim", "id": "$shape", "key": "x", "time": 0.0, "value": 0.0 },
                { "op": "setKeyframe", "animationId": "$anim", "id": "$shape", "key": "x", "time": 0.5, "value": 40.0, "interpolation": { "type": "linear" } },
                { "op": "keyed", "animationId": "$anim", "time": 0.75, "commands": [
                    { "op": "setKeyframe", "animationId": "$anim", "id": "$shape", "key": "y", "time": 0.75, "value": 20.0 }
                ]}
            ]
        }),
        &[],
    );
    let anim_id = created["refs"]["$anim"].as_u64().unwrap() as u32;
    let shape_id = created["refs"]["$shape"].as_u64().unwrap() as u32;
    data(
        &mut editor,
        "add_keyframes",
        json!({
            "animationId": anim_id,
            "keyframes": [
                { "id": shape_id, "key": "rotation", "time": 0.0, "value": 0.0 },
                { "id": shape_id, "key": "rotation", "time": 0.5, "value": 1.0, "interpolation": { "type": "linear" } }
            ]
        }),
        &[],
    );
    // Direct editor command (UI path) keeps Linear default.
    editor
        .apply(&[vbie_editor_core::Command::SetKeyframe {
            animation_id: anim_id,
            id: shape_id,
            key: vbie_editor_core::Key::Name("opacity".into()),
            time: 0.0,
            value: json!(1.0),
            interpolation: None,
        }])
        .unwrap();

    let anim = data(&mut editor, "get_animation", json!({ "id": anim_id }), &[]);
    let find_interp = |key: &str, time: f64| {
        anim["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == key)
            .unwrap()["keyframes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| (k["time"].as_f64().unwrap() - time).abs() < 1e-4)
            .unwrap()["interpolation"]
            .clone()
    };
    let default_cubic = json!({ "type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0 });
    assert_eq!(find_interp("x", 0.0), default_cubic);
    assert_eq!(find_interp("x", 0.5), json!({ "type": "linear" }));
    assert_eq!(find_interp("y", 0.75), default_cubic);
    assert_eq!(find_interp("rotation", 0.0), default_cubic);
    assert_eq!(find_interp("rotation", 0.5), json!({ "type": "linear" }));
    assert_eq!(find_interp("opacity", 0.0), json!({ "type": "linear" }));

    // Updating an existing keyframe with omitted interpolation preserves its current easing.
    data(
        &mut editor,
        "add_keyframes",
        json!({
            "animationId": anim_id,
            "keyframes": [{ "id": shape_id, "key": "rotation", "time": 0.5, "value": 2.0 }]
        }),
        &[],
    );
    data(
        &mut editor,
        "apply_commands",
        json!({
            "commands": [
                { "op": "setKeyframe", "animationId": anim_id, "id": shape_id, "key": "x", "time": 0.5, "value": 60.0 }
            ]
        }),
        &[],
    );
    let anim_after = data(&mut editor, "get_animation", json!({ "id": anim_id }), &[]);
    let find_interp_after = |key: &str, time: f64| {
        anim_after["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == key)
            .unwrap()["keyframes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| (k["time"].as_f64().unwrap() - time).abs() < 1e-4)
            .unwrap()["interpolation"]
            .clone()
    };
    assert_eq!(
        find_interp_after("rotation", 0.5),
        json!({ "type": "linear" })
    );
    assert_eq!(find_interp_after("x", 0.5), json!({ "type": "linear" }));
}
