#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value as Json, json};
use vbie_editor_core::tools::{ToolResult, call_tool};
use vbie_editor_core::{Command, Editor, parse_commands};
use vbie_schema::{props, types};

fn apply(editor: &mut Editor, cmds: Json) {
    let parsed: Vec<Command> = parse_commands(&cmds.to_string()).unwrap();
    editor.apply(&parsed).unwrap();
}

fn setup_rig(duration: f32) -> (Editor, u32) {
    let mut editor = Editor::new();
    apply(
        &mut editor,
        json!([
            { "op": "create", "object": { "type": "Bone", "id": 10, "parentId": 1, "props": { "name": "Root", "x": 200.0, "y": 200.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 11, "parentId": 10, "props": { "name": "Mid", "x": 30.0, "y": 0.0 } } },
            { "op": "create", "object": { "type": "Bone", "id": 12, "parentId": 11, "props": { "name": "Tip", "x": 30.0, "y": 0.0 } } },
            { "op": "addAnimation", "name": "Idle", "duration": duration, "loop": "loop" }
        ]),
    );
    let anim = editor
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == types::ANIMATION)
        .unwrap()
        .id();
    (editor, anim)
}

fn keys_for(editor: &Editor, anim: u32, target: u32, prop: &str) -> Vec<(f32, f32)> {
    let prop_key = vbie_schema::prop_by_name(prop).unwrap().key;
    let objects = &editor.document().objects;
    let mut out = Vec::new();
    for kp in objects.iter() {
        if kp.parent_id() != Some(anim)
            || kp.type_key != types::KEYED_PROPERTY
            || kp.reference(props::OBJECT_ID) != Some(target)
            || !matches!(kp.get(props::PROPERTY), Some(vbie_format::Value::Uint(p)) if *p == u32::from(prop_key))
        {
            continue;
        }
        for kf in objects.iter().filter(|o| o.parent_id() == Some(kp.id())) {
            let t = match kf.get(props::TIME) {
                Some(vbie_format::Value::Float(v)) => *v,
                _ => 0.0,
            };
            let v = match kf.get(props::VALUE) {
                Some(vbie_format::Value::Float(v)) => *v,
                _ => 0.0,
            };
            out.push((t, v));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn assert_no_loop_seam(editor: &mut Editor, preset: &str) {
    let ToolResult::Json(report) = call_tool(editor, "validate", &json!({}), &[]).unwrap() else {
        panic!("expected JSON");
    };
    let bad: Vec<_> = report["motion"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| matches!(w["kind"].as_str(), Some("loopSeam" | "abrupt" | "linear")))
        .collect();
    assert!(bad.is_empty(), "preset {preset} had lint warnings: {bad:?}");
}

#[test]
fn breathe_blink_and_idle_sway_produce_exact_seamless_keyframes() {
    let (mut e1, a1) = setup_rig(2.4);
    call_tool(
        &mut e1,
        "animate_preset",
        &json!({ "animationId": a1, "targets": [10], "preset": "breathe", "duration": 2.4, "intensity": 1.0 }),
        &[],
    )
    .unwrap();
    let sx = keys_for(&e1, a1, 10, "scaleX");
    assert_eq!(sx.len(), 3);
    assert!((sx[0].1 - 1.0).abs() < 1e-4);
    assert!((sx[1].0 - 1.2).abs() < 1e-4);
    assert!((sx[1].1 - 1.02).abs() < 1e-4);
    assert!((sx[2].1 - 1.0).abs() < 1e-4);
    assert_no_loop_seam(&mut e1, "breathe");
    assert!(e1.undo().unwrap());
    assert!(keys_for(&e1, a1, 10, "scaleX").is_empty());

    let (mut e2, a2) = setup_rig(4.0);
    call_tool(
        &mut e2,
        "animate_preset",
        &json!({ "animationId": a2, "targets": [10], "preset": "blink", "duration": 4.0, "intensity": 1.0, "seed": 7 }),
        &[],
    )
    .unwrap();
    let sy = keys_for(&e2, a2, 10, "scaleY");
    assert!(sy.len() >= 5, "expected seeded blink keys, got {sy:?}");
    assert!((sy[0].1 - 1.0).abs() < 1e-4);
    assert!(sy.iter().any(|&(_, v)| (v - 0.1).abs() < 1e-4));
    assert!((sy.last().unwrap().1 - 1.0).abs() < 1e-4);
    assert_no_loop_seam(&mut e2, "blink");

    let (mut e3, a3) = setup_rig(3.0);
    call_tool(
        &mut e3,
        "animate_preset",
        &json!({ "animationId": a3, "targets": [10], "preset": "idleSway", "duration": 3.0, "intensity": 1.0 }),
        &[],
    )
    .unwrap();
    let rot = keys_for(&e3, a3, 10, "rotation");
    assert_eq!(rot.len(), 4);
    assert!((rot[1].1 - 2.0_f32.to_radians()).abs() < 1e-4);
    assert!((rot[2].1 + 2.0_f32.to_radians()).abs() < 1e-4);
    assert!((rot[3].1 - 0.0).abs() < 1e-4);
    assert_no_loop_seam(&mut e3, "idleSway");
}

#[test]
fn ear_flick_hop_nod_tail_wag_and_wave_loop_seamlessly_with_chain_overlap() {
    for (preset, duration, targets) in [
        ("earFlick", 1.2, json!([10])),
        ("hop", 1.0, json!([10])),
        ("nod", 1.0, json!([10])),
        ("tailWag", 1.2, json!([10, 11, 12])),
        ("wave", 1.2, json!([10, 11, 12])),
    ] {
        let (mut editor, anim) = setup_rig(duration);
        let res = call_tool(
            &mut editor,
            "animate_preset",
            &json!({
                "animationId": anim,
                "targets": targets,
                "preset": preset,
                "duration": duration,
                "intensity": 1.0,
            }),
            &[],
        )
        .unwrap();
        let ToolResult::Json(val) = res else {
            panic!("expected JSON");
        };
        assert!(val["createdKeyframes"].as_u64().unwrap() >= 4);
        assert_no_loop_seam(&mut editor, preset);

        if preset == "tailWag" || preset == "wave" {
            let root = keys_for(&editor, anim, 10, "rotation");
            let child = keys_for(&editor, anim, 11, "rotation");
            let tip = keys_for(&editor, anim, 12, "rotation");
            assert_eq!(root.len(), 4);
            assert_eq!(child.len(), 4);
            assert_eq!(tip.len(), 4);
            assert!(
                child[1].0 > root[1].0,
                "child peak {} must lag root peak {} in {preset}",
                child[1].0,
                root[1].0
            );
            assert!(
                tip[1].0 > child[1].0,
                "tip peak {} must lag child peak {} in {preset}",
                tip[1].0,
                child[1].0
            );
        }
        if preset == "hop" {
            let y = keys_for(&editor, anim, 10, "y");
            let sx = keys_for(&editor, anim, 10, "scaleX");
            let sy = keys_for(&editor, anim, 10, "scaleY");
            assert_eq!(y.len(), 5);
            assert!((y[1].1 - 206.0).abs() < 1e-3);
            assert!((y[2].1 - 164.0).abs() < 1e-3);
            assert!((y[3].1 - 208.0).abs() < 1e-3);
            assert!((y[4].1 - 200.0).abs() < 1e-3);
            assert!((sx[1].1 - 1.12).abs() < 1e-4 && (sy[1].1 - 0.88).abs() < 1e-4);
            assert!((sx[3].1 - 1.16).abs() < 1e-4 && (sy[3].1 - 0.84).abs() < 1e-4);
        }
        if preset == "earFlick" {
            let r = keys_for(&editor, anim, 10, "rotation");
            assert_eq!(r.len(), 5);
            assert!((r[1].1 - 18.0_f32.to_radians()).abs() < 1e-4);
            assert!((r[2].1 + 6.0_f32.to_radians()).abs() < 1e-4);
            assert!((r[3].0 - 1.2 * 0.33).abs() < 1e-4 && r[3].1.abs() < 1e-4);
            assert!(r[4].1.abs() < 1e-4);
        }
        if preset == "nod" {
            let r = keys_for(&editor, anim, 10, "rotation");
            assert_eq!(r.len(), 4);
            assert!((r[1].1 - 12.0_f32.to_radians()).abs() < 1e-4);
            assert!((r[2].0 - 0.70).abs() < 1e-4 && (r[2].1 + 4.0_f32.to_radians()).abs() < 1e-4);
            assert!(r[3].1.abs() < 1e-4);
        }
    }

    // Mirrored eye (negative scaleY) closes toward zero instead of flipping.
    let (mut e_neg, a_neg) = setup_rig(4.0);
    apply(
        &mut e_neg,
        json!([{ "op": "set", "id": 10, "key": "scaleY", "value": -1.0 }]),
    );
    call_tool(
        &mut e_neg,
        "animate_preset",
        &json!({ "animationId": a_neg, "targets": [10], "preset": "blink", "duration": 4.0, "intensity": 1.0, "seed": 7 }),
        &[],
    )
    .unwrap();
    let sy_neg = keys_for(&e_neg, a_neg, 10, "scaleY");
    assert!(sy_neg.iter().any(|&(_, v)| (v + 0.1).abs() < 1e-4));
    assert!((sy_neg[0].1 + 1.0).abs() < 1e-4 && (sy_neg.last().unwrap().1 + 1.0).abs() < 1e-4);
}
