#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value as Json, json};
use vbie_editor_core::tools::{ToolResult, call_reference_tool, call_tool};
use vbie_editor_core::{Command, Editor, parse_commands};
use vbie_raster::Pixmap;

fn apply(editor: &mut Editor, cmds: Json) {
    let parsed: Vec<Command> = parse_commands(&cmds.to_string()).unwrap();
    editor.apply(&parsed).unwrap();
}

fn quality(editor: &mut Editor, args: Json) -> Json {
    match call_tool(editor, "quality_report", &args, &[]).unwrap() {
        ToolResult::Json(v) => v,
        _ => panic!("expected JSON"),
    }
}

fn quality_with_ref(editor: &mut Editor, args: Json, png: &[u8]) -> Json {
    match call_reference_tool(editor, "quality_report", &args, png).unwrap() {
        ToolResult::Json(v) => v,
        _ => panic!("expected JSON"),
    }
}

fn solid_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut pix = Pixmap::new(w, h).unwrap();
    for px in pix.data_mut().as_chunks_mut::<4>().0 {
        *px = rgba;
    }
    pix.encode_png().unwrap()
}

fn stripes_png(w: u32, h: u32) -> Vec<u8> {
    let mut pix = Pixmap::new(w, h).unwrap();
    for (i, px) in pix.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = i as u32 % w;
        *px = if x.is_multiple_of(2) {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        };
    }
    pix.encode_png().unwrap()
}

#[test]
fn quality_report_enforces_size_and_render_bounds() {
    let mut editor = Editor::new();
    assert!(call_tool(&mut editor, "quality_report", &json!({ "width": 513 }), &[]).is_err());
    assert!(call_tool(&mut editor, "quality_report", &json!({ "height": 8 }), &[]).is_err());
    let report = quality(&mut editor, json!({ "width": 128, "height": 128 }));
    assert!(report["renders"].as_u64().unwrap() <= 16);
    assert!(report["fidelity"].is_null());
}

#[test]
fn stillness_distinguishes_moving_from_frozen_animation() {
    let mut frozen = Editor::new();
    apply(
        &mut frozen,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 10, "parentId": 1, "props": { "name": "Dot", "x": 200.0, "y": 200.0 }, "children": [
                { "type": "Rect", "props": { "width": 100.0, "height": 100.0 } },
                { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#FF4466" } }] }
            ] } },
            { "op": "addAnimation", "name": "Still", "duration": 1.0, "loop": "loop" }
        ]),
    );
    let anim = frozen
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == vbie_schema::types::ANIMATION)
        .unwrap()
        .id();
    apply(
        &mut frozen,
        json!([
            { "op": "setKeyframe", "animationId": anim, "id": 10, "key": "x", "time": 0.0, "value": 200.0 },
            { "op": "setKeyframe", "animationId": anim, "id": 10, "key": "x", "time": 1.0, "value": 200.0 }
        ]),
    );
    let bad = quality(&mut frozen, json!({ "width": 64, "height": 64 }));
    assert_eq!(bad["stillness"]["passed"], false);
    assert_eq!(bad["passed"], false);

    apply(
        &mut frozen,
        json!([
            { "op": "setKeyframe", "animationId": anim, "id": 10, "key": "x", "time": 0.5, "value": 360.0 }
        ]),
    );
    let good = quality(&mut frozen, json!({ "width": 64, "height": 64 }));
    assert_eq!(good["stillness"]["passed"], true);
}

