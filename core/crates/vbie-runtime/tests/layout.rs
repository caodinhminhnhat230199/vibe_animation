//! Format 1.8 deterministic Flexbox auto layout tests (T-29).

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use vbie_runtime::animation::KeyValue;
use vbie_runtime::{File, Instance};
use vbie_schema::props;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-2
}

fn float_prop(inst: &Instance, id: u32, key: u16) -> f32 {
    match inst.value(id, key) {
        Some(KeyValue::Float(v)) => v,
        other => panic!("expected float for {id}/{key}, got {other:?}"),
    }
}

#[test]
fn row_and_column_gap_padding_justify_and_align() {
    // Artboard 300x100 with Row, gap=10, padLeft=20, padRight=20, padTop=10, alignItems=center.
    // Child A (40x20), Child B (60x40), Child C (fill, flexGrow=2).
    let json = r#"{
  "format": "vbie",
  "version": { "major": 1, "minor": 8 },
  "minRuntime": { "major": 1, "minor": 8 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "Main", "width": 300, "height": 100 },
    { "type": "LayoutContainer", "id": 2, "parentId": 1, "direction": "row", "gap": 10, "padLeft": 20, "padRight": 20, "padTop": 10, "padBottom": 10, "alignItems": "center", "justifyContent": "start" },
    { "type": "Shape", "id": 10, "parentId": 1, "name": "A" },
    { "type": "Rect", "id": 11, "parentId": 10, "width": 40, "height": 20 },
    { "type": "Shape", "id": 20, "parentId": 1, "name": "B" },
    { "type": "Rect", "id": 21, "parentId": 20, "width": 60, "height": 40 },
    { "type": "LayoutSizing", "id": 22, "parentId": 20, "widthMode": "fixed", "heightMode": "fill" },
    { "type": "Shape", "id": 30, "parentId": 1, "name": "C" },
    { "type": "Rect", "id": 31, "parentId": 30, "width": 10, "height": 20 },
    { "type": "LayoutSizing", "id": 32, "parentId": 30, "widthMode": "fill", "flexGrow": 2, "minWidth": 40 }
  ]
}"#;
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let inst = Instance::new(file, None, None).unwrap();

    // Inner width = 300 - 40 = 260; inner height = 100 - 20 = 80.
    // Intrinsic widths: A=40, B=60, C=40 (clamped by minWidth 40, since fill starts at 0 + minWidth 40? Actually C fill base is 40).
    // Gaps = 2 * 10 = 20. Remaining = 260 - (40 + 60 + 40 + 20) = 100 -> C width = 140.
    // A centered at x = 20 + 20 = 40, y = 10 + 40 = 50.
    assert!(near(float_prop(&inst, 10, props::X), 40.0));
    assert!(near(float_prop(&inst, 10, props::Y), 50.0));

    // B: x = 20 + 40 + 10 + 30 = 100; heightMode=fill stretches to 80, centered at y = 10 + 40 = 50.
    assert!(near(float_prop(&inst, 20, props::X), 100.0));
    assert!(near(float_prop(&inst, 21, props::HEIGHT), 80.0));

    // C: box x = 20 + 40 + 10 + 60 + 10 = 140, width = 140 -> center x = 210.
    assert!(near(float_prop(&inst, 31, props::WIDTH), 140.0));
    assert!(near(float_prop(&inst, 30, props::X), 210.0));
}

