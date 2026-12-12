//! Animate-mode routing: the `keyed` command (P2c Call 7).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};
use vbie_schema::prop_def;

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

/// Applies one command; checks it is one undo step that restores the document exactly.
fn ok(e: &mut Editor, cmd: Value) -> Vec<u32> {
    let before = e.document().clone();
    let created = e.apply(&parse_commands(&json!([cmd]).to_string()).unwrap());
    let created = created.unwrap();
    assert!(e.undo().unwrap());
    assert_eq!(e.document(), &before);
    assert!(e.redo().unwrap());
    created
}

fn err(e: &mut Editor, cmd: Value) -> EditError {
    let before = e.document().clone();
    let r = e.apply(&parse_commands(&json!([cmd]).to_string()).unwrap());
    assert_eq!(e.document(), &before);
    r.unwrap_err()
}

fn q(e: &mut Editor, json: Value) -> Value {
    e.query(&parse_query(&json.to_string()).unwrap()).unwrap()
}

fn keyed(animation: u32, time: f64, commands: Value) -> Value {
    json!({"op": "keyed", "animationId": animation, "time": time, "commands": commands})
}

/// The stored value of `key` on `id`, `None` when unset.
fn stored(e: &Editor, id: u32, key: &str) -> Option<String> {
    let o = e.document().objects.iter().find(|o| o.id() == id).unwrap();
    let p = o.properties.iter();
    let mut p = p.filter(|p| prop_def(p.key).unwrap().name == key);
    p.next().map(|p| format!("{:?}", p.value))
}

