//! Animation commands and the `animations` query (Calls 5, 6).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};
use vbie_schema::{prop_def, type_def};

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

fn animations(e: &mut Editor) -> Value {
    e.query(&parse_query(r#"{"query":"animations"}"#).unwrap())
        .unwrap()
}

fn ids(e: &Editor) -> Vec<u32> {
    e.document().objects.iter().map(|o| o.id()).collect()
}

/// Type name and stored `name: value` pairs of `id`, sorted.
fn stored(e: &Editor, id: u32) -> (&'static str, Vec<String>) {
    let o = e.document().objects.iter().find(|o| o.id() == id).unwrap();
    let mut props: Vec<String> = o
        .properties
        .iter()
        .map(|p| format!("{}: {:?}", prop_def(p.key).unwrap().name, p.value))
        .collect();
    props.sort();
    (type_def(o.type_key).unwrap().name, props)
}

/// `a == b`, numbers within 1e-3.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-3
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// The `animations` entry of `animation` keying `key` of `object`.
fn keyed(all: &Value, animation: u32, object: u32, key: &str) -> Value {
    let a = all
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == animation);
    let props = a.unwrap()["properties"].as_array().unwrap();
    let p = props
        .iter()
        .find(|p| p["objectId"] == object && p["key"] == key);
    p.unwrap().clone()
}

/// `(id, time)` of each keyframe, in query order.
fn frames(p: &Value) -> Vec<(u64, f64)> {
    let ks = p["keyframes"].as_array().unwrap().iter();
    ks.map(|k| (k["id"].as_u64().unwrap(), k["time"].as_f64().unwrap()))
        .collect()
}

#[track_caller]
fn assert_same(got: &Value, want: &Value) {
    assert!(same(got, want), "got {got}\nwant {want}");
}

#[test]
fn animations_query_lists_properties_and_keys() {
    let cubic = json!({"type": "cubic", "x1": 0.42, "y1": 0, "x2": 0.58, "y2": 1});
    let linear = json!({"type": "linear"});
    let want = json!([{
        "id": 6, "name": "Bounce", "duration": 1, "loop": "pingPong", "speed": 1,
        "properties": [
            {"id": 8, "objectId": 2, "nodeId": 2, "objectType": "Shape", "key": "y", "keyframes": [
                {"id": 9, "time": 0, "value": 40, "interpolation": cubic},
                {"id": 10, "time": 1, "value": 160, "interpolation": linear}]},
            {"id": 11, "objectId": 2, "nodeId": 2, "objectType": "Shape", "key": "rotation", "keyframes": [
                {"id": 12, "time": 0, "value": 0, "interpolation": linear},
                {"id": 13, "time": 1, "value": std::f64::consts::PI, "interpolation": linear}]}],
        "events": []
    }]);
    let got = animations(&mut open("bounce"));
    assert_same(&got, &want);
    // Interpolator floats read as written, not widened from f32.
    let exact = json!({"type": "cubic", "x1": 0.42, "y1": 0.0, "x2": 0.58, "y2": 1.0});
    assert_eq!(
        got[0]["properties"][0]["keyframes"][0]["interpolation"],
        exact
    );
    assert_eq!(animations(&mut Editor::new()), json!([]));

    let all = animations(&mut open("animation"));
    let interps: Vec<&Value> = all[0]["properties"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["keyframes"].as_array().unwrap())
        .map(|k| &k["interpolation"])
        .collect();
    for want in [
        json!({"type": "hold"}),
        json!({"type": "elastic", "amplitude": 1.2, "period": 0.4, "easing": "easeIn"}),
        json!({"type": "elastic", "amplitude": 1, "period": 0.3, "easing": "easeOut"}),
        json!({"type": "spring", "mass": 1, "stiffness": 120, "damping": 8}),
    ] {
        assert!(interps.iter().any(|i| same(i, &want)), "missing {want}");
    }
    // nodeId is the nearest node at or above objectId (Vertex 21 → Shape 18).
    let vertex = &keyed(&all, 35, 21, "y");
    assert_eq!(vertex["objectId"], 21);
    assert_eq!(vertex["nodeId"], 18);
    assert_eq!(vertex["objectType"], "Vertex");
    let color = &keyed(&all, 35, 28, "color");
    assert_eq!(color["keyframes"][1]["value"], "#FF12B886");
}

#[test]
fn animations_query_sorts_keys_by_time_ties_in_file_order() {
    let mut e = open("bounce");
    let y = json!({"op": "setKeyframe", "animationId": 6, "id": 2, "key": "y", "time": 0.5, "value": 1});
    assert_eq!(ok(&mut e, y), [14]);
    let p = keyed(&animations(&mut e), 6, 2, "y");
    assert_eq!(frames(&p), [(9, 0.0), (14, 0.5), (10, 1.0)]);
    // A raw key at time 1, first in file order under KeyedProperty 8.
    let tie = json!({"op": "create", "index": 0, "object": {"type": "Keyframe", "parentId": 8,
        "props": {"time": 1, "value": 2}}});
    assert_eq!(ok(&mut e, tie), [15]);
    let p = keyed(&animations(&mut e), 6, 2, "y");
    assert_eq!(frames(&p), [(9, 0.0), (14, 0.5), (15, 1.0), (10, 1.0)]);
}

#[test]
fn set_keyframe_stays_in_the_active_artboard() {
    let mut e = open("bounce");
    let board = json!({"op": "create", "object": {"type": "Artboard", "props": {"width": 10, "height": 10},
        "children": [{"type": "Shape"}]}});
    assert_eq!(ok(&mut e, board), [14]);
    let x = |a: u32, id: u32| json!({"op": "setKeyframe", "animationId": a, "id": id, "key": "x", "time": 0, "value": 1});
    let out = err(&mut e, x(6, 15));
    assert_eq!(out.code(), "badCommand");
    assert_eq!(
        out.to_string(),
        "bad command: object 15 is not in the active artboard"
    );
    // An animation that keys the second artboard belongs to it.
    assert_eq!(
        ok(&mut e, json!({"op": "addAnimation", "duration": 1})),
        [16]
    );
    let kp = json!({"op": "create", "object": {"type": "KeyedProperty", "parentId": 16,
        "props": {"objectId": 15, "property": "x"}}});
    ok(&mut e, kp);
    let out = err(&mut e, x(16, 2));
    assert_eq!(
        out.to_string(),
        "bad command: object 16 is not in the active artboard"
    );
}

#[test]
fn add_and_delete_animation() {
    let mut e = Editor::new();
    let add = json!({"op": "addAnimation", "duration": 2, "loop": "loop"});
    assert_eq!(ok(&mut e, add), [2]);
    let (type_name, props) = stored(&e, 2);
    assert_eq!(type_name, "Animation");
    let want = [r#"duration: Float(2.0)"#, "id: Id(2)", "loop: Enum(1)"];
    assert_eq!(props[..3], want);
    assert_eq!(props[3], r#"name: String("Animation 1")"#);
    assert_eq!(props.len(), 4);
    assert_eq!(
        ok(&mut e, json!({"op": "addAnimation", "duration": 1})),
        [3]
    );
    assert_eq!(stored(&e, 3).1[2], r#"name: String("Animation 2")"#);

    let zero = err(&mut e, json!({"op": "addAnimation", "duration": 0}));
    assert_eq!(zero.code(), "badCommand");
    assert_eq!(zero.to_string(), "bad command: duration must be positive");
    let spin = err(
        &mut e,
        json!({"op": "addAnimation", "duration": 1, "loop": "spin"}),
    );
    assert_eq!(spin.code(), "wrongKind");
    let big = err(&mut e, json!({"op": "addAnimation", "duration": 1e39}));
    assert_eq!(big.code(), "nonFinite");
    let spin = json!({"op": "addAnimation", "name": "Spin", "duration": 1, "speed": 2});
    let [id] = ok(&mut e, spin)[..] else { panic!() };
    let props = stored(&e, id).1;
    assert!(props.contains(&r#"name: String("Spin")"#.to_owned()));
    assert!(props.contains(&"speed: Float(2.0)".to_owned()));

    let mut e = open("bounce");
    assert!(ok(&mut e, json!({"op": "deleteAnimation", "id": 6})).is_empty());
    assert_eq!(ids(&e), [1, 2, 3, 4, 5]);
    let mut e = open("bounce");
    let not = err(&mut e, json!({"op": "deleteAnimation", "id": 2}));
    assert_eq!(not.code(), "notAnimation");
    // An interpolator another animation still uses stays.
    let add = json!({"op": "addAnimation", "duration": 1});
    assert_eq!(ok(&mut e, add), [14]);
    let key =
        json!({"op": "setKeyframe", "animationId": 14, "id": 2, "key": "x", "time": 0, "value": 1});
    assert_eq!(ok(&mut e, key), [16]);
    ok(
        &mut e,
        json!({"op": "set", "id": 16, "key": "interp", "value": 7}),
    );
    ok(&mut e, json!({"op": "deleteAnimation", "id": 6}));
    assert_eq!(ids(&e), [1, 2, 3, 4, 5, 7, 14, 15, 16]);
}

#[test]
fn set_keyframe_creates_and_updates() {
    let mut e = open("bounce");
    let x = json!({"op": "setKeyframe", "animationId": 6, "id": 2, "key": "x", "time": 0.5, "value": 150});
    assert_eq!(ok(&mut e, x), [15]);
    let kp = stored(&e, 14);
    assert_eq!(kp.0, "KeyedProperty");
    let want = [
        "id: Id(14)",
        "objectId: Id(2)",
        "parentId: Id(6)",
        "property: Uint(4)",
    ];
    assert_eq!(kp.1, want);
    let kf = stored(&e, 15);
    assert_eq!(kf.0, "Keyframe");
    let want = [
        "id: Id(15)",
        "parentId: Id(14)",
        "time: Float(0.5)",
        "value: Float(150.0)",
    ];
    assert_eq!(kf.1, want);
    assert!(stored(&e, 2).1.contains(&"x: Float(100.0)".to_owned()));

    let y = json!({"op": "setKeyframe", "animationId": 6, "id": 2, "key": "y", "time": 1.00005, "value": 180});
    let count = ids(&e).len();
    assert_eq!(ok(&mut e, y), [10]);
    assert!(stored(&e, 10).1.contains(&"value: Float(180.0)".to_owned()));
    assert!(stored(&e, 10).1.contains(&"time: Float(1.0)".to_owned()));
    assert_eq!(ids(&e).len(), count);

    let c = json!({"op": "setKeyframe", "animationId": 6, "id": 5, "key": "color", "time": 0, "value": "#FFFF0000"});
    let [id] = ok(&mut e, c)[..] else { panic!() };
    let kf = stored(&e, id);
    assert_eq!(kf.0, "KeyframeColor");
    assert!(kf.1.contains(&"colorValue: Color(4294901760)".to_owned()));
}

#[test]
fn set_keyframe_errors() {
    let mut e = open("bounce");
    let mut key = |patch: Value| {
        let mut c = json!({"op": "setKeyframe", "animationId": 6, "id": 2, "key": "x", "time": 0.5, "value": 1});
        for (k, v) in patch.as_object().unwrap() {
            c[k] = v.clone();
        }
        err(&mut e, c)
    };
    let name = key(json!({"key": "name", "value": "N"}));
    assert_eq!(name.code(), "notAnimatable");
    assert_eq!(
        name.to_string(),
        r#"Shape property "name" cannot be animated"#
    );
    assert_eq!(
        key(json!({"id": 6, "key": "duration"})).code(),
        "notAnimatable"
    );
    for t in [1.5, -0.1, 1e39] {
        let out = key(json!({ "time": t }));
        assert_eq!(out.code(), "badCommand");
        assert_eq!(
            out.to_string(),
            "bad command: keyframe time is outside the animation"
        );
    }
    assert_eq!(key(json!({"value": "abc"})).code(), "wrongKind");
    assert_eq!(key(json!({"value": 1e39})).code(), "nonFinite");
    assert_eq!(key(json!({"animationId": 2})).code(), "notAnimation");
    assert_eq!(key(json!({"id": 99})).code(), "unknownId");
}

#[test]
fn delete_keyframe_cleans_up() {
    let mut e = open("bounce");
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [9]}));
    assert_eq!(ids(&e), [1, 2, 3, 4, 5, 6, 8, 10, 11, 12, 13]);
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [12, 13]}));
    assert_eq!(ids(&e), [1, 2, 3, 4, 5, 6, 8, 10]);

    let mut e = open("bounce");
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [9, 9]}));
    assert_eq!(ids(&e), [1, 2, 3, 4, 5, 6, 8, 10, 11, 12, 13]);

    let mut e = open("bounce");
    ok(
        &mut e,
        json!({"op": "set", "id": 12, "key": "interp", "value": 7}),
    );
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [9]}));
    assert!(ids(&e).contains(&7));
    assert!(!ids(&e).contains(&9));

    let not = err(&mut e, json!({"op": "deleteKeyframe", "ids": [2]}));
    assert_eq!(not.code(), "notKeyframe");
    assert_eq!(not.to_string(), "object 2 is not a keyframe");
    assert_eq!(
        err(&mut e, json!({"op": "deleteKeyframe", "ids": [99]})).code(),
        "unknownId"
    );
}

