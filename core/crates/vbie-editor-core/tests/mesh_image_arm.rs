//! Scenario test and generator for `fixtures/mesh-image-arm.vbie.json` (Q7).
//! Builds a 2-bone skinned image arm bent 60° using `mesh_image_part` and proves the joint midpoint
//! stays opaque (alpha >= 250) across a rendered strip. Run with `VBIE_UPDATE_GOLDEN=1` to write
//! the fixture.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use serde_json::{Value, json};
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool};
use vbie_raster::Pixmap;

fn call(editor: &mut Editor, name: &str, args: Value) -> Value {
    match call_tool(editor, name, &args, &[]) {
        Ok(ToolResult::Json(v)) => v,
        Ok(ToolResult::Png(_)) => panic!("{name} returned unexpected PNG"),
        Err(e) => panic!("{name} failed: {e}"),
    }
}

fn capsule_arm_png() -> Vec<u8> {
    let (w, h) = (160u32, 52u32);
    let mut pix = Pixmap::new(w, h).unwrap();
    let px = pix.data_mut().as_chunks_mut::<4>().0;
    let (ax, ay, bx, _by, r) = (26.0_f32, 26.0_f32, 134.0_f32, 26.0_f32, 18.0_f32);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let t = ((fx - ax) / (bx - ax)).clamp(0.0, 1.0);
            let cx = ax + t * (bx - ax);
            let d = (fx - cx).hypot(fy - ay);
            if d > r + 1.0 {
                continue;
            }
            let a = if d <= r - 0.5 {
                255u8
            } else {
                (((r + 1.0 - d) / 1.5).clamp(0.0, 1.0) * 255.0).round() as u8
            };
            // Warm peach-to-coral gradient with a subtle joint stripe at the elbow.
            let shade = (1.0 - ((fy - ay) / r) * 0.25).clamp(0.65, 1.15);
            let band = if (fx - 80.0).abs() < 4.0 { 0.82 } else { 1.0 };
            let cr = ((245.0 * (1.0 - 0.2 * t) * shade * band).clamp(0.0, 255.0)) as u8;
            let cg = ((165.0 * (1.0 - 0.35 * t) * shade * band).clamp(0.0, 255.0)) as u8;
            let cb = ((125.0 * (1.0 + 0.25 * t) * shade * band).clamp(0.0, 255.0)) as u8;
            let premul = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
            px[(y * w + x) as usize] = [premul(cr), premul(cg), premul(cb), a];
        }
    }
    pix.encode_png().unwrap()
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

fn build_arm(with_bg: bool) -> (Editor, u32, u32, u32, u32) {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let png_b64 = base64_encode(&capsule_arm_png());
    let mut cmds = vec![
        json!({ "op": "set", "id": board, "key": "name", "value": "Main" }),
        json!({ "op": "set", "id": board, "key": "width", "value": 240 }),
        json!({ "op": "set", "id": board, "key": "height", "value": 160 }),
    ];
    if with_bg {
        cmds.push(json!({
            "op": "create",
            "object": {
                "type": "Shape", "parentId": board,
                "props": { "name": "Bg", "x": 120.0, "y": 80.0 },
                "children": [
                    { "type": "Rect", "props": { "width": 240.0, "height": 160.0 } },
                    { "type": "Fill", "children": [{ "type": "SolidColor", "props": { "color": "#FF0F172A" } }] }
                ]
            }
        }));
    }
    cmds.extend([
        json!({ "op": "create", "ref": "$asset", "object": { "type": "ImageAsset", "props": { "mime": "png", "bytes": png_b64 } } }),
        json!({ "op": "create", "ref": "$img", "object": { "type": "Image", "parentId": board, "props": { "name": "Arm", "assetId": "$asset", "x": 120.0, "y": 80.0, "width": 160.0, "height": 52.0 } } }),
        json!({ "op": "create", "ref": "$upper", "object": { "type": "Bone", "parentId": board, "props": { "name": "UpperArm", "x": 66.0, "y": 80.0, "boneLength": 54.0 } } }),
        json!({ "op": "create", "ref": "$lower", "object": { "type": "Bone", "parentId": "$upper", "props": { "name": "LowerArm", "x": 54.0, "y": 0.0, "boneLength": 54.0 } } }),
        json!({ "op": "addAnimation", "ref": "$anim", "name": "Bend", "duration": 1.0, "loop": "loop" }),
    ]);
    call(&mut editor, "apply_commands", json!({ "commands": cmds }));

    let doc = editor.document();
    let find_id = |name: &str| {
        doc.objects
            .iter()
            .find(|o| {
                o.get(vbie_schema::props::NAME).and_then(|v| match v {
                    vbie_format::Value::String(s) => Some(s.as_str()),
                    _ => None,
                }) == Some(name)
            })
            .unwrap()
            .id()
    };
    let img_id = find_id("Arm");
    let upper_id = find_id("UpperArm");
    let lower_id = find_id("LowerArm");
    let anim_id = doc
        .objects
        .iter()
        .find(|o| o.type_key == vbie_schema::types::ANIMATION)
        .unwrap()
        .id();

    let bend_rad = 60.0_f32.to_radians();
    call(
        &mut editor,
        "add_keyframes",
        json!({
            "animationId": anim_id,
            "keyframes": [
                { "id": lower_id, "key": "rotation", "time": 0.0, "value": 0.0 },
                { "id": lower_id, "key": "rotation", "time": 0.5, "value": bend_rad },
                { "id": lower_id, "key": "rotation", "time": 1.0, "value": 0.0 }
            ]
        }),
    );
    (editor, img_id, upper_id, lower_id, anim_id)
}

