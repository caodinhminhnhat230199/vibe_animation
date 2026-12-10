#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn run(e: &mut Editor, json: &str) -> Result<Vec<u32>, EditError> {
    e.apply(&parse_commands(json).unwrap())
}

fn query(e: &mut Editor, json: &str) -> Result<Value, EditError> {
    e.query(&parse_query(json).unwrap())
}

fn q(e: &mut Editor, json: &str) -> Value {
    query(e, json).unwrap()
}

fn shape(e: &mut Editor, id: u32) -> Value {
    q(e, &format!(r#"{{"query":"shape","id":{id}}}"#))
}

fn aabb(e: &mut Editor, ids: &str) -> Value {
    q(e, &format!(r#"{{"query":"bounds","ids":{ids}}}"#))["aabb"].clone()
}

fn prop(e: &mut Editor, id: u32, key: &str) -> Value {
    q(e, &format!(r#"{{"query":"props","ids":[{id}]}}"#))[key]["value"].clone()
}

/// Structural equality with numbers compared within 1e-3.
fn close(got: &Value, want: &Value) -> bool {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-3
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| close(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| close(v, w)))
        }
        _ => got == want,
    }
}

#[track_caller]
fn assert_close(got: &Value, want: Value) {
    assert!(close(got, &want), "got {got}, want {want}");
}

#[test]
fn shape_query_lists_geometry_paints_and_effects() {
    let mut b = open("bounce");
    assert_close(
        &shape(&mut b, 2),
        json!({"box": [-50, -25, 50, 25], "geometry": [{"id": 3, "type": "Rect"}],
            "fills": [{"id": 4, "fillRule": "nonzero", "index": 1,
                "paint": {"id": 5, "type": "SolidColor", "color": "#FF3B5BDB"}}],
            "strokes": []}),
    );

    let mut p = open("paint");
    assert_close(
        &shape(&mut p, 30)["fills"],
        json!([{"id": 32, "fillRule": "nonzero", "index": 1, "paint": {"id": 33, "type": "RadialGradient",
            "centerX": 0, "centerY": 0, "radius": 35, "stops": [
                {"id": 34, "position": 0, "color": "#FFFFFFFF"},
                {"id": 35, "position": 1, "color": "#FF000000"}]}}]),
    );
    assert_close(
        &shape(&mut p, 36)["strokes"],
        json!([{"id": 38, "index": 1, "thickness": 6, "cap": "butt", "join": "miter", "miterLimit": 4,
            "paint": {"id": 39, "type": "LinearGradient", "startX": -35, "startY": 0,
                "endX": 35, "endY": 0, "stops": [
                    {"id": 40, "position": 0, "color": "#FFF59F00"},
                    {"id": 41, "position": 1, "color": "#FF1C7ED6"}]},
            "trim": null, "dash": null}]),
    );
    assert_close(
        &shape(&mut p, 58)["fills"],
        json!([{"id": 60, "fillRule": "nonzero", "index": 1, "paint": null}]),
    );

    let mut fx = open("effects");
    let s2 = shape(&mut fx, 2);
    assert_close(
        &s2["geometry"],
        json!([{"id": 3, "type": "Rect"}, {"id": 4, "type": "Ellipse"}]),
    );
    assert_close(&s2["strokes"][0]["index"], json!(2)); // counts every child, geometry included
    assert_close(
        &s2["strokes"][0]["trim"],
        json!({"id": 7, "start": 0, "end": 0.6, "offset": 0.5, "mode": "sequential"}),
    );
    let s14 = shape(&mut fx, 14);
    assert_eq!(s14["strokes"][0]["cap"], "round");
    assert_close(
        &s14["strokes"][0]["dash"],
        json!({"id": 18, "offset": 0, "segments": [{"id": 19, "length": 20}, {"id": 20, "length": 10}]}),
    );

    let mut g = open("groups");
    let e = query(&mut g, r#"{"query":"shape","id":8}"#).unwrap_err();
    assert_eq!(
        (e.code(), e.to_string()),
        ("notShape", "object 8 is not a Shape".into())
    );
    let e = query(&mut g, r#"{"query":"shape","id":99}"#).unwrap_err();
    assert_eq!(e.code(), "unknownId");
}

#[test]
fn path_query_reports_world_and_vertices() {
    let mut p = open("paint");
    let v = |id: u32, x: f32, y: f32| json!({"id": id, "x": x, "y": y, "inX": 0, "inY": 0, "outX": 0, "outY": 0, "cubic": false});
    assert_close(
        &q(&mut p, r#"{"query":"path","id":2}"#),
        json!({"world": [1, 0, 0, 1, 40, 40], "paths": [{"id": 3, "closed": false,
            "vertices": [v(4, -30.0, 25.0), v(5, 0.0, -25.0), v(6, 30.0, 25.0)]}]}),
    );
    let mut b = open("bounce");
    assert_eq!(q(&mut b, r#"{"query":"path","id":2}"#)["paths"], json!([]));
    let e = query(&mut b, r#"{"query":"path","id":1}"#).unwrap_err();
    assert_eq!(e.code(), "notShape");
}

#[test]
fn snap_targets_skip_the_selection() {
    let mut g = open("groups");
    let snap = |e: &mut Editor, ex: &str| {
        q(
            e,
            &format!(r#"{{"query":"snapTargets","exclude":{ex},"time":0}}"#),
        )
    };
    let expect = |e: &mut Editor, ids: [u32; 4]| {
        let mut out = vec![json!([0, 0, 400, 400])];
        out.extend(ids.map(|id| aabb(e, &format!("[{id}]"))));
        Value::Array(out)
    };
    let want = expect(&mut g, [2, 17, 22, 26]);
    assert_close(&snap(&mut g, "[8]"), want);
    let want = expect(&mut g, [8, 17, 22, 26]);
    assert_close(&snap(&mut g, "[4]"), want);

    let anim = br#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[
        {"type":"Animation","id":1,"name":"A","duration":1}]}"#;
    let mut e = Editor::open(anim).unwrap();
    assert_eq!(snap(&mut e, "[]"), json!([]));
}

#[test]
fn set_size_scales_parametric_geometry() {
    let mut b = open("bounce");
    run(&mut b, r#"[{"op":"setSize","ids":[2],"width":120}]"#).unwrap();
    assert_close(&prop(&mut b, 3, "width"), json!(120));
    assert_close(&prop(&mut b, 2, "x"), json!(110));
    assert_close(&prop(&mut b, 2, "y"), json!(40));
    assert_close(&aabb(&mut b, "[2]"), json!([50, 15, 120, 50]));

    run(&mut b, r#"[{"op":"setSize","ids":[2],"height":70}]"#).unwrap();
    assert_close(&prop(&mut b, 3, "height"), json!(70));
    assert_close(&prop(&mut b, 2, "y"), json!(50));
    assert_close(&aabb(&mut b, "[2]"), json!([50, 15, 120, 70]));

    assert!(b.undo().unwrap());
    assert_close(&prop(&mut b, 3, "height"), json!(50));
    assert!(b.undo().unwrap());
    assert_close(&prop(&mut b, 3, "width"), json!(100));
    assert_close(&prop(&mut b, 2, "x"), json!(100));
    assert_close(&prop(&mut b, 2, "y"), json!(40));
    assert!(!b.can_undo());
}

#[test]
fn set_size_of_a_singular_shape_scales_its_transform() {
    let mut b = open("bounce");
    run(&mut b, r#"[{"op":"set","id":2,"key":"scaleX","value":0}]"#).unwrap();
    run(&mut b, r#"[{"op":"setSize","ids":[2],"height":100}]"#).unwrap();
    assert_close(&prop(&mut b, 3, "height"), json!(50));
    assert_close(&aabb(&mut b, "[2]"), json!([100, 15, 0, 100]));
}

#[test]
fn set_size_scales_other_selections() {
    let mut g = open("groups");
    run(&mut g, r#"[{"op":"setSize","ids":[8],"width":120}]"#).unwrap();
    assert_close(&aabb(&mut g, "[8]"), json!([280, 80, 120, 40]));

    let mut g = open("groups");
    run(&mut g, r#"[{"op":"setSize","ids":[9, 22],"height":120}]"#).unwrap();
    assert_close(&aabb(&mut g, "[9, 22]"), json!([280, 80, 40, 120]));
}

#[test]
fn set_size_rejects_bad_sizes() {
    let mut b = open("bounce");
    for size in [r#""width":0"#, r#""height":-5"#] {
        let e = run(&mut b, &format!(r#"[{{"op":"setSize","ids":[2],{size}}}]"#)).unwrap_err();
        assert_eq!(
            (e.code(), e.to_string()),
            ("badCommand", "bad command: size must be positive".into())
        );
    }
    let e = run(&mut b, r#"[{"op":"setSize","ids":[2],"width":1e39}]"#).unwrap_err();
    assert_eq!(
        (e.code(), e.to_string()),
        (
            "nonFinite",
            r#"property "width" must be a finite number"#.into()
        )
    );
    assert_eq!(run(&mut b, r#"[{"op":"setSize","ids":[2]}]"#), Ok(vec![]));
    assert!(!b.can_undo());
    let e = run(&mut b, r#"[{"op":"setSize","ids":[99],"width":5}]"#).unwrap_err();
    assert_eq!(e.code(), "unknownId");
    let e = run(&mut b, r#"[{"op":"setSize","ids":[4],"width":5}]"#).unwrap_err();
    assert_eq!(e, EditError::NotTransformable(4));
}

#[test]
fn hit_test_and_in_rect_are_clipped_to_the_artboard() {
    let mut e = Editor::new();
    let add = r#"[{"op":"addShape","parentId":1,"kind":"rect","rect":[-50,-50,40,40]},
        {"op":"addShape","parentId":1,"kind":"rect","rect":[-20,-20,40,40]}]"#;
    assert_eq!(run(&mut e, add), Ok(vec![2, 6]));
    let hit =
        |e: &mut Editor, x: f32, y: f32| q(e, &format!(r#"{{"query":"hitTest","x":{x},"y":{y}}}"#));
    assert_eq!(hit(&mut e, -30.0, -30.0), Value::Null);
    assert_eq!(hit(&mut e, -10.0, -10.0), Value::Null);
    assert_eq!(hit(&mut e, 10.0, 10.0), json!([6]));
    run(
        &mut e,
        r#"[{"op":"addShape","parentId":1,"kind":"rect","rect":[380,0,40,40]}]"#,
    )
    .unwrap();
    assert_eq!(hit(&mut e, 400.0, 20.0), json!([10]));
    assert_eq!(hit(&mut e, 400.5, 20.0), Value::Null);
    let in_rect = |e: &mut Editor, r: &str| q(e, &format!(r#"{{"query":"inRect","rect":{r}}}"#));
    assert_eq!(in_rect(&mut e, "[-60, -60, 55, 55]"), json!([]));
    assert_eq!(in_rect(&mut e, "[5, 5, 5, 5]"), json!([6]));
    // A box touching the artboard's left edge from outside shares no area with it; a flat line inside does count.
    let add = r#"[{"op":"addShape","parentId":1,"kind":"rect","rect":[-40,100,40,40]},
        {"op":"addPath","parentId":1,"vertices":[{"x":100,"y":300},{"x":200,"y":300}],"closed":false}]"#;
    let [_, line] = run(&mut e, add).unwrap()[..] else {
        panic!()
    };
    assert_eq!(in_rect(&mut e, "[0, 90, 10, 60]"), json!([]));
    assert_eq!(in_rect(&mut e, "[-50, 90, 60, 60]"), json!([]));
    assert_eq!(in_rect(&mut e, "[150, 290, 10, 20]"), json!([line]));
}