// moveKeyframe and setInterpolation (Call 6).
#[path = "animation/edit.rs"]
mod edit;

#[test]
fn deleting_a_keyed_node_drops_its_interpolators() {
    // Box (2) keys y with the cubic 7: deleting it leaves no interpolator behind.
    let mut e = open("bounce");
    assert!(ok(&mut e, json!({"op": "delete", "id": 2})).is_empty());
    assert_eq!(ids(&e), [1, 6]);
    // An interpolator a surviving keyframe still uses stays.
    let mut e = open("bounce");
    ok(
        &mut e,
        json!({"op": "set", "id": 12, "key": "interp", "value": 7}),
    );
    ok(&mut e, json!({"op": "deleteKeyframe", "ids": [9]}));
    assert!(ids(&e).contains(&7));
}

#[test]
fn motion_path_samples_trajectory_and_keyframes() {
    let mut e = open("bounce");
    let mp = e
        .query(
            &parse_query(r#"{"query":"motionPath","animationId":6,"nodeId":2,"samples":5}"#)
                .unwrap(),
        )
        .unwrap();
    assert_eq!(mp["animationId"], 6);
    assert_eq!(mp["nodeId"], 2);
    assert_eq!(mp["samples"].as_array().unwrap().len(), 5);
    assert!((mp["samples"][0]["y"].as_f64().unwrap() - 40.0).abs() < 1e-3);
    assert!((mp["samples"][4]["y"].as_f64().unwrap() - 160.0).abs() < 1e-3);
    assert_eq!(mp["keyframes"].as_array().unwrap().len(), 2);
}

#[test]
fn ungrouping_a_keyed_group_drops_its_interpolators() {
    let mut e = open("groups");
    assert_eq!(
        ok(&mut e, json!({"op": "addAnimation", "duration": 1})),
        [41]
    );
    for time in [0.0, 1.0] {
        let k = json!({"op": "setKeyframe", "animationId": 41, "id": 8, "key": "x",
            "time": time, "value": 300.0 + time * 50.0});
        ok(&mut e, k);
    }
    let first = keyed(&animations(&mut e), 41, 8, "x")["keyframes"][0]["id"].clone();
    let cubic = json!({"type": "cubic", "x1": 0.42, "y1": 0, "x2": 0.58, "y2": 1});
    let set = json!({"op": "setInterpolation", "ids": [first], "interpolation": cubic});
    ok(&mut e, set);
    let made = *ids(&e).iter().max().unwrap();
    assert_eq!(stored(&e, made).0, "CubicInterpolator");
    ok(&mut e, json!({"op": "ungroup", "ids": [8]}));
    assert!(!ids(&e).contains(&made));
    assert_eq!(animations(&mut e)[1]["properties"], json!([]));
}