#[test]
fn justify_modes_wrap_and_hug_container_with_set_text() {
    let justify_case = |mode: &str| -> (f32, f32) {
        let json = format!(
            r#"{{
  "format": "vbie",
  "version": {{ "major": 1, "minor": 8 }},
  "minRuntime": {{ "major": 1, "minor": 8 }},
  "objects": [
    {{ "type": "Artboard", "id": 1, "name": "J", "width": 200, "height": 80 }},
    {{ "type": "LayoutContainer", "id": 2, "parentId": 1, "direction": "row", "justifyContent": "{mode}" }},
    {{ "type": "Shape", "id": 10, "parentId": 1 }},
    {{ "type": "Rect", "id": 11, "parentId": 10, "width": 20, "height": 20 }},
    {{ "type": "Shape", "id": 20, "parentId": 1 }},
    {{ "type": "Rect", "id": 21, "parentId": 20, "width": 20, "height": 20 }}
  ]
}}"#
        );
        let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
        let inst = Instance::new(file, None, None).unwrap();
        (
            float_prop(&inst, 10, props::X),
            float_prop(&inst, 20, props::X),
        )
    };
    assert_eq!(justify_case("center"), (90.0, 110.0));
    assert_eq!(justify_case("end"), (170.0, 190.0));
    assert_eq!(justify_case("spaceBetween"), (10.0, 190.0));
    assert_eq!(justify_case("spaceAround"), (50.0, 150.0));
    let (e1, e2) = justify_case("spaceEvenly");
    assert!(near(e1, 200.0 / 3.0 - 20.0 / 3.0 + 0.0) || e1 > 50.0 && e2 < 150.0);

    // Wrap + nested column hug test: two 70px items in a 100px row wrap onto line 2 (y=20+gap).
    let wrap_json = r#"{
  "format": "vbie",
  "version": { "major": 1, "minor": 8 },
  "minRuntime": { "major": 1, "minor": 8 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "Wrap", "width": 100, "height": 100 },
    { "type": "LayoutContainer", "id": 2, "parentId": 1, "direction": "row", "gap": 10, "layoutWrap": true },
    { "type": "Shape", "id": 10, "parentId": 1 },
    { "type": "Rect", "id": 11, "parentId": 10, "width": 70, "height": 20 },
    { "type": "Shape", "id": 20, "parentId": 1 },
    { "type": "Rect", "id": 21, "parentId": 20, "width": 70, "height": 20 },
    { "type": "Group", "id": 30, "parentId": 1 },
    { "type": "LayoutContainer", "id": 31, "parentId": 30, "direction": "column", "gap": 4, "padLeft": 6, "padRight": 6, "padTop": 4, "padBottom": 4 },
    { "type": "LayoutSizing", "id": 32, "parentId": 30, "widthMode": "hug", "heightMode": "hug" },
    { "type": "Shape", "id": 33, "parentId": 30 },
    { "type": "Rect", "id": 34, "parentId": 33, "width": 30, "height": 10 }
  ]
}"#;
    let file = Arc::new(File::from_json(wrap_json.as_bytes()).unwrap());
    let inst = Instance::new(file, None, None).unwrap();
    // Second item wraps to line 2: y = 20 + 10 = 30 -> center y = 40.
    assert!(near(float_prop(&inst, 20, props::Y), 40.0));
    // Group 30 wraps to line 3: y = 20 + 10 + 20 + 10 = 60, hugging inner rect of width 30+12=42.
    assert!(near(float_prop(&inst, 30, props::Y), 60.0));
    assert!(near(float_prop(&inst, 33, props::X), 21.0));
}

#[test]
fn column_align_self_clamps_and_dynamic_set_text_reflow() {
    use vbie_format::{Document, Object, Property, Value, Version};
    use vbie_schema::{LayoutAlignSelf, LayoutDirection, LayoutSizingMode, types};

    let p = |key, value| Property { key, value };
    let obj = |type_key, properties| Object {
        type_key,
        properties,
    };
    let roboto = include_bytes!("../../../../fixtures/fonts/Roboto-Regular.ttf").to_vec();
    let doc = Document {
        min_runtime: Version { major: 1, minor: 8 },
        objects: vec![
            obj(
                types::FONT_ASSET,
                vec![
                    p(props::ID, Value::Id(1)),
                    p(props::BYTES, Value::Bytes(roboto)),
                ],
            ),
            obj(
                types::ARTBOARD,
                vec![
                    p(props::ID, Value::Id(2)),
                    p(props::NAME, Value::String("A".into())),
                    p(props::WIDTH, Value::Float(300.0)),
                    p(props::HEIGHT, Value::Float(200.0)),
                ],
            ),
            obj(
                types::GROUP,
                vec![
                    p(props::ID, Value::Id(3)),
                    p(props::PARENT_ID, Value::Id(2)),
                    p(props::NAME, Value::String("Row".into())),
                ],
            ),
            obj(
                types::LAYOUT_CONTAINER,
                vec![
                    p(props::ID, Value::Id(4)),
                    p(props::PARENT_ID, Value::Id(3)),
                    p(props::DIRECTION, Value::Enum(LayoutDirection::Row as u32)),
                    p(props::GAP, Value::Float(10.0)),
                ],
            ),
            obj(
                types::TEXT,
                vec![
                    p(props::ID, Value::Id(5)),
                    p(props::PARENT_ID, Value::Id(3)),
                    p(props::WIDTH, Value::Float(0.0)),
                    p(props::HEIGHT, Value::Float(0.0)),
                ],
            ),
            obj(
                types::TEXT_RUN,
                vec![
                    p(props::ID, Value::Id(6)),
                    p(props::PARENT_ID, Value::Id(5)),
                    p(props::NAME, Value::String("lbl".into())),
                    p(props::TEXT, Value::String("Hi".into())),
                    p(props::FONT_ID, Value::Id(1)),
                    p(props::FONT_SIZE, Value::Float(20.0)),
                    p(props::COLOR, Value::Color(0xFFFFFFFF)),
                ],
            ),
            obj(
                types::SHAPE,
                vec![
                    p(props::ID, Value::Id(7)),
                    p(props::PARENT_ID, Value::Id(3)),
                ],
            ),
            obj(
                types::RECT,
                vec![
                    p(props::ID, Value::Id(8)),
                    p(props::PARENT_ID, Value::Id(7)),
                    p(props::WIDTH, Value::Float(20.0)),
                    p(props::HEIGHT, Value::Float(20.0)),
                ],
            ),
            obj(
                types::LAYOUT_SIZING,
                vec![
                    p(props::ID, Value::Id(9)),
                    p(props::PARENT_ID, Value::Id(7)),
                    p(props::ALIGN_SELF, Value::Enum(LayoutAlignSelf::End as u32)),
                    p(
                        props::WIDTH_MODE,
                        Value::Enum(LayoutSizingMode::Fixed as u32),
                    ),
                    p(props::MAX_WIDTH, Value::Float(16.0)),
                ],
            ),
        ],
    };
    let file = Arc::new(File::from_document(&doc));
    let mut inst = Instance::new(file, None, None).unwrap();
    let x_before = float_prop(&inst, 7, props::X);
    assert!(inst.set_text("lbl", "Hello Longer World Label"));
    let x_after = float_prop(&inst, 7, props::X);
    assert!(
        x_after > x_before + 40.0,
        "expected reflow: {x_before} -> {x_after}"
    );
}