/// `(time, value)` of each keyframe of `key` on `object` in `animation`, by time.
fn frames(e: &mut Editor, animation: u32, object: u32, key: &str) -> Vec<(f64, f64)> {
    let all = q(e, json!({"query": "animations"}));
    let a = all
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == animation);
    let props = a.unwrap()["properties"].as_array().unwrap();
    let p = props
        .iter()
        .find(|p| p["objectId"] == object && p["key"] == key);
    let Some(p) = p else { return Vec::new() };
    let ks = p["keyframes"].as_array().unwrap().iter();
    ks.map(|k| (k["time"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
        .collect()
}

fn keyed_properties(e: &mut Editor) -> usize {
    let all = q(e, json!({"query": "animations"}));
    let all = all.as_array().unwrap().iter();
    all.map(|a| a["properties"].as_array().unwrap().len()).sum()
}

#[track_caller]
fn near(got: &Value, want: f64) {
    let v = got.as_f64().unwrap_or(f64::NAN);
    assert!((v - want).abs() < 1e-3, "got {got}, want {want}");
}

#[test]
fn keyed_set_routes_animatable_keys() {
    let mut e = open("bounce");
    let sets = json!([
        {"op": "set", "id": 2, "key": "x", "value": 150},
        {"op": "set", "id": 2, "key": "name", "value": "Moved"},
        {"op": "set", "id": 3, "key": "width", "value": 80}]);
    assert!(ok(&mut e, keyed(6, 0.5, sets)).is_empty());
    assert_eq!(frames(&mut e, 6, 2, "x"), [(0.5, 150.0)]);
    assert_eq!(frames(&mut e, 6, 3, "width"), [(0.5, 80.0)]);
    assert_eq!(stored(&e, 2, "name").unwrap(), r#"String("Moved")"#);
    assert_eq!(stored(&e, 2, "x").unwrap(), "Float(100.0)");
    assert_eq!(stored(&e, 3, "width").unwrap(), "Float(100.0)");
}

#[test]
fn keyed_transform_updates_the_key_at_the_playhead() {
    let mut e = open("bounce");
    let count = e.document().objects.len();
    let t = json!([{"op": "transform", "ids": [2], "matrix": [1, 0, 0, 1, 0, 20]}]);
    ok(&mut e, keyed(6, 1.0, t));
    assert_eq!(frames(&mut e, 6, 2, "y"), [(0.0, 40.0), (1.0, 180.0)]);
    assert_eq!(stored(&e, 2, "y").unwrap(), "Float(40.0)");
    assert_eq!(e.document().objects.len(), count);
}

#[test]
fn keyed_transform_moves_what_the_designer_sees() {
    let mut e = open("groups");
    assert_eq!(
        ok(&mut e, json!({"op": "addAnimation", "duration": 1})),
        [41]
    );
    for (time, value) in [(0.0, 0.0), (1.0, 1.5707964)] {
        let k = json!({"op": "setKeyframe", "animationId": 41, "id": 8, "key": "rotation",
            "time": time, "value": value});
        ok(&mut e, k);
    }
    let bounds = json!({"query": "bounds", "ids": [9], "animation": 41, "time": 0.5});
    let b0 = q(&mut e, bounds.clone());
    let t = json!([{"op": "transform", "ids": [9], "matrix": [1, 0, 0, 1, 10, 0]}]);
    ok(&mut e, keyed(41, 0.5, t));
    let b1 = q(&mut e, bounds);
    for (i, d) in [10.0, 0.0, 0.0, 0.0].into_iter().enumerate() {
        near(&b1["aabb"][i], b0["aabb"][i].as_f64().unwrap() + d);
    }
    assert_eq!(stored(&e, 9, "x"), None);
    assert_eq!(stored(&e, 9, "y"), None);
}

#[test]
fn keyed_rotation_set_keys_a_half_and_a_full_turn() {
    use std::f64::consts::{PI, TAU};
    for turn in [PI, TAU] {
        let mut e = open("bounce");
        let set = json!([{"op": "set", "id": 2, "key": "rotation", "value": turn}]);
        ok(&mut e, keyed(6, 1.0, set));
        let r = frames(&mut e, 6, 2, "rotation"); // bounce keys rotation at 0 and 1
        assert_eq!(r.len(), 2);
        near(&json!(r[1].1), turn);
        assert!(frames(&mut e, 6, 2, "scaleX").is_empty());
        assert!(frames(&mut e, 6, 2, "scaleY").is_empty());
    }
}

#[test]
fn keyed_rotate_past_a_half_turn_keeps_the_scale_signs() {
    let mut e = open("bounce");
    let (s, c) = 190.0_f64.to_radians().sin_cos();
    let t = json!([{"op": "transform", "ids": [2], "matrix": [c, s, -s, c, 0, 0]}]);
    ok(&mut e, keyed(6, 0.5, t));
    let r = frames(&mut e, 6, 2, "rotation");
    let mid = r.iter().find(|(t, _)| *t == 0.5).unwrap().1;
    let posed = std::f64::consts::PI / 2.0; // bounce: rotation 0 → π linear
    near(&json!(mid), posed - (170.0_f64).to_radians());
    for key in ["scaleX", "scaleY"] {
        for (_, v) in frames(&mut e, 6, 2, key) {
            near(&json!(v), 1.0);
        }
    }
}

#[test]
fn keyed_set_size_scales_the_posed_box() {
    let mut e = open("bounce");
    let size = json!([{"op": "setSize", "ids": [2], "width": 120}]);
    ok(&mut e, keyed(6, 0.5, size));
    assert_eq!(frames(&mut e, 6, 3, "width"), [(0.5, 120.0)]);
    let y = frames(&mut e, 6, 2, "y");
    assert_eq!(y.len(), 3);
    assert_eq!(y[1].0, 0.5);
    near(&json!(y[1].1), 110.0);
    assert_eq!(stored(&e, 3, "width").unwrap(), "Float(100.0)");
    assert_eq!(stored(&e, 2, "y").unwrap(), "Float(40.0)");
    let b = q(
        &mut e,
        json!({"query": "bounds", "ids": [2], "animation": 6, "time": 0.5}),
    );
    near(&b["obb"]["width"], 120.0);
}

#[test]
fn keyed_passes_structure_through_and_validates() {
    let mut e = open("bounce");
    let before = keyed_properties(&mut e);
    let add = json!([{"op": "addShape", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10]}]);
    assert_eq!(ok(&mut e, keyed(6, 0.5, add)), [14]);
    assert_eq!(keyed_properties(&mut e), before);

    let x = json!([{"op": "set", "id": 2, "key": "x", "value": 1}]);
    let nested = err(&mut e, keyed(6, 0.5, json!([keyed(6, 0.5, x.clone())])));
    assert_eq!(nested.code(), "badCommand");
    assert_eq!(
        nested.to_string(),
        "bad command: keyed commands cannot nest"
    );
    assert_eq!(err(&mut e, keyed(99, 0.5, x.clone())).code(), "unknownId");
    let late = err(&mut e, keyed(6, 2.0, x));
    assert_eq!(late.code(), "badCommand");
    assert_eq!(
        late.to_string(),
        "bad command: keyframe time is outside the animation"
    );
}

#[test]
fn keyed_resolves_its_animation_at_each_use() {
    let mut e = open("bounce");
    assert_eq!(
        ok(&mut e, json!({"op": "addAnimation", "duration": 1})),
        [14]
    );
    let cmds = json!([{"op": "deleteAnimation", "id": 6},
        {"op": "transform", "ids": [2], "matrix": [1, 0, 0, 1, 0, 20]}]);
    ok(&mut e, keyed(14, 0.5, cmds));
    assert_eq!(frames(&mut e, 14, 2, "y"), [(0.5, 60.0)]);
    let all = q(&mut e, json!({"query": "animations"}));
    assert_eq!(all.as_array().unwrap().len(), 1);
    assert_eq!(stored(&e, 2, "y").unwrap(), "Float(40.0)");
}

#[test]
fn keyed_checks_before_it_applies() {
    let mut e = open("bounce");
    let x = json!([{"op": "set", "id": 2, "key": "x", "value": 1}]);
    assert_eq!(err(&mut e, keyed(2, 0.5, x)).code(), "notAnimation");

    let rev = e.revision();
    assert!(
        e.apply(&parse_commands(&json!([keyed(6, 0.5, json!([]))]).to_string()).unwrap())
            .unwrap()
            .is_empty()
    );
    assert!(!e.can_undo());
    assert_eq!(e.revision(), rev);

    let shrink = json!([{"op": "set", "id": 6, "key": "duration", "value": 0.5},
        {"op": "set", "id": 2, "key": "x", "value": 150}]);
    let late = err(&mut e, keyed(6, 0.8, shrink));
    assert_eq!(late.code(), "badCommand");
    assert!(!e.can_undo());
}

#[test]
fn keyed_rejects_an_animation_of_another_artboard() {
    let mut e = Editor::new();
    let objects = json!([
        {"op": "create", "object": {"type": "Artboard", "id": 2, "props": {"width": 10, "height": 10}}},
        {"op": "addShape", "parentId": 2, "kind": "rect", "rect": [0, 0, 5, 5]},
        {"op": "addAnimation", "duration": 1},
        {"op": "create", "object": {"type": "KeyedProperty", "id": 20, "parentId": 7,
            "props": {"objectId": 3, "property": "x"}}},
        {"op": "create", "object": {"type": "Keyframe", "parentId": 20, "props": {"time": 0, "value": 1}}}]);
    let created = e.apply(&parse_commands(&objects.to_string()).unwrap());
    assert_eq!(created.unwrap()[2], 7);
    let x = json!([{"op": "set", "id": 1, "key": "name", "value": "A"}]);
    assert_eq!(err(&mut e, keyed(7, 0.5, x)).code(), "notAnimation");
}
