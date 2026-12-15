//! AI foundations: `render_frame`, the `summary` query and `command_schema` (P2c Calls 13–15).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use std::collections::BTreeSet;
use vbie_draw::{Command, decode};
use vbie_editor_core::{Editor, command_schema, parse_commands, parse_query};
use vbie_raster::Pixmap;

fn fixtures() -> String {
    format!("{}/../../../fixtures", env!("CARGO_MANIFEST_DIR"))
}

fn open(name: &str) -> Editor {
    let path = format!("{}/{name}.vbie.json", fixtures());
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

#[track_caller]
fn same_pixels(png: &[u8], golden: &str) {
    assert_eq!(png[..4], [0x89, b'P', b'N', b'G']);
    let want = std::fs::read(format!("{}/golden-img/{golden}.png", fixtures())).unwrap();
    let want = Pixmap::decode_png(&want).unwrap();
    let got = Pixmap::decode_png(png).unwrap();
    assert_eq!((got.width(), got.height()), (want.width(), want.height()));
    assert!(got.data() == want.data(), "{golden} pixels differ");
}

#[test]
fn render_frame_matches_the_image_goldens() {
    let mut e = open("bounce");
    let png = e.render_frame(Some(6), 0.5, 200, 200).unwrap();
    same_pixels(&png, "bounce/t0500");
    assert_eq!(e.render_frame(Some(6), 0.5, 200, 200).unwrap(), png);

    let mut images = open("images");
    let png = images.render_frame(Some(20), 0.25, 320, 160).unwrap();
    same_pixels(&png, "images/t0250");

    // A render between two draws leaves the preview alone: the second draw is the same delta.
    let mut plain = open("bounce");
    for e in [&mut e, &mut plain] {
        e.draw(Some(6), 0.25).unwrap();
    }
    e.render_frame(Some(6), 0.75, 100, 100).unwrap();
    for e in [&mut e, &mut plain] {
        e.draw(Some(6), 0.5).unwrap();
    }
    assert_eq!(e.draw_list(), plain.draw_list());
    let c = decode(e.draw_list()).unwrap();
    assert!(!c.iter().any(|c| matches!(c, Command::DefinePath { .. })));
}

#[test]
fn render_frame_errors() {
    let mut e = open("bounce");
    let size = e.render_frame(None, 0.0, 0, 200).unwrap_err();
    assert_eq!(size.code(), "render");
    assert_eq!(
        size.to_string(),
        "cannot render: size 0x200 is outside 1..=8192"
    );
    assert_eq!(
        e.render_frame(None, 0.0, 9000, 9).unwrap_err().code(),
        "render"
    );
    // The pixel budget is checked before anything is allocated.
    let big = e.render_frame(None, 0.0, 8192, 8192).unwrap_err();
    assert_eq!(
        big.to_string(),
        "cannot render: size 8192x8192 is over the 4096x4096 pixel budget"
    );
    for t in [f32::NAN, f32::INFINITY] {
        let time = e.render_frame(Some(6), t, 10, 10).unwrap_err();
        assert_eq!(time.code(), "render");
        assert_eq!(
            time.to_string(),
            format!("cannot render: time {t} is not finite")
        );
    }
    let not = e.render_frame(Some(2), 0.0, 10, 10).unwrap_err();
    assert_eq!(not.code(), "notAnimation");

    let mut empty = Editor::new();
    let del = parse_commands(r#"[{"op":"delete","id":1}]"#).unwrap();
    empty.apply(&del).unwrap();
    let none = empty.render_frame(None, 0.0, 10, 10).unwrap_err();
    assert_eq!(none.code(), "noArtboard");
}

#[test]
fn render_frame_allows_the_whole_budget() {
    let mut e = open("bounce");
    for (w, h) in [(4096, 4096), (8192, 1)] {
        let png = e.render_frame(None, 0.0, w, h).unwrap();
        let got = Pixmap::decode_png(&png).unwrap();
        assert_eq!((got.width(), got.height()), (w, h));
    }
}

#[test]
fn summary_is_compact() {
    let summary = |e: &mut Editor| e.query(&parse_query(r#"{"query":"summary"}"#).unwrap());
    let got = summary(&mut open("bounce")).unwrap();
    let pi = (std::f64::consts::PI * 1e3).round() / 1e3; // 3.142
    let want = json!({ "artboards": [ { "id": 1, "type": "Artboard", "name": "Main",
        "width": 200, "height": 200, "children": [
        { "id": 2, "type": "Shape", "name": "Box", "x": 100, "y": 40, "children": [
          { "id": 3, "type": "Rect", "width": 100, "height": 50 },
          { "id": 4, "type": "Fill", "children": [
            { "id": 5, "type": "SolidColor", "color": "#FF3B5BDB" } ] } ] } ] } ],
      "animations": [ { "id": 6, "name": "Bounce", "duration": 1, "loop": "pingPong", "keys": [
        { "object": 2, "property": "y", "frames": [ [0, 40, "cubic(0.42,0,0.58,1)"], [1, 160] ] },
        { "object": 2, "property": "rotation", "frames": [ [0, 0], [1, pi] ] } ] } ] });
    assert_eq!(got, want);

    let got = summary(&mut open("images")).unwrap();
    assert_eq!(got["assets"].as_array().unwrap().len(), 2);
    for a in got["assets"].as_array().unwrap() {
        assert!(a["bytes"].is_u64(), "{a}");
    }
    assert_eq!(
        got["assets"][0],
        json!({"id": 2, "mime": "png", "bytes": 77})
    );
    assert!(!got.to_string().contains("iVBOR"));
}

#[test]
fn summary_spells_out_interpolators() {
    let mut e = open("bounce");
    let elastic = r#"[{"op":"setInterpolation","ids":[12],"interpolation":{"type":"elastic"}},
        {"op":"setInterpolation","ids":[10],"interpolation":{"type":"spring","mass":2}}]"#;
    e.apply(&parse_commands(elastic).unwrap()).unwrap();
    let s = e.query(&parse_query(r#"{"query":"summary"}"#).unwrap());
    let keys = s.unwrap()["animations"][0]["keys"].clone();
    assert_eq!(keys[0]["frames"][1][2], "spring(2,100,10)");
    assert_eq!(keys[1]["frames"][0][2], "elastic(1,0.3,easeOut)");
    let hold = r#"[{"op":"setInterpolation","ids":[9],"interpolation":{"type":"hold"}}]"#;
    e.apply(&parse_commands(hold).unwrap()).unwrap();
    let s = e.query(&parse_query(r#"{"query":"summary"}"#).unwrap());
    assert_eq!(
        s.unwrap()["animations"][0]["keys"][0]["frames"][0][2],
        "hold"
    );
}

/// Every string under `properties.op.const` (or a one-value `properties.op.enum`), and
/// whether some string `enum` holds both `Shape` and `cornerRadius`.
fn walk(v: &Value, ops: &mut BTreeSet<String>, names: &mut bool) {
    match v {
        Value::Object(m) => {
            let op = m.get("properties").and_then(|p| p.get("op"));
            if let Some(c) = op.and_then(|op| op.get("const")).and_then(Value::as_str) {
                ops.insert(c.to_owned());
            }
            if let Some([one]) = op.and_then(|op| op["enum"].as_array()).map(Vec::as_slice) {
                ops.insert(one.as_str().unwrap().to_owned());
            }
            if let Some(e) = m.get("enum").and_then(Value::as_array) {
                *names |= e.contains(&json!("Shape")) && e.contains(&json!("cornerRadius"));
            }
            m.values().for_each(|v| walk(v, ops, names));
        }
        Value::Array(a) => a.iter().for_each(|v| walk(v, ops, names)),
        _ => {}
    }
}

#[test]
fn command_schema_covers_every_command() {
    let (mut ops, mut names) = (BTreeSet::new(), false);
    walk(&command_schema(), &mut ops, &mut names);
    let want = [
        "create",
        "delete",
        "set",
        "unset",
        "move",
        "transform",
        "addShape",
        "addPath",
        "addFont",
        "addText",
        "addBone",
        "bindSkin",
        "setVertexWeights",
        "addConstraint",
        "place",
        "group",
        "ungroup",
        "duplicate",
        "paste",
        "setSize",
        "addAnimation",
        "deleteAnimation",
        "setKeyframe",
        "deleteKeyframe",
        "moveKeyframe",
        "setInterpolation",
        "addStateMachine",
        "addLayer",
        "addState",
        "addInput",
        "addListener",
        "addListenerAction",
        "addEvent",
        "addTransition",
        "addCondition",
        "addEventKey",
        "keyed",
    ];
    assert_eq!(ops, want.iter().map(|s| s.to_string()).collect());
    assert!(names);
}

#[test]
fn command_schema_speaks_to_its_user() {
    let schema = command_schema();
    let text = schema.to_string();
    for note in ["Call ", ".rs", "P2"] {
        assert!(
            !text.contains(note),
            "developer note {note:?} in the schema"
        );
    }
    let variant = |defs: &Value, tag: &str, value: &str| {
        let list = defs["oneOf"].as_array().unwrap();
        let v = list.iter().find(|v| v["properties"][tag]["const"] == value);
        v.unwrap().clone()
    };
    let keyed = variant(&schema, "op", "keyed");
    assert!(
        keyed["description"]
            .as_str()
            .unwrap()
            .contains("cannot nest")
    );
    let elastic = variant(&schema["$defs"]["Interpolation"], "type", "elastic");
    assert_eq!(
        elastic["properties"]["easing"]["enum"],
        json!(["easeIn", "easeOut", "easeInOut", null])
    );
}