#[test]
fn mesh_image_arm_bends_without_joint_gap_and_matches_fixture() {
    // Transparent background lets us verify the joint midpoint's true alpha stays >= 250.
    let (mut transparent, img_id, upper_id, lower_id, anim_id) = build_arm(false);
    let summary = call(
        &mut transparent,
        "mesh_image_part",
        json!({
            "imageId": img_id,
            "boneIds": [upper_id, lower_id],
            "density": "medium"
        }),
    );
    let verts = summary["vertices"].as_u64().unwrap();
    let tris = summary["triangles"].as_u64().unwrap();
    assert!((3..=512).contains(&verts), "verts={verts}");
    assert!((1..=8192).contains(&tris), "tris={tris}");

    // Single undo removes the Mesh cleanly, redo restores it.
    let mesh_count = |e: &Editor| {
        e.document()
            .objects
            .iter()
            .filter(|o| o.type_key == vbie_schema::types::MESH)
            .count()
    };
    assert_eq!(mesh_count(&transparent), 1);
    assert!(transparent.undo().unwrap());
    assert_eq!(mesh_count(&transparent), 0);
    assert!(transparent.redo().unwrap());
    assert_eq!(mesh_count(&transparent), 1);

    let strip_png = transparent
        .render_strip(Some(anim_id), 0.0, 1.0, 5, 240, 160)
        .unwrap();
    let strip = Pixmap::decode_png(&strip_png).unwrap();
    assert_eq!(strip.width(), 240 * 5 + 4);
    assert_eq!(strip.height(), 160);
    let px = strip.data().as_chunks::<4>().0;
    for frame in 0..5usize {
        let idx = 80 * strip.width() as usize + frame * 241 + 120;
        let alpha = px[idx][3];
        assert!(
            alpha >= 250,
            "joint midpoint gap at frame {frame}: alpha={alpha}"
        );
    }

    // Build and compare/update the committed fixture with dark background.
    let (mut fixture_ed, f_img, f_upper, f_lower, _) = build_arm(true);
    call(
        &mut fixture_ed,
        "mesh_image_part",
        json!({
            "imageId": f_img,
            "boneIds": [f_upper, f_lower],
            "density": "medium"
        }),
    );
    let valid = call(&mut fixture_ed, "validate", json!({}));
    assert_eq!(valid["valid"], true, "valid={valid}");
    assert_eq!(valid["minRuntime"], json!({ "major": 1, "minor": 7 }));

    let out_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures/mesh-image-arm.vbie.json");
    let json_text = fixture_ed.save_json();
    if std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::write(&out_path, &json_text).unwrap();
    } else {
        let existing = std::fs::read_to_string(&out_path).unwrap();
        assert_eq!(
            existing, json_text,
            "fixtures/mesh-image-arm.vbie.json out of date; run with VBIE_UPDATE_GOLDEN=1"
        );
    }
}

#[test]
fn mesh_image_part_validates_args_and_replaces_existing_mesh() {
    let (mut ed, img_id, upper_id, lower_id, _) = build_arm(false);
    // Reject invalid boneIds and falloff before decoding.
    assert!(
        call_tool(
            &mut ed,
            "mesh_image_part",
            &json!({ "imageId": img_id, "boneIds": [] }),
            &[]
        )
        .is_err()
    );
    assert!(
        call_tool(
            &mut ed,
            "mesh_image_part",
            &json!({ "imageId": img_id, "boneIds": [1, 2, 3, 4, 5] }),
            &[]
        )
        .is_err()
    );
    assert!(
        call_tool(
            &mut ed,
            "mesh_image_part",
            &json!({ "imageId": img_id, "boneIds": [upper_id], "falloff": 0.0 }),
            &[]
        )
        .is_err()
    );
    assert!(
        call_tool(
            &mut ed,
            "mesh_image_part",
            &json!({ "imageId": upper_id, "boneIds": [upper_id] }),
            &[]
        )
        .is_err()
    );

    let first = call(
        &mut ed,
        "mesh_image_part",
        json!({ "imageId": img_id, "boneIds": [upper_id], "density": "low" }),
    );
    let second = call(
        &mut ed,
        "mesh_image_part",
        json!({ "imageId": img_id, "boneIds": [upper_id, lower_id], "density": "high" }),
    );
    assert_ne!(first["meshId"], second["meshId"]);
    let meshes = ed
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == vbie_schema::types::MESH)
        .count();
    assert_eq!(meshes, 1);
}
