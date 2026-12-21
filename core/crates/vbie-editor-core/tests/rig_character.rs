//! End-to-end tests for `rig_character` (Q14): one undo step composing Q1 fit, Q8 pivots,
//! Q6 seam feathering, auto 2-bone bend chains, and Q7 meshes on bendable parts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_reference_tool, call_tool};
use vbie_raster::Pixmap;

fn paint_rect(pix: &mut Pixmap, x0: u32, y0: u32, x1: u32, y1: u32, rgba: [u8; 4]) {
    let w = pix.width();
    let px = pix.data_mut().as_chunks_mut::<4>().0;
    for y in y0..y1 {
        for x in x0..x1 {
            px[(y * w + x) as usize] = rgba;
        }
    }
}

fn constructed_character_png() -> Vec<u8> {
    let mut pix = Pixmap::new(240, 240).unwrap();
    // Solid white background so matte/foreground strips it cleanly.
    paint_rect(&mut pix, 0, 0, 240, 240, [255, 255, 255, 255]);
    // Torso (boxy, not auto-meshed).
    paint_rect(&mut pix, 84, 96, 156, 176, [220, 110, 150, 255]);
    // Head (boxy, not auto-meshed).
    paint_rect(&mut pix, 88, 36, 152, 98, [245, 160, 185, 255]);
    // Arm extending right (keyword + aspect > 2.5 -> auto-meshed with 2-bone bend chain).
    paint_rect(&mut pix, 150, 108, 224, 130, [235, 130, 165, 255]);
    // Tail extending left (keyword + aspect > 2.5 -> auto-meshed with 2-bone bend chain).
    paint_rect(&mut pix, 18, 150, 90, 170, [195, 85, 130, 255]);
    pix.encode_png().unwrap()
}

fn character_parts() -> Value {
    json!([
        {
            "name": "body",
            "outline": [[0.34, 0.39], [0.66, 0.39], [0.66, 0.74], [0.34, 0.74]],
            "pivot": [0.50, 0.65]
        },
        {
            "name": "head",
            "parent": "body",
            "outline": [[0.36, 0.14], [0.64, 0.14], [0.64, 0.42], [0.36, 0.42]],
            "pivot": [0.50, 0.40]
        },
        {
            "name": "arm",
            "parent": "body",
            "outline": [[0.62, 0.44], [0.95, 0.44], [0.95, 0.56], [0.62, 0.56]],
            "pivot": [0.64, 0.50]
        },
        {
            "name": "tail",
            "parent": 0,
            "outline": [[0.06, 0.61], [0.38, 0.61], [0.38, 0.72], [0.06, 0.72]],
            "pivot": [0.36, 0.66]
        }
    ])
}

fn call_rig(ed: &mut Editor, png: &[u8], args: Value) -> Value {
    match call_reference_tool(ed, "rig_character", &args, png).unwrap() {
        ToolResult::Json(v) => v,
        _ => panic!("expected JSON"),
    }
}

#[test]
fn rig_character_builds_bones_auto_meshes_and_undoes_in_one_step() {
    let png = constructed_character_png();
    let mut ed = Editor::new();
    let initial_count = ed.document().objects.len();

    let report = call_rig(
        &mut ed,
        &png,
        json!({
            "name": "Hero",
            "at": [200.0, 200.0],
            "fit": "artboard",
            "parts": character_parts()
        }),
    );

    let bones = report["bones"].as_array().unwrap();
    let meshes = report["meshes"].as_array().unwrap();
    assert_eq!(bones.len(), 4);
    assert_eq!(bones[0]["name"], "body");
    assert_eq!(bones[1]["parentBoneId"], bones[0]["boneId"]);
    assert_eq!(bones[2]["parentBoneId"], bones[0]["boneId"]);
    assert_eq!(bones[3]["parentBoneId"], bones[0]["boneId"]);
    assert_eq!(meshes.len(), 2, "expected arm and tail meshes: {report}");
    assert!(bones[0].get("bendBoneIds").is_none());
    assert!(bones[1].get("bendBoneIds").is_none());
    assert_eq!(bones[2]["bendBoneIds"].as_array().unwrap().len(), 2);
    assert_eq!(bones[3]["bendBoneIds"].as_array().unwrap().len(), 2);

    let valid = match call_tool(&mut ed, "validate", &json!({}), &[]).unwrap() {
        ToolResult::Json(v) => v,
        _ => panic!("expected JSON"),
    };
    assert_eq!(valid["valid"], true, "valid={valid}");
    assert_eq!(valid["minRuntime"], json!({ "major": 1, "minor": 7 }));

    // Bend the arm's tip bone and confirm render_frame succeeds cleanly.
    let tip_id = bones[2]["bendBoneIds"][1].as_u64().unwrap() as u32;
    call_tool(
        &mut ed,
        "set_property",
        &json!({ "id": tip_id, "key": "rotation", "value": 0.65 }),
        &[],
    )
    .unwrap();
    let frame = ed.render_frame(None, 0.0, 128, 128).unwrap();
    let pix = Pixmap::decode_png(&frame).unwrap();
    assert!(pix.pixels().iter().any(|p| p.alpha() > 200));

    // Undo the bend, then ONE undo removes the entire character rig cleanly.
    assert!(ed.undo().unwrap());
    assert!(ed.undo().unwrap());
    assert_eq!(ed.document().objects.len(), initial_count);
}