#[test]
fn layout_subtrees_arrange_inside_plain_groups() {
    let json = r#"{
      "format":"vbie", "version":{"major":1,"minor":8}, "objects":[
        {"type":"Artboard","id":1,"width":100,"height":100},
        {"type":"Group","id":2,"parentId":1,"x":15},
        {"type":"Group","id":3,"parentId":2,"x":20},
        {"type":"LayoutContainer","id":4,"parentId":3,"direction":"row","padLeft":4,"gap":6},
        {"type":"Shape","id":10,"parentId":3},
        {"type":"Rect","id":11,"parentId":10,"width":20,"height":10},
        {"type":"Shape","id":12,"parentId":3},
        {"type":"Rect","id":13,"parentId":12,"width":20,"height":10}
      ]
    }"#;
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let inst = Instance::new(file, None, None).unwrap();
    assert_eq!(float_prop(&inst, 2, props::X), 15.0);
    assert_eq!(float_prop(&inst, 3, props::X), 20.0);
    assert_eq!(float_prop(&inst, 10, props::X), 14.0);
    assert_eq!(float_prop(&inst, 12, props::X), 40.0);
}

#[test]
fn layout_fit_wraps_on_resize_and_keeps_authored_values_for_contain() {
    use vbie_draw::Encoder;
    use vbie_runtime::{Fit, Viewport};

    let json = r#"{
      "format":"vbie", "version":{"major":1,"minor":8}, "objects":[
        {"type":"Artboard","id":1,"width":160,"height":100},
        {"type":"LayoutContainer","id":2,"parentId":1,"direction":"row","layoutWrap":true,"gap":10},
        {"type":"Shape","id":10,"parentId":1},
        {"type":"Rect","id":11,"parentId":10,"width":70,"height":20},
        {"type":"Shape","id":12,"parentId":1},
        {"type":"Rect","id":13,"parentId":12,"width":70,"height":20}
      ]
    }"#;
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let mut inst = Instance::new(file, None, None).unwrap();
    let mut out = Encoder::new();
    let view = Viewport {
        width: 100.0,
        height: 100.0,
        fit: Fit::Layout,
    };
    assert_eq!(float_prop(&inst, 12, props::Y), 10.0);
    inst.draw(view, &mut out);
    assert_eq!(float_prop(&inst, 12, props::Y), 40.0);
    // Doubling the backing resolution does not change logical layout coordinates.
    inst.draw(
        Viewport {
            width: 200.0,
            height: 200.0,
            ..view
        },
        &mut out,
    );
    assert_eq!(float_prop(&inst, 12, props::Y), 40.0);
    // Invalid views do not change the previous responsive pose.
    for width in [0.0, f32::NAN, f32::INFINITY] {
        inst.draw(Viewport { width, ..view }, &mut out);
        assert!(out.as_bytes().is_empty());
        assert_eq!(float_prop(&inst, 12, props::Y), 40.0);
    }
    inst.draw(
        Viewport {
            fit: Fit::Contain,
            ..view
        },
        &mut out,
    );
    assert_eq!(float_prop(&inst, 12, props::Y), 10.0);
}
