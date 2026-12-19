#![recursion_limit = "256"]

use serde_json::json;
use vbie_editor_core::tools::{ToolResult, call_tool};
use vbie_editor_core::{Editor, MAX_FIGMA_BYTES, MAX_FIGMA_DEPTH, MAX_FIGMA_NODES, figma_commands};
use vbie_format::{from_bytes, validate};

#[test]
fn imports_onto_the_active_artboard() {
    let mut editor = Editor::new();
    let commands = vbie_editor_core::parse_commands(
        r#"[{"op":"addArtboard","name":"Card","width":320,"height":200}]"#,
    )
    .unwrap();
    let active = editor.apply(&commands).unwrap()[0];
    editor.set_active_artboard(Some(active)).unwrap();
    let (group, _) = editor
        .import_figma(&sample_rest_file(), "Imported", [0.0, 0.0])
        .unwrap();
    let document: serde_json::Value = serde_json::from_str(&editor.save_json()).unwrap();
    let imported = document["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|object| object["id"] == group)
        .unwrap();
    assert_eq!(imported["parentId"], active);
}

fn sample_rest_file() -> String {
    json!({
        "document": {
            "type": "DOCUMENT",
            "children": [{
                "type": "CANVAS",
                "name": "Page 1",
                "children": [{
                    "type": "FRAME",
                    "name": "NeonButton",
                    "absoluteBoundingBox": { "x": 100.0, "y": 50.0, "width": 240.0, "height": 64.0 },
                    "layoutMode": "HORIZONTAL",
                    "layoutWrap": "WRAP",
                    "itemSpacing": 12.0,
                    "paddingTop": 8.0,
                    "paddingRight": 16.0,
                    "paddingBottom": 8.0,
                    "paddingLeft": 16.0,
                    "counterAxisAlignItems": "CENTER",
                    "primaryAxisAlignItems": "CENTER",
                    "cornerRadius": 12.0,
                    "fills": [{
                        "type": "GRADIENT_LINEAR",
                        "gradientHandlePositions": [{ "x": 0.0, "y": 0.5 }, { "x": 1.0, "y": 0.5 }],
                        "gradientStops": [
                            { "position": 0.0, "color": { "r": 0.05, "g": 0.6, "b": 1.0, "a": 1.0 } },
                            { "position": 1.0, "color": { "r": 0.8, "g": 0.1, "b": 0.9, "a": 1.0 } }
                        ]
                    }],
                    "strokes": [{
                        "type": "SOLID",
                        "opacity": 0.8,
                        "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 }
                    }],
                    "strokeWeight": 2.0,
                    "effects": [
                        {
                            "type": "DROP_SHADOW",
                            "visible": true,
                            "radius": 16.0,
                            "offset": { "x": 0.0, "y": 4.0 },
                            "spread": 2.0,
                            "color": { "r": 0.0, "g": 0.8, "b": 1.0, "a": 0.7 }
                        },
                        {
                            "type": "INNER_SHADOW",
                            "visible": true,
                            "radius": 6.0,
                            "offset": { "x": 0.0, "y": 1.0 },
                            "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 0.5 }
                        },
                        { "type": "BACKGROUND_BLUR", "visible": false, "radius": 8.0 },
                        { "type": "UNKNOWN_FX", "visible": true, "radius": 4.0 }
                    ],
                    "children": [
                        {
                            "type": "ELLIPSE",
                            "name": "Badge",
                            "absoluteBoundingBox": { "x": 116.0, "y": 70.0, "width": 24.0, "height": 24.0 },
                            "layoutSizingHorizontal": "FIXED",
                            "layoutSizingVertical": "FIXED",
                            "fills": [{
                                "type": "GRADIENT_RADIAL",
                                "gradientHandlePositions": [{ "x": 0.5, "y": 0.5 }, { "x": 1.0, "y": 0.5 }],
                                "gradientStops": [
                                    { "position": 0.0, "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 } },
                                    { "position": 1.0, "color": { "r": 0.0, "g": 0.9, "b": 0.7, "a": 1.0 } }
                                ]
                            }]
                        },
                        {
                            "type": "RECTANGLE",
                            "name": "Pill",
                            "visible": false,
                            "opacity": 0.5,
                            "rotation": 0.25,
                            "absoluteBoundingBox": { "x": 140.0, "y": 70.0, "width": 20.0, "height": 20.0 },
                            "layoutGrow": 1.0,
                            "minWidth": 10.0,
                            "maxWidth": 40.0,
                            "fills": [
                                { "type": "SOLID", "color": { "r": 1.0, "g": 0.2, "b": 0.2, "a": 1.0 } },
                                { "type": "IMAGE" }
                            ]
                        },
                        {
                            "type": "VECTOR",
                            "name": "Icon",
                            "absoluteBoundingBox": { "x": 150.0, "y": 70.0, "width": 24.0, "height": 24.0 },
                            "fillGeometry": [{ "path": "M 2 12 L 10 20 H 12 V 18 C 14 14 18 10 22 6 Q 16 2 2 12 Z" }],
                            "fills": [{ "type": "SOLID", "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 } }]
                        },
                        {
                            "type": "REGULAR_POLYGON",
                            "name": "Hex",
                            "absoluteBoundingBox": { "x": 160.0, "y": 70.0, "width": 20.0, "height": 20.0 },
                            "pointCount": 6
                        },
                        {
                            "type": "STAR",
                            "name": "Spark",
                            "absoluteBoundingBox": { "x": 170.0, "y": 70.0, "width": 20.0, "height": 20.0 },
                            "pointCount": 5,
                            "innerRadius": 0.45
                        },
                        {
                            "type": "LINE",
                            "name": "Divider",
                            "absoluteBoundingBox": { "x": 180.0, "y": 70.0, "width": 20.0, "height": 0.0 },
                            "strokes": [{ "type": "SOLID", "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 0.5 } }]
                        },
                        {
                            "type": "BOOLEAN_OPERATION",
                            "name": "Fallback",
                            "absoluteBoundingBox": { "x": 180.0, "y": 70.0, "width": 12.0, "height": 12.0 }
                        },
                        {
                            "type": "TEXT",
                            "name": "Label",
                            "characters": "GET STARTED",
                            "absoluteBoundingBox": { "x": 152.0, "y": 70.0, "width": 120.0, "height": 24.0 },
                            "layoutSizingHorizontal": "HUG",
                            "layoutSizingVertical": "FILL",
                            "style": {
                                "fontSize": 18.0,
                                "textAlignHorizontal": "CENTER",
                                "lineHeightPx": 24.0,
                                "letterSpacing": 1.0
                            },
                            "fills": [{ "type": "SOLID", "color": { "r": 1.0, "g": 1.0, "b": 1.0, "a": 1.0 } }],
                            "effects": [{ "type": "LAYER_BLUR", "visible": true, "radius": 2.0 }]
                        },
                        { "type": "SLICE", "name": "Ignored" }
                    ]
                }]
            }]
        }
    })
    .to_string()
}

#[test]
fn imports_rest_file_validates_renders_and_undoes_in_one_step() {
    let mut editor = Editor::new();
    let (id, report) = editor
        .import_figma(&sample_rest_file(), "Hero", [10.0, 20.0])
        .unwrap();
    assert_eq!(id, 2);
    assert_eq!(report.width, 240.0);
    assert_eq!(report.height, 64.0);
    assert_eq!(report.layouts, 1);
    assert_eq!(report.effects, 4);
    assert_eq!(report.skipped.get("paint"), Some(&1));
    assert_eq!(report.skipped.get("effect"), Some(&1));
    assert_eq!(report.skipped.get("node"), Some(&1));
    assert_eq!(report.skipped.get("vector_fallback"), Some(&1));

    let saved = editor.save_json();
    let (mut doc, _) = from_bytes(saved.as_bytes()).unwrap();
    validate(&mut doc).unwrap();
    let min = doc.required_runtime();
    assert_eq!((min.major, min.minor), (1, 8));

    let png = editor.render_frame(None, 0.0, 256, 128).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    assert!(editor.undo().unwrap());
    let after = editor.save_json();
    let (doc_after, _) = from_bytes(after.as_bytes()).unwrap();
    assert_eq!(doc_after.objects.len(), 1); // only Artboard remains
}

#[test]
fn accepts_nodes_map_direct_node_array_and_agent_tool() {
    let mut editor = Editor::new();
    let nodes_map = json!({
        "nodes": {
            "1:2": {
                "document": {
                    "type": "FRAME",
                    "name": "Row",
                    "x": 0.0, "y": 0.0, "width": 100.0, "height": 40.0,
                    "layoutMode": "VERTICAL",
                    "primaryAxisAlignItems": "SPACE_BETWEEN",
                    "counterAxisAlignItems": "STRETCH",
                    "children": [
                        { "type": "RECTANGLE", "name": "R", "x": 0.0, "y": 0.0, "width": 50.0, "height": 20.0 }
                    ]
                }
            }
        }
    })
    .to_string();
    let (_, report) = editor.import_figma(&nodes_map, "Map", [0.0, 0.0]).unwrap();
    assert_eq!(report.layouts, 1);

    let res = call_tool(
        &mut editor,
        "import_figma",
        &json!({
            "json": json!([{ "type": "RECTANGLE", "name": "One", "x": 5.0, "y": 5.0, "width": 20.0, "height": 10.0 }]).to_string(),
            "name": "ToolRect",
            "at": [4.0, 6.0]
        }),
        &[],
    )
    .unwrap();
    match res {
        ToolResult::Json(v) => assert_eq!(v["report"]["nodes"], 1),
        _ => panic!("expected json tool result"),
    }

    let direct_doc = json!({
        "document": {
            "type": "FRAME",
            "name": "Direct",
            "width": 50.0,
            "height": 50.0
        }
    })
    .to_string();
    assert!(figma_commands(&direct_doc, "", 2, 1, [0.0, 0.0], None).is_ok());
}

#[test]
fn rejects_oversized_deep_excess_nodes_and_malformed_inputs() {
    let huge = " ".repeat(MAX_FIGMA_BYTES + 1);
    assert_eq!(
        figma_commands(&huge, "Huge", 2, 1, [0.0, 0.0], None)
            .unwrap_err()
            .code(),
        "badFigma"
    );
    assert_eq!(
        figma_commands("{invalid", "Bad", 2, 1, [0.0, 0.0], None)
            .unwrap_err()
            .code(),
        "badFigma"
    );
    assert_eq!(
        figma_commands("{}", "Empty", 2, 1, [0.0, 0.0], None)
            .unwrap_err()
            .code(),
        "badFigma"
    );
    assert_eq!(
        figma_commands(r#"{"nodes":[]}"#, "EmptyArr", 2, 1, [0.0, 0.0], None)
            .unwrap_err()
            .code(),
        "badFigma"
    );

    let mut nested = json!({ "type": "RECTANGLE", "width": 1.0, "height": 1.0 });
    for _ in 0..=MAX_FIGMA_DEPTH {
        nested = json!({ "type": "GROUP", "children": [nested] });
    }
    assert_eq!(
        figma_commands(&nested.to_string(), "Deep", 2, 1, [0.0, 0.0], None)
            .unwrap_err()
            .code(),
        "badFigma"
    );

    let many: Vec<_> = (0..=MAX_FIGMA_NODES)
        .map(|_| json!({ "type": "RECTANGLE", "width": 1.0, "height": 1.0 }))
        .collect();
    assert_eq!(
        figma_commands(
            &json!({ "nodes": many }).to_string(),
            "Many",
            2,
            1,
            [0.0, 0.0],
            None
        )
        .unwrap_err()
        .code(),
        "badFigma"
    );
}

#[test]
fn imports_every_vector_entry_and_preserves_contours_and_stroke_outlines() {
    let mut editor = Editor::new();
    let before = editor.save_json();
    let node = json!({
        "type": "VECTOR", "name": "Icon", "width": 120, "height": 80,
        "fillGeometry": [
            {"windingRule": "EVENODD", "path": "m10 10 h40 v40 h-40 z m10 10 h10 v10 h-10 z"},
            {"windingRule": "NONZERO", "path": "m65 10 a10 10 0 0 1 20 0 l0 20 h-20 z"}
        ],
        "strokeGeometry": [
            {"windingRule": "NONZERO", "path": "M95 10 H110 V20 H95 Z"}
        ],
        "fills": [{"type": "SOLID", "color": {"r": 1.0, "g": 0.0, "b": 0.0}}],
        "strokes": [{"type": "SOLID", "color": {"r": 0.0, "g": 0.0, "b": 1.0}}]
    });
    editor
        .import_figma(&node.to_string(), "Geometry", [0.0, 0.0])
        .unwrap();
    let document: serde_json::Value = serde_json::from_str(&editor.save_json()).unwrap();
    let objects = document["objects"].as_array().unwrap();
    assert_eq!(
        objects.iter().filter(|o| o["type"] == "PointsPath").count(),
        4
    );
    assert!(
        objects
            .iter()
            .any(|o| o["type"] == "Vertex" && o["vertexKind"] == "cubic")
    );
    assert_eq!(objects.iter().filter(|o| o["type"] == "Stroke").count(), 0);
    assert_eq!(
        objects
            .iter()
            .filter(|o| o["fillRule"] == "evenodd")
            .count(),
        1
    );

    editor.draw(None, 0.0).unwrap();
    let raster = vbie_raster::render(editor.draw_list(), 120, 80).unwrap();
    let pixel = |x, y| raster.pixel(x, y).unwrap();
    assert_eq!(pixel(15, 15).red(), 255);
    assert_eq!(pixel(25, 25).alpha(), 0);
    assert_eq!(pixel(75, 20).red(), 255);
    assert_eq!(pixel(100, 15).blue(), 255);
    assert!(editor.undo().unwrap());
    assert_eq!(editor.save_json(), before);
}

#[test]
fn rejects_vector_geometry_over_budget_malformed_or_non_finite() {
    let vector = |geometry: serde_json::Value| {
        let node = json!({"type": "VECTOR", "width": 10, "height": 10, "fillGeometry": geometry});
        figma_commands(&node.to_string(), "V", 2, 1, [0.0, 0.0], None)
            .unwrap_err()
            .to_string()
    };
    let half = format!("M0 0{}", " L1 1".repeat(2048));
    assert!(vector(json!([{"path": half}, {"path": half}])).contains("4096 segments"));
    let entries: Vec<_> = (0..=4096).map(|_| json!({"path": "M0 0"})).collect();
    assert!(vector(json!(entries)).contains("4096 segments"));
    assert!(vector(json!([{"path": "M0 0 L1"}])).contains("invalid vector path"));
    assert!(vector(json!([{"path": "M0 0 L1e39 0"}])).contains("non-finite"));
    assert!(vector(json!([{"windingRule": "NONZERO"}])).contains("has no path"));
}

#[test]
fn rotated_vector_geometry_is_centered_on_its_own_size_and_skips_empty_entries() {
    let mut editor = Editor::new();
    let node = json!({
        "type": "VECTOR", "name": "Bar", "rotation": 0.5,
        "size": {"x": 20, "y": 10},
        "absoluteBoundingBox": {"x": 0, "y": 0, "width": 22.35, "height": 17.36},
        "fillGeometry": [
            {"windingRule": "NONZERO", "path": "M5 5 Z"},
            {"windingRule": "NONZERO", "path": "M0 0 H20 V10 H0 Z"}
        ],
        "fills": [{"type": "SOLID", "color": {"r": 1.0, "g": 0.0, "b": 0.0}}]
    });
    editor
        .import_figma(&node.to_string(), "Rotated", [0.0, 0.0])
        .unwrap();
    let document: serde_json::Value = serde_json::from_str(&editor.save_json()).unwrap();
    let vertices: Vec<_> = document["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["type"] == "Vertex")
        .map(|o| (o["x"].as_f64().unwrap(), o["y"].as_f64().unwrap()))
        .collect();
    assert_eq!(
        vertices,
        [(-10.0, -5.0), (10.0, -5.0), (10.0, 5.0), (-10.0, 5.0)]
    );
}
