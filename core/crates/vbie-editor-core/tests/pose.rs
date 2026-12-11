//! Draws and queries at a pose (animation + time), and delta draw lists (Calls 1, 2).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_draw::{Command, decode};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn query(e: &mut Editor, json: &str) -> Result<Value, EditError> {
    e.query(&parse_query(json).unwrap())
}

fn q(e: &mut Editor, json: &str) -> Value {
    query(e, json).unwrap()
}

#[track_caller]
fn near(v: &Value, want: f64) {
    let got = v.as_f64().unwrap_or(f64::NAN);
    assert!((got - want).abs() < 1e-3, "got {v}, want {want}");
}

#[test]
fn props_report_the_posed_value() {
    let mut e = open("bounce");
    let p = q(
        &mut e,
        r#"{"query":"props","ids":[2],"animation":6,"time":0.5}"#,
    );
    near(&p["y"]["value"], 100.0);
    assert_eq!(p["y"]["mixed"], false);
    assert_eq!(p["y"]["animated"], true);
    near(&p["rotation"]["value"], std::f64::consts::FRAC_PI_2);
    assert_eq!(p["x"]["value"], 100.0);
    assert_eq!(p["x"]["animated"], false);

    let base = q(&mut e, r#"{"query":"props","ids":[2]}"#);
    assert_eq!(base["y"]["value"], 40.0);
    assert_eq!(base["y"]["animated"], true);
}

#[test]
fn geometry_queries_take_the_pose() {
    let mut e = open("bounce");
    let b = q(
        &mut e,
        r#"{"query":"bounds","ids":[2],"animation":6,"time":0.5}"#,
    );
    let aabb = b["aabb"].as_array().unwrap();
    for (v, want) in aabb.iter().zip([75.0, 50.0, 50.0, 100.0]) {
        near(v, want);
    }
    let hit = r#"{"query":"hitTest","x":100,"y":140,"animation":6,"time":0.5}"#;
    assert_eq!(q(&mut e, hit), json!([2]));
    let base = r#"{"query":"hitTest","x":100,"y":140}"#;
    assert_eq!(q(&mut e, base), Value::Null);
}

#[test]
fn shape_reports_posed_colors() {
    let mut e = open("bounce");
    let keys = r##"[{"op":"create","object":{"type":"KeyedProperty","parentId":6,
        "props":{"objectId":5,"property":"color"},"children":[
        {"type":"KeyframeColor","props":{"time":0,"colorValue":"#FF000000"}},
        {"type":"KeyframeColor","props":{"time":1,"colorValue":"#FFFFFFFF"}}]}}]"##;
    e.apply(&parse_commands(keys).unwrap()).unwrap();
    let posed = q(
        &mut e,
        r#"{"query":"shape","id":2,"animation":6,"time":0.5}"#,
    );
    assert_eq!(posed["fills"][0]["paint"]["color"], "#FF808080");
    let base = q(&mut e, r#"{"query":"shape","id":2}"#);
    assert_eq!(base["fills"][0]["paint"]["color"], "#FF3B5BDB");
}

#[test]
fn pose_errors() {
    let mut e = open("bounce");
    let err = query(&mut e, r#"{"query":"props","ids":[2],"animation":99}"#).unwrap_err();
    assert_eq!(err.code(), "unknownId");
    let err = query(&mut e, r#"{"query":"props","ids":[2],"animation":2}"#).unwrap_err();
    assert_eq!(err.code(), "notAnimation");
    assert_eq!(
        err.to_string(),
        "object 2 is not an animation of the first artboard"
    );
}

#[test]
fn draws_are_deltas_after_the_first() {
    let mut e = open("kitchen-sink");
    let draw = |e: &mut Editor, t: f32| {
        e.draw(Some(209), t).unwrap();
        decode(e.draw_list()).unwrap()
    };
    let has = |c: &[Command], f: fn(&Command) -> bool| c.iter().any(f);
    let image = |c: &Command| matches!(c, Command::DefineImage { .. });
    let define = |c: &Command| matches!(c, Command::DefinePath { .. });
    let update = |c: &Command| matches!(c, Command::UpdatePath { .. });

    let c = draw(&mut e, 0.0);
    assert!(has(&c, image) && has(&c, define));
    let c = draw(&mut e, 0.25);
    assert!(!has(&c, image) && !has(&c, define) && has(&c, update));
    let c = draw(&mut e, 0.25);
    assert!(!has(&c, define) && !has(&c, update));

    let rename = r#"[{"op":"set","id":2,"key":"name","value":"N"}]"#;
    e.apply(&parse_commands(rename).unwrap()).unwrap();
    let c = draw(&mut e, 0.25);
    assert!(has(&c, image) && has(&c, define));
}