#[test]
fn rig_character_respects_mesh_none_and_handles_pink_character_fixture() {
    let png = constructed_character_png();
    let mut ed = Editor::new();
    let report = call_rig(
        &mut ed,
        &png,
        json!({
            "name": "RigidHero",
            "fit": { "width": 200.0, "height": 200.0 },
            "mesh": "none",
            "parts": character_parts()
        }),
    );
    assert_eq!(report["meshes"].as_array().unwrap().len(), 0);

    // Offline verification against packages/agent-gateway/eval/fixtures/pink-character.png.
    let fixture = format!(
        "{}/../../../packages/agent-gateway/eval/fixtures/pink-character.png",
        env!("CARGO_MANIFEST_DIR")
    );
    let pink = std::fs::read(fixture).unwrap();
    let mut pink_ed = Editor::new();
    let pink_report = call_rig(
        &mut pink_ed,
        &pink,
        json!({
            "name": "PinkChar",
            "at": [250.0, 250.0],
            "fit": "artboard",
            "parts": [
                { "name": "body", "outline": [[0.25, 0.35], [0.75, 0.35], [0.75, 0.85], [0.25, 0.85]], "pivot": [0.5, 0.7] },
                { "name": "head", "parent": "body", "outline": [[0.25, 0.08], [0.75, 0.08], [0.75, 0.45], [0.25, 0.45]], "pivot": [0.5, 0.42] },
                { "name": "earLeft", "parent": "head", "outline": [[0.20, 0.02], [0.42, 0.02], [0.42, 0.25], [0.20, 0.25]], "pivot": [0.35, 0.22] }
            ]
        }),
    );
    assert_eq!(pink_report["bones"].as_array().unwrap().len(), 3);
    assert!(pink_ed.undo().unwrap());
}

#[test]
fn rig_character_rejects_bad_parents_and_avoids_substring_auto_mesh() {
    let png = constructed_character_png();
    let mut ed = Editor::new();
    // Empty parts list rejected before falling back to component split.
    assert!(
        call_reference_tool(
            &mut ed,
            "rig_character",
            &json!({ "name": "Empty", "fit": "artboard", "parts": [] }),
            &png
        )
        .is_err()
    );
    // Forward index and unknown name rejected.
    assert!(
        call_reference_tool(
            &mut ed,
            "rig_character",
            &json!({
                "name": "BadIdx", "fit": "artboard",
                "parts": [{ "name": "body", "parent": 0, "outline": [[0.34, 0.39], [0.66, 0.39], [0.66, 0.74], [0.34, 0.74]] }]
            }),
            &png
        )
        .is_err()
    );
    assert!(
        call_reference_tool(
            &mut ed,
            "rig_character",
            &json!({
                "name": "BadName", "fit": "artboard",
                "parts": [{ "name": "body", "parent": "missing", "outline": [[0.34, 0.39], [0.66, 0.39], [0.66, 0.74], [0.34, 0.74]] }]
            }),
            &png
        )
        .is_err()
    );
    // Duplicate earlier parent name rejected.
    assert!(
        call_reference_tool(
            &mut ed,
            "rig_character",
            &json!({
                "name": "DupName", "fit": "artboard",
                "parts": [
                    { "name": "body", "outline": [[0.34, 0.39], [0.66, 0.39], [0.66, 0.74], [0.34, 0.74]] },
                    { "name": "body", "outline": [[0.36, 0.14], [0.64, 0.14], [0.64, 0.42], [0.36, 0.42]] },
                    { "name": "arm", "parent": "body", "outline": [[0.62, 0.44], [0.95, 0.44], [0.95, 0.56], [0.62, 0.56]] }
                ]
            }),
            &png
        )
        .is_err()
    );
    // "heart" and "armchair" must NOT trigger keyword auto-meshing; "earLeft" MUST match.
    let report = call_rig(
        &mut ed,
        &png,
        json!({
            "name": "Tokens",
            "fit": "artboard",
            "parts": [
                { "name": "heart", "outline": [[0.34, 0.39], [0.66, 0.39], [0.66, 0.74], [0.34, 0.74]] },
                { "name": "armchair", "parent": "heart", "outline": [[0.36, 0.14], [0.64, 0.14], [0.64, 0.42], [0.36, 0.42]] }
            ]
        }),
    );
    assert_eq!(
        report["meshes"].as_array().unwrap().len(),
        0,
        "report={report}"
    );
}