#[test]
fn joint_gaps_catches_detached_child_bone_and_passes_covered_joint() {
    let mut editor = Editor::new();
    apply(
        &mut editor,
        json!([
            { "op": "create", "object": { "type": "Bone", "id": 10, "parentId": 1, "props": { "name": "Body", "x": 250.0, "y": 250.0, "boneLength": 60.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 11, "parentId": 10, "props": { "name": "Arm", "x": 60.0, "y": 0.0, "boneLength": 60.0 } } },
            { "op": "addAnimation", "name": "Wave", "duration": 1.0, "loop": "loop" }
        ]),
    );
    // Nothing drawn at bone 11's joint -> gap (alpha 0).
    let bad = quality(&mut editor, json!({ "width": 128, "height": 128 }));
    assert_eq!(bad["jointGaps"]["passed"], false);
    assert_eq!(bad["jointGaps"]["minAlpha"], 0);

    // Draw a solid red square covering the joint at bone 11 (x=0,y=0 local to bone 11).
    apply(
        &mut editor,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 20, "parentId": 11, "props": { "name": "Shoulder", "x": 0.0, "y": 0.0 }, "children": [
                { "type": "Rect", "props": { "width": 80.0, "height": 80.0 } },
                { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#FF0000" } }] }
            ] } }
        ]),
    );
    let good = quality(&mut editor, json!({ "width": 128, "height": 128 }));
    assert_eq!(good["jointGaps"]["passed"], true);
    assert!(good["jointGaps"]["minAlpha"].as_u64().unwrap() >= 200);
}

#[test]
fn aliasing_separates_clean_vector_from_high_frequency_downscaled_raster() {
    // Clean large solid square (sharp vector).
    let mut clean = Editor::new();
    apply(
        &mut clean,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 10, "parentId": 1, "props": { "name": "Card", "x": 250.0, "y": 250.0 }, "children": [
                { "type": "Rect", "props": { "width": 200.0, "height": 200.0 } },
                { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#3366FF" } }] }
            ] } }
        ]),
    );
    let good = quality(&mut clean, json!({ "width": 128, "height": 128 }));
    assert_eq!(good["aliasing"]["passed"], true, "good={good}");

    // At about 74% scale the stripe raster has not reached its first mip level.
    let mut aliased = Editor::new();
    let stripes = stripes_png(52, 52);
    let bytes_b64 = base64_encode(&stripes);
    apply(
        &mut aliased,
        json!([
            { "op": "create", "object": { "type": "ImageAsset", "id": 10, "props": { "mime": "png", "bytes": bytes_b64 } } },
            { "op": "create", "object": { "type": "Image", "id": 11, "parentId": 1, "props": { "name": "Stripes", "assetId": 10, "x": 250.0, "y": 250.0, "width": 120.0, "height": 120.0 } } }
        ]),
    );
    let bad = quality(&mut aliased, json!({ "width": 128, "height": 128 }));
    assert!(
        bad["aliasing"]["score"].as_f64().unwrap() > good["aliasing"]["score"].as_f64().unwrap(),
        "aliased score {} should exceed clean score {}",
        bad["aliasing"]["score"],
        good["aliasing"]["score"]
    );
    assert_eq!(bad["aliasing"]["passed"], false, "bad={bad}");

    // At 12 px in the 1× render, both renders select mips and the edges are pixel-aligned.
    apply(
        &mut aliased,
        json!([
            { "op": "set", "id": 11, "key": "width", "value": 37.5 },
            { "op": "set", "id": 11, "key": "height", "value": 37.5 }
        ]),
    );
    let filtered = quality(&mut aliased, json!({ "width": 128, "height": 128 }));
    assert_eq!(filtered["aliasing"]["passed"], true, "filtered={filtered}");
}

