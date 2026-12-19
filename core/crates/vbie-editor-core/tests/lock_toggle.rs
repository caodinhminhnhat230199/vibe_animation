//! The padlock Lock/Unlock brief (`docs/agent-v3/lock-brief.md`) built with agent tools only:
//! `apply_commands`, `animate_preset` and `build_interaction`. It is the quality target the AI
//! Agent is measured against. Run with `VBIE_UPDATE_GOLDEN=1` to (re)write
//! `fixtures/lock-toggle.vbie.json`.

#![allow(clippy::unwrap_used)]

use serde_json::{Value, json};
use std::path::PathBuf;
use vbie_editor_core::Editor;
use vbie_editor_core::tools::{ToolResult, call_tool};

const ORANGE: &str = "#FFFF7A33";
const ORANGE_EDGE: &str = "#FFFF5A14";
const CREAM: &str = "#FFFFF0C2";
const NAVY: &str = "#FF5E5A82";
const LAVENDER: &str = "#FF7873A8";
const LAVENDER_LIGHT: &str = "#FFC9C5EC";
const GOLD: &str = "#FFFFD000";
const AMBER: &str = "#FFFFB21A";
const K: f32 = 18.78; // 0.5523 x 34: a quarter circle of radius 34 as a cubic

fn call(editor: &mut Editor, name: &str, args: Value) -> Value {
    match call_tool(editor, name, &args, &[]) {
        Ok(ToolResult::Json(value)) => value,
        Ok(ToolResult::Png(_)) => panic!("{name} returned an image"),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn fill(color: &str) -> Value {
    json!({"type": "Fill", "children": [{"type": "SolidColor", "props": {"color": color}}]})
}

fn stroke(color: &str, thickness: f32, extra: Vec<Value>) -> Value {
    let mut children = vec![json!({"type": "SolidColor", "props": {"color": color}})];
    children.extend(extra);
    json!({"type": "Stroke", "props": {"thickness": thickness, "cap": "round"}, "children": children})
}

fn vertex(x: f32, y: f32, handles: Option<[f32; 4]>) -> Value {
    match handles {
        None => json!({"type": "Vertex", "props": {"x": x, "y": y}}),
        Some([ix, iy, ox, oy]) => {
            json!({"type": "Vertex", "props": {"x": x, "y": y, "vertexKind": "cubic",
            "inX": ix, "inY": iy, "outX": ox, "outY": oy}})
        }
    }
}

/// An arch from (0, 8) up to (0, -40), over the top (34, -74 - r) and down to (68, 8), widened by `r`.
fn arch(r: f32) -> Value {
    let k = K + r * 0.5523;
    json!({"type": "PointsPath", "children": [
        vertex(-r, 8.0, None),
        vertex(-r, -40.0, Some([0.0, 0.0, 0.0, -k])),
        vertex(34.0, -74.0 - r, Some([-k, 0.0, k, 0.0])),
        vertex(68.0 + r, -40.0, Some([0.0, -k, 0.0, 0.0])),
        vertex(68.0 + r, 8.0, None),
    ]})
}

fn shape(name: &str, x: f32, y: f32, children: Vec<Value>) -> Value {
    json!({"type": "Shape", "props": {"name": name, "x": x, "y": y}, "children": children})
}

fn build() -> Editor {
    let mut editor = Editor::new();
    let board = editor.active_artboard().unwrap();
    let rect = |w: f32, h: f32, r: f32| json!({"type": "Rect", "props": {"width": w, "height": h, "cornerRadius": r}});
    let star = |i: usize, x: f32, y: f32, size: f32| {
        json!({"type": "Group", "props": {"name": format!("star-{i}"), "x": x, "y": y},
        "children": [shape(&format!("star-{i}-glint"), 0.0, 0.0, vec![
            json!({"type": "Star", "props": {"width": size, "height": size, "points": 4, "innerRadius": 0.35}}), fill(GOLD)])]})
    };
    let pop_line = |i: usize, angle: f32| {
        let (dx, dy) = (angle.cos(), angle.sin());
        shape(
            &format!("pop-line-{i}"),
            0.0,
            0.0,
            vec![
                json!({"type": "PointsPath", "children": [vertex(dx * 10.0, dy * 10.0, None), vertex(dx * 26.0, dy * 26.0, None)]}),
                stroke(
                    AMBER,
                    4.0,
                    vec![json!({"type": "TrimPath", "props": {"end": 0}})],
                ),
            ],
        )
    };
    let mut layers = vec![
        json!({"op": "set", "id": board, "key": "name", "value": "Lock"}),
        json!({"op": "set", "id": board, "key": "width", "value": 320}),
        json!({"op": "set", "id": board, "key": "height", "value": 320}),
        json!({"op": "create", "ref": "$lock", "object": {"type": "Group", "parentId": board, "props": {"name": "lock", "x": 160, "y": 150}}}),
        json!({"op": "create", "ref": "$shadow", "object": {"type": "Shape", "parentId": "$lock",
            "props": {"name": "shadow", "x": 0, "y": 112, "opacity": 0.7},
            "children": [{"type": "Ellipse", "props": {"width": 130, "height": 14}}, fill("#40000000")]}}),
        // The shackle hinges on its left leg: the group's position is that leg's base.
        json!({"op": "create", "ref": "$shackle", "object": {"type": "Group", "parentId": "$lock", "props": {"name": "shackle", "x": -34, "y": 0},
        "children": [
            shape("shackle-band", 0.0, 0.0, vec![arch(0.0), stroke(LAVENDER, 16.0, vec![])]),
            shape("shackle-shine", 0.0, 0.0, vec![arch(5.0), stroke(LAVENDER_LIGHT, 3.0, vec![])]),
        ]}}),
        // The body squashes from its bottom center: local (0, 48) sits at the lock's (0, 96).
        json!({"op": "create", "ref": "$body", "object": {"type": "Group", "parentId": "$lock", "props": {"name": "body", "x": 0, "y": 96, "originY": 48},
        "children": [
            shape("body-edge", 4.0, 4.0, vec![rect(120.0, 96.0, 16.0), fill(ORANGE_EDGE)]),
            shape("body-face", 0.0, 0.0, vec![rect(120.0, 96.0, 16.0), fill(ORANGE)]),
            {"type": "Shape", "props": {"name": "highlight", "x": -42, "y": -32, "rotation": -0.35}, "children": [rect(16.0, 11.0, 4.0), fill(CREAM)]},
            {"type": "Group", "props": {"name": "keyhole", "x": 0, "y": -8}, "children": [
                shape("keyhole-round", 0.0, 0.0, vec![json!({"type": "Ellipse", "props": {"width": 22, "height": 22}}), fill(NAVY)]),
                shape("keyhole-stem", 0.0, 0.0, vec![json!({"type": "PointsPath", "props": {"closed": true}, "children": [
                    vertex(-6.0, 4.0, None), vertex(6.0, 4.0, None), vertex(8.0, 26.0, None), vertex(-8.0, 26.0, None)]}), fill(NAVY)]),
            ]},
        ]}}),
        json!({"op": "create", "ref": "$shock", "object": {"type": "Shape", "parentId": "$lock", "props": {"name": "shockwave", "x": 0, "y": 48},
            "children": [{"type": "Ellipse", "props": {"width": 90, "height": 90}}, stroke(AMBER, 5.0, vec![])]}}),
        json!({"op": "create", "ref": "$pops", "object": {"type": "Group", "parentId": "$lock", "props": {"name": "pop-lines", "x": 48, "y": -66},
            "children": [pop_line(1, -2.2), pop_line(2, -1.45), pop_line(3, -0.7)]}}),
        json!({"op": "create", "ref": "$sparkles", "object": {"type": "Group", "parentId": "$lock", "props": {"name": "sparkles"},
            "children": [star(1, -104.0, -58.0, 26.0), star(2, -70.0, -116.0, 18.0), star(3, 98.0, -92.0, 22.0),
                star(4, 114.0, 12.0, 16.0), star(5, -112.0, 42.0, 20.0)]}}),
        json!({"op": "addAnimation", "ref": "$rest", "name": "rest", "duration": 0.1}),
        json!({"op": "addAnimation", "ref": "$unlock", "name": "unlock", "duration": 0.7}),
        json!({"op": "addAnimation", "ref": "$lockAnim", "name": "lock", "duration": 0.55}),
        json!({"op": "addAnimation", "ref": "$twinkle", "name": "twinkle", "duration": 1.2, "loop": "loop"}),
    ];
    layers.shrink_to_fit();
    let made = call(&mut editor, "apply_commands", json!({"commands": layers}));
    let refs = made["refs"].clone();
    let id = |name: &str| refs[name].clone();
    let node = |editor: &mut Editor, name: &str| -> Value {
        let found = call(editor, "query_nodes", json!({"nameContains": name}));
        found
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == name)
            .unwrap()["id"]
            .clone()
    };
    let stars: Vec<Value> = (1..=5)
        .map(|i| node(&mut editor, &format!("star-{i}")))
        .collect();
    let glints: Vec<Value> = (1..=5)
        .map(|i| node(&mut editor, &format!("star-{i}-glint")))
        .collect();
    let pops: Vec<Value> = (1..=3)
        .map(|i| node(&mut editor, &format!("pop-line-{i}")))
        .collect();
    let document: Value = serde_json::from_str(&editor.save_json()).unwrap();
    let trims: Vec<Value> = document["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["type"] == "TrimPath")
        .map(|o| o["id"].clone())
        .collect();
    assert_eq!(trims.len(), 3);
    let [keyhole, highlight] = ["keyhole", "highlight"].map(|n| node(&mut editor, n));
    let (rest, unlock, lock, twinkle) =
        (id("$rest"), id("$unlock"), id("$lockAnim"), id("$twinkle"));

    let key = |anim: &Value, target: &Value, prop: &str, time: f32, value: f32, ease: Value| json!({"op": "setKeyframe", "animationId": anim, "id": target, "key": prop, "time": time, "value": value, "interpolation": ease});
    let hold = json!({"type": "hold"});
    let linear = json!({"type": "linear"});
    let out_back = json!({"type": "cubic", "x1": 0.34, "y1": 1.56, "x2": 0.64, "y2": 1});
    let in_back = json!({"type": "cubic", "x1": 0.36, "y1": 0, "x2": 0.66, "y2": -0.56});
    let ease_out = json!({"type": "cubic", "x1": 0.22, "y1": 1, "x2": 0.36, "y2": 1});
    let spring = json!({"type": "spring", "mass": 1, "stiffness": 260, "damping": 18});
    let mut keys = Vec::new();

    // Rest (locked at load): no sparkles, ring or pop lines; a darker, narrower shadow.
    for star in &stars {
        keys.push(key(&rest, star, "opacity", 0.0, 0.0, hold.clone()));
    }
    keys.push(key(&rest, &id("$shock"), "opacity", 0.0, 0.0, hold.clone()));
    keys.push(key(
        &rest,
        &id("$shadow"),
        "opacity",
        0.0,
        1.0,
        hold.clone(),
    ));
    keys.push(key(&rest, &id("$shadow"), "scaleX", 0.0, 0.9, hold.clone()));

    // Unlock: anticipation, pop, wow.
    for (t, v) in [(0.0, 0.0), (0.06, 0.26), (0.12, 0.0)] {
        keys.push(key(&unlock, &keyhole, "rotation", t, v, ease_out.clone()));
    }
    keys.push(key(&unlock, &id("$shackle"), "y", 0.0, 0.0, linear.clone()));
    keys.push(key(
        &unlock,
        &id("$shackle"),
        "y",
        0.12,
        0.0,
        out_back.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shackle"),
        "y",
        0.35,
        -24.0,
        linear.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shackle"),
        "rotation",
        0.0,
        0.0,
        linear.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shackle"),
        "rotation",
        0.12,
        0.0,
        out_back.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shackle"),
        "rotation",
        0.35,
        -0.384,
        linear.clone(),
    ));
    for (t, v) in [(0.12, 1.0), (0.2, 1.7), (0.32, 1.0)] {
        keys.push(key(&unlock, &highlight, "scaleX", t, v, ease_out.clone()));
        keys.push(key(&unlock, &highlight, "scaleY", t, v, ease_out.clone()));
    }
    for star in &stars {
        keys.push(key(&unlock, star, "opacity", 0.0, 0.0, hold.clone()));
        keys.push(key(&unlock, star, "opacity", 0.15, 1.0, linear.clone()));
    }
    keys.push(key(
        &unlock,
        &id("$shock"),
        "opacity",
        0.0,
        0.0,
        hold.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shadow"),
        "opacity",
        0.0,
        1.0,
        ease_out.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shadow"),
        "opacity",
        0.35,
        0.7,
        linear.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shadow"),
        "scaleX",
        0.0,
        0.9,
        ease_out.clone(),
    ));
    keys.push(key(
        &unlock,
        &id("$shadow"),
        "scaleX",
        0.35,
        1.0,
        linear.clone(),
    ));

    // Interrupted mid-way, a state keeps whatever the other animation last set on properties it does not key
    // itself: each direction keys everything the other one moves.
    for trim in &trims {
        keys.push(key(&lock, trim, "start", 0.0, 0.0, hold.clone()));
        keys.push(key(&lock, trim, "end", 0.0, 0.0, hold.clone()));
    }
    keys.push(key(&lock, &id("$shock"), "opacity", 0.0, 0.0, hold.clone()));
    for prop in ["scaleX", "scaleY"] {
        keys.push(key(&lock, &highlight, prop, 0.0, 1.0, hold.clone()));
    }
    for star in &stars {
        keys.push(key(&lock, star, "rotation", 0.0, 0.0, hold.clone()));
    }
    keys.push(key(&unlock, &id("$body"), "x", 0.0, 0.0, hold.clone()));

    // Lock: gather, magnetic snap, lock-in.
    for star in &stars {
        keys.push(key(&lock, star, "opacity", 0.0, 1.0, linear.clone()));
        keys.push(key(&lock, star, "opacity", 0.15, 0.0, linear.clone()));
    }
    keys.push(key(
        &lock,
        &id("$shackle"),
        "rotation",
        0.0,
        -0.384,
        linear.clone(),
    ));
    keys.push(key(
        &lock,
        &id("$shackle"),
        "rotation",
        0.15,
        -0.384,
        in_back.clone(),
    ));
    keys.push(key(
        &lock,
        &id("$shackle"),
        "rotation",
        0.22,
        0.0,
        linear.clone(),
    ));
    keys.push(key(&lock, &id("$shackle"), "y", 0.0, -24.0, linear.clone()));
    keys.push(key(
        &lock,
        &id("$shackle"),
        "y",
        0.22,
        -24.0,
        in_back.clone(),
    ));
    keys.push(key(&lock, &id("$shackle"), "y", 0.32, 0.0, linear.clone()));
    for (prop, squash) in [("scaleY", 0.88), ("scaleX", 1.1)] {
        keys.push(key(&lock, &id("$body"), prop, 0.32, 1.0, linear.clone()));
        keys.push(key(&lock, &id("$body"), prop, 0.36, squash, spring.clone()));
        keys.push(key(&lock, &id("$body"), prop, 0.5, 1.0, linear.clone()));
    }
    keys.push(key(&lock, &keyhole, "rotation", 0.0, 0.0, linear.clone()));
    keys.push(key(&lock, &keyhole, "rotation", 0.3, 0.0, ease_out.clone()));
    keys.push(key(
        &lock,
        &keyhole,
        "rotation",
        0.55,
        std::f32::consts::TAU,
        linear.clone(),
    ));
    keys.push(key(
        &lock,
        &id("$shadow"),
        "opacity",
        0.32,
        0.7,
        ease_out.clone(),
    ));
    keys.push(key(
        &lock,
        &id("$shadow"),
        "opacity",
        0.45,
        1.0,
        linear.clone(),
    ));
    keys.push(key(
        &lock,
        &id("$shadow"),
        "scaleX",
        0.32,
        1.0,
        ease_out.clone(),
    ));
    keys.push(key(
        &lock,
        &id("$shadow"),
        "scaleX",
        0.45,
        0.9,
        linear.clone(),
    ));
    call(&mut editor, "apply_commands", json!({"commands": keys}));

    let preset = |editor: &mut Editor,
                  anim: &Value,
                  targets: &[Value],
                  preset: &str,
                  start: f32,
                  duration: f32,
                  extra: Value| {
        let mut args = json!({"animationId": anim, "targets": targets, "preset": preset, "startTime": start, "duration": duration});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        call(editor, "animate_preset", args);
    };
    let center = json!({"center": [0, 40]});
    preset(
        &mut editor,
        &unlock,
        &[id("$body")],
        "squashStretch",
        0.0,
        0.6,
        json!({}),
    );
    preset(
        &mut editor,
        &unlock,
        &pops,
        "drawOn",
        0.18,
        0.4,
        json!({"stagger": 0.04}),
    );
    preset(
        &mut editor,
        &unlock,
        &stars,
        "radialBurst",
        0.15,
        0.4,
        json!({"stagger": 0.035, "center": [0, 40]}),
    );
    preset(
        &mut editor,
        &unlock,
        &[id("$shock")],
        "shockwave",
        0.12,
        0.45,
        json!({}),
    );
    preset(&mut editor, &lock, &stars, "suckIn", 0.0, 0.15, center);
    preset(
        &mut editor,
        &lock,
        &[id("$body")],
        "shake",
        0.32,
        0.08,
        json!({}),
    );
    preset(
        &mut editor,
        &twinkle,
        &glints,
        "twinkle",
        0.0,
        0.6,
        json!({"stagger": 0.12}),
    );

    call(
        &mut editor,
        "build_interaction",
        json!({"kind": "toggle", "targetId": id("$lock"), "name": "Lock", "inputName": "open",
        "restAnimationId": rest, "onAnimationId": unlock, "offAnimationId": lock, "loopAnimationId": twinkle}),
    );
    editor
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/lock-toggle.vbie.json")
}

#[test]
fn padlock_brief_builds_from_agent_tools_and_matches_the_fixture() {
    let mut editor = build();
    let report = call(&mut editor, "validate", json!({}));
    assert_eq!(report["valid"], true, "{report}");
    let json = editor.save_json();
    if std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::write(fixture(), &json).unwrap();
    }
    assert_eq!(json, std::fs::read_to_string(fixture()).unwrap());
}

#[test]
fn padlock_motion_has_no_frame_jumps_through_a_toggle_reversed_mid_way() {
    let mut editor = build();
    let mut steps = vec![
        json!({"kind": "advance", "dt": 0.1}),
        json!({"kind": "pointer", "event": "down", "x": 120, "y": 150}),
    ];
    steps.extend((0..6).map(|_| json!({"kind": "advance", "dt": 0.05})));
    steps.push(json!({"kind": "pointer", "event": "down", "x": 120, "y": 150}));
    steps.extend((0..3).map(|_| json!({"kind": "advance", "dt": 0.05})));
    steps.push(json!({"kind": "pointer", "event": "down", "x": 120, "y": 150}));
    steps.extend((0..3).map(|_| json!({"kind": "advance", "dt": 0.05})));
    let report = call(
        &mut editor,
        "verify_motion",
        json!({"machine": "Lock", "steps": steps, "width": 240, "height": 240}),
    );
    eprintln!("{report}");
    assert_eq!(report["jumps"], json!([]), "{report}");
}
