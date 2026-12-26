#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use vbie_editor_core::{Command, EditError, Editor, Query};

fn to_b64(bytes: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let b0 = u32::from(c[0]);
        let b1 = u32::from(*c.get(1).unwrap_or(&0));
        let b2 = u32::from(*c.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if c.len() > 1 {
            TBL[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            TBL[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn roboto_b64() -> String {
    to_b64(include_bytes!(
        "../../../../fixtures/fonts/Roboto-Regular.ttf"
    ))
}

fn apply(e: &mut Editor, cmds: Value) -> Vec<u32> {
    let parsed: Vec<Command> = serde_json::from_value(cmds).unwrap();
    e.apply(&parsed).unwrap()
}

fn query(e: &mut Editor, q: Value) -> Value {
    let q: Query = serde_json::from_value(q).unwrap();
    e.query(&q).unwrap()
}

#[test]
fn add_font_and_add_text_reject_invalid_inputs_and_populate_queries() {
    let mut e = Editor::new();
    // Corrupt base64 / invalid OpenType font rejected.
    let err = e
        .apply(&[Command::AddFont {
            name: Some("Bad".into()),
            bytes: "!!!".into(),
        }])
        .unwrap_err();
    assert!(matches!(err, EditError::BadCommand(_)));

    let err = e
        .apply(&[Command::AddFont {
            name: Some("Bad2".into()),
            bytes: "AQIDBA==".into(),
        }])
        .unwrap_err();
    assert!(matches!(err, EditError::BadCommand(_)));

    assert!(
        e.apply(&[Command::AddFont {
            name: Some("TooBig".into()),
            bytes: "A".repeat(vbie_runtime::text::MAX_FONT_BYTES.div_ceil(3) * 4 + 4),
        }])
        .is_err()
    );

    let font_ids = apply(
        &mut e,
        json!([{"op": "addFont", "name": "Roboto", "bytes": roboto_b64()}]),
    );
    assert_eq!(font_ids.len(), 1);
    let font_id = font_ids[0];
    let fonts = query(&mut e, json!({"query": "fonts"}));
    assert_eq!(fonts.as_array().unwrap().len(), 1);
    assert_eq!(fonts[0]["id"], font_id);
    assert_eq!(fonts[0]["name"], "Roboto");
    assert_eq!(fonts[0]["byteLength"], 171_676);

    // Non-positive fontSize & wrong fontId rejected.
    assert!(
        e.apply(&[Command::AddText {
            parent_id: 1,
            rect: [0.0, 0.0, 100.0, 40.0],
            text: None,
            font_id: Some(1),
            font_size: None,
            color: None,
            index: None,
        }])
        .is_err()
    );
    assert!(
        e.apply(&[Command::AddText {
            parent_id: 1,
            rect: [0.0, 0.0, 100.0, 40.0],
            text: None,
            font_id: None,
            font_size: Some(0.0),
            color: None,
            index: None,
        }])
        .is_err()
    );

    assert!(
        e.apply(&[Command::AddText {
            parent_id: 1,
            rect: [0.0, 0.0, f32::NAN, 40.0],
            text: None,
            font_id: None,
            font_size: None,
            color: None,
            index: None,
        }])
        .is_err()
    );
    assert!(
        e.apply(&[Command::AddText {
            parent_id: 1,
            rect: [0.0, 0.0, 100.0, 40.0],
            text: None,
            font_id: None,
            font_size: Some(-4.0),
            color: None,
            index: None,
        }])
        .is_err()
    );

    // Valid addText using auto-selected first font.
    let text_ids = apply(
        &mut e,
        json!([{"op": "addText", "parentId": 1, "rect": [40, 20, 200, 60], "text": "Xin chào"}]),
    );
    let tid = text_ids[0];
    let info = query(&mut e, json!({"query": "text", "id": tid}));
    assert_eq!(info["name"], "Text 1");
    assert_eq!(info["width"], 200.0);
    assert_eq!(info["height"], 60.0);
    assert_eq!(info["runs"][0]["text"], "Xin chào");
    assert_eq!(info["runs"][0]["fontId"], font_id);
    assert_eq!(info["runs"][0]["fontSize"], 24.0);

    // Non-Text query fails cleanly.
    assert!(
        e.query(&Query::Text {
            id: 1,
            animation: None,
            time: 0.0,
        })
        .is_err()
    );

    // Tree, bounds, hitTest, inRect, summary all recognize Text.
    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(tree["children"][0]["id"], tid);
    assert_eq!(tree["children"][0]["type"], "Text");

    let b = query(&mut e, json!({"query": "bounds", "ids": [tid]}));
    assert_eq!(b["aabb"], json!([40.0, 20.0, 200.0, 60.0]));

    let hit = query(
        &mut e,
        json!({"query": "hitTest", "x": 140, "y": 50, "tolerance": 2}),
    );
    assert_eq!(hit, json!([tid]));

    let in_rect = query(
        &mut e,
        json!({"query": "inRect", "rect": [30, 10, 220, 80]}),
    );
    assert_eq!(in_rect, json!([tid]));

    let sum = query(&mut e, json!({"query": "summary"}));
    assert_eq!(sum["fonts"][0]["name"], "Roboto");
    assert_eq!(sum["fonts"][0]["bytes"], 171_676);
}

#[test]
fn text_transform_set_size_group_keyed_listener_and_delete_undo() {
    let mut e = Editor::new();
    let font_id = apply(&mut e, json!([{"op": "addFont", "bytes": roboto_b64()}]))[0];
    let tid = apply(
        &mut e,
        json!([{"op": "addText", "parentId": 1, "rect": [50, 50, 160, 40], "fontId": font_id}]),
    )[0];
    let run_id = query(&mut e, json!({"query": "text", "id": tid}))["runs"][0]["id"]
        .as_u64()
        .unwrap() as u32;

    // setSize updates parametric width/height on Text without skewing scaleX/scaleY.
    apply(
        &mut e,
        json!([{"op": "setSize", "ids": [tid], "width": 240, "height": 80}]),
    );
    let p = query(&mut e, json!({"query": "props", "ids": [tid]}));
    assert_eq!(p["width"]["value"], 240.0);
    assert_eq!(p["height"]["value"], 80.0);
    assert_eq!(p["scaleX"]["value"], 1.0);
    assert_eq!(p["scaleY"]["value"], 1.0);
    let b = query(&mut e, json!({"query": "bounds", "ids": [tid]}));
    assert_eq!(b["aabb"], json!([50.0, 50.0, 240.0, 80.0]));

    // group + ungroup keep Text intact cleanly.
    let gid = apply(&mut e, json!([{"op": "group", "ids": [tid]}]))[0];
    assert_eq!(
        query(&mut e, json!({"query": "tree"}))["children"][0]["children"][0]["id"],
        tid
    );
    apply(&mut e, json!([{"op": "ungroup", "ids": [gid]}]));
    assert_eq!(
        query(&mut e, json!({"query": "tree"}))["children"][0]["id"],
        tid
    );

    // transform translates Text.
    apply(
        &mut e,
        json!([{"op": "transform", "ids": [tid], "matrix": [1, 0, 0, 1, 10, 20]}]),
    );
    assert_eq!(
        query(&mut e, json!({"query": "bounds", "ids": [tid]}))["aabb"],
        json!([60.0, 70.0, 240.0, 80.0])
    );

    // Keyed properties on Text (letterSpacing) and TextRun (fontSize, color), plus posed text query.
    let anim = apply(&mut e, json!([{"op": "addAnimation", "duration": 1.0}]))[0];
    apply(
        &mut e,
        json!([
            {"op": "keyed", "animationId": anim, "time": 0, "commands": [
                {"op": "set", "id": tid, "key": "letterSpacing", "value": 0},
                {"op": "set", "id": run_id, "key": "fontSize", "value": 20},
                {"op": "set", "id": run_id, "key": "color", "value": "#FF000000"}
            ]},
            {"op": "keyed", "animationId": anim, "time": 1, "commands": [
                {"op": "set", "id": tid, "key": "letterSpacing", "value": 4},
                {"op": "set", "id": run_id, "key": "fontSize", "value": 36},
                {"op": "set", "id": run_id, "key": "color", "value": "#FFFF0000"}
            ]}
        ]),
    );
    let mid = query(
        &mut e,
        json!({"query": "text", "id": tid, "animation": anim, "time": 0.5}),
    );
    assert_eq!(mid["letterSpacing"], 2.0);
    assert_eq!(mid["runs"][0]["fontSize"], 28.0);
    assert_eq!(mid["runs"][0]["color"], "#FF800000");

    // Duplicate + copy + paste + StateMachine listener targeting Text.
    let sm = apply(&mut e, json!([{"op": "addStateMachine", "name": "SM"}]))[0];
    let lid = apply(
        &mut e,
        json!([{"op": "addListener", "stateMachineId": sm, "targetId": tid, "pointerEvent": "down"}]),
    )[0];
    assert!(lid > 0);
    let dup = apply(&mut e, json!([{"op": "duplicate", "ids": [tid]}]))[0];
    let clip = query(&mut e, json!({"query": "copy", "ids": [dup]}));
    apply(
        &mut e,
        json!([{"op": "paste", "parentId": 1, "objects": clip["objects"]}]),
    );

    // Deleting FontAsset unsets optional fontId; undo restores it.
    apply(&mut e, json!([{"op": "delete", "id": font_id}]));
    assert!(query(&mut e, json!({"query": "text", "id": tid}))["runs"][0]["fontId"].is_null());
    assert!(e.undo().unwrap());
    assert_eq!(
        query(&mut e, json!({"query": "text", "id": tid}))["runs"][0]["fontId"],
        font_id
    );

    // Auto-sized Text (`width: 0, height: 0`) scales cleanly from rendered bounds without leaving 0s.
    let auto_tid = apply(
        &mut e,
        json!([{"op": "addText", "parentId": 1, "rect": [10, 10, 0, 0], "text": "Hi", "fontId": font_id}]),
    )[0];
    let before = query(&mut e, json!({"query": "bounds", "ids": [auto_tid]}))["aabb"]
        .as_array()
        .unwrap()
        .clone();
    apply(
        &mut e,
        json!([{"op": "setSize", "ids": [auto_tid], "width": 120, "height": 50}]),
    );
    let after = query(&mut e, json!({"query": "bounds", "ids": [auto_tid]}));
    assert!((after["aabb"][0].as_f64().unwrap() - before[0].as_f64().unwrap()).abs() < 1e-4);
    assert!((after["aabb"][1].as_f64().unwrap() - before[1].as_f64().unwrap()).abs() < 1e-4);
    assert!((after["aabb"][2].as_f64().unwrap() - 120.0).abs() < 1e-2);
    assert!((after["aabb"][3].as_f64().unwrap() - 50.0).abs() < 1e-2);

    assert!(e.draw(Some(anim), 0.5).unwrap() > 0);

    // Deleting Text cascades through child TextRun and keyed animation properties, and undo restores all.
    apply(&mut e, json!([{"op": "delete", "id": tid}]));
    assert!(
        e.query(&Query::Text {
            id: tid,
            animation: None,
            time: 0.0,
        })
        .is_err()
    );
    assert!(e.undo().unwrap());
    assert_eq!(
        query(&mut e, json!({"query": "text", "id": tid}))["runs"][0]["id"],
        run_id
    );
}

#[test]
fn text_follows_a_shape_until_the_shape_is_deleted() {
    let mut e = Editor::new();
    let font = apply(
        &mut e,
        json!([{"op": "create", "object": {"type": "FontAsset", "props": {"name": "Roboto", "bytes": roboto_b64()}}}]),
    )[0];
    let made = apply(
        &mut e,
        json!([
            {"op": "addText", "parentId": 1, "rect": [0, 0, 200, 60], "text": "Around", "fontId": font},
            {"op": "addShape", "parentId": 1, "kind": "ellipse", "rect": [200, 100, 100, 100]},
        ]),
    );
    let (text, shape) = (made[0], made[1]);
    apply(
        &mut e,
        json!([{"op": "set", "id": text, "key": "textPathId", "value": shape}]),
    );
    let info = query(&mut e, json!({"query": "text", "id": text}));
    assert_eq!(info["textPathId"], shape);
    assert_eq!(info["textPathOffset"].as_f64(), Some(0.0));
    let left = |e: &mut Editor| {
        let b = query(e, json!({"query": "bounds", "ids": [text]}));
        b["aabb"][0].as_f64().unwrap()
    };
    let on_ring = left(&mut e);
    assert!(on_ring > 150.0, "{on_ring}");
    // Live moves of the shape carry the text along.
    apply(
        &mut e,
        json!([{"op": "transform", "ids": [shape], "matrix": [1, 0, 0, 1, 40, 0]}]),
    );
    assert!((left(&mut e) - on_ring - 40.0).abs() < 0.01);
    // Text on a path has no box of its own: a new size scales its letters.
    let width = |e: &mut Editor| {
        let b = query(e, json!({"query": "bounds", "ids": [text]}));
        b["aabb"][2].as_f64().unwrap()
    };
    let wide = width(&mut e);
    apply(
        &mut e,
        json!([{"op": "setSize", "ids": [text], "width": wide * 1.5}]),
    );
    let props = query(&mut e, json!({"query": "props", "ids": [text]}));
    assert_eq!(props["width"]["value"].as_f64(), Some(200.0), "{props}");
    assert!(width(&mut e) > wide * 1.05);
    assert!(e.undo().unwrap());
    // A copy follows the same shape.
    let copy = apply(&mut e, json!([{"op": "duplicate", "ids": [text]}]))[0];
    assert_eq!(
        query(&mut e, json!({"query": "text", "id": copy}))["textPathId"],
        shape
    );
    // Without its shape the text stands straight in its own box again.
    apply(&mut e, json!([{"op": "delete", "id": shape}]));
    assert!(query(&mut e, json!({"query": "text", "id": text}))["textPathId"].is_null());
    assert!(left(&mut e) < 1.0);
}