#[test]
fn fidelity_compares_draft_palette_to_attached_reference() {
    let mut editor = Editor::new();
    apply(
        &mut editor,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 10, "parentId": 1, "props": { "name": "Bg", "x": 250.0, "y": 250.0 }, "children": [
                { "type": "Rect", "props": { "width": 400.0, "height": 400.0 } },
                { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#FF0000" } }] }
            ] } }
        ]),
    );
    let red_ref = solid_png(64, 64, [255, 0, 0, 255]);
    let green_ref = solid_png(64, 64, [0, 255, 0, 255]);
    let good = quality_with_ref(&mut editor, json!({ "width": 64, "height": 64 }), &red_ref);
    assert_eq!(good["fidelity"]["passed"], true, "good={good}");
    assert!(good["fidelity"]["distance"].as_f64().unwrap() < 5.0);

    let bad = quality_with_ref(
        &mut editor,
        json!({ "width": 64, "height": 64 }),
        &green_ref,
    );
    assert_eq!(bad["fidelity"]["passed"], false, "bad={bad}");
    assert!(bad["fidelity"]["distance"].as_f64().unwrap() > 100.0);

    let mut empty = Editor::new();
    let empty_report = quality_with_ref(&mut empty, json!({ "width": 64, "height": 64 }), &red_ref);
    assert_eq!(
        empty_report["fidelity"]["passed"], false,
        "empty={empty_report}"
    );
    assert_eq!(empty_report["fidelity"]["distance"], 441.7);

    // Semi-transparent-only pixels (alpha < ALPHA_CUTOFF=128) also yield max distance instead of error.
    let mut faint = Editor::new();
    apply(
        &mut faint,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 10, "parentId": 1, "props": { "name": "Faint", "x": 250.0, "y": 250.0 }, "children": [
                { "type": "Rect", "props": { "width": 300.0, "height": 300.0 } },
                { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#64FF0000" } }] }
            ] } }
        ]),
    );
    let faint_report = quality_with_ref(&mut faint, json!({ "width": 64, "height": 64 }), &red_ref);
    assert_eq!(
        faint_report["fidelity"]["passed"], false,
        "faint={faint_report}"
    );
    assert_eq!(faint_report["fidelity"]["distance"], 441.7);

    // Full-bleed solid red canvas strips to empty foreground, then falls back to opaque frame0.
    let mut full = Editor::new();
    apply(
        &mut full,
        json!([
            { "op": "create", "object": { "type": "Shape", "id": 10, "parentId": 1, "props": { "name": "Full", "x": 250.0, "y": 250.0 }, "children": [
                { "type": "Rect", "props": { "width": 1000.0, "height": 1000.0 } },
                { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#FF0000" } }] }
            ] } }
        ]),
    );
    let full_report = quality_with_ref(&mut full, json!({ "width": 64, "height": 64 }), &red_ref);
    assert_eq!(
        full_report["fidelity"]["passed"], true,
        "full={full_report}"
    );
    assert!(full_report["fidelity"]["distance"].as_f64().unwrap() < 5.0);
}

#[test]
fn quality_report_handles_large_dimensions_invalid_animation_and_joint_cap() {
    let mut editor = Editor::new();
    assert!(
        call_tool(
            &mut editor,
            "quality_report",
            &json!({ "animation": 9999 }),
            &[]
        )
        .is_err()
    );

    let hi = quality(&mut editor, json!({ "width": 300, "height": 300 }));
    assert_eq!(hi["aliasing"]["measuredWidth"], 150);
    assert_eq!(hi["aliasing"]["measuredHeight"], 150);

    // 6-bone chain -> 5 child bones -> truncated to MAX_JOINTS (4), reported explicitly.
    apply(
        &mut editor,
        json!([
            { "op": "create", "object": { "type": "Bone", "id": 10, "parentId": 1, "props": { "name": "B0", "x": 100.0, "y": 100.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 11, "parentId": 10, "props": { "name": "B1", "x": 20.0, "y": 0.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 12, "parentId": 11, "props": { "name": "B2", "x": 20.0, "y": 0.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 13, "parentId": 12, "props": { "name": "B3", "x": 20.0, "y": 0.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 14, "parentId": 13, "props": { "name": "B4", "x": 20.0, "y": 0.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 15, "parentId": 14, "props": { "name": "B5", "x": 20.0, "y": 0.0 } } }
        ]),
    );
    let r = quality(&mut editor, json!({ "width": 64, "height": 64 }));
    assert_eq!(r["jointGaps"]["totalJoints"], 5);
    assert_eq!(r["jointGaps"]["truncated"], true);
    assert_eq!(r["jointGaps"]["joints"].as_array().unwrap().len(), 4);
    assert!(r["renders"].as_u64().unwrap() <= 16);
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
