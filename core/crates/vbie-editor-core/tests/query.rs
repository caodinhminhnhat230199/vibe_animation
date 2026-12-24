#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_draw::{Command, decode};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};

const FIX: &str = "../../../fixtures";

fn open(name: &str) -> Editor {
    let path = format!("{}/{FIX}/{name}.vbie.json", env!("CARGO_MANIFEST_DIR"));
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn golden(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/{FIX}/golden/{name}/t0000.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn query(e: &mut Editor, json: &str) -> Result<Value, EditError> {
    e.query(&parse_query(json).unwrap())
}

fn q(e: &mut Editor, json: &str) -> Value {
    query(e, json).unwrap()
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

fn child_ids(node: &Value) -> Vec<u64> {
    let children = node["children"].as_array().unwrap();
    children.iter().map(|c| c["id"].as_u64().unwrap()).collect()
}

fn find(node: &Value, id: u64) -> Option<&Value> {
    if node["id"] == id {
        return Some(node);
    }
    let children = node["children"].as_array()?;
    children.iter().find_map(|c| find(c, id))
}

#[test]
fn draw_matches_the_runtime_golden() {
    for name in ["bounce", "shapes", "images"] {
        let mut e = open(name);
        let n = e.draw(None, 0.0).unwrap();
        assert_eq!(n, e.draw_list().len());
        assert_eq!(e.draw_list(), golden(name), "{name}");
        // A second draw of the same pose sends no path or image again.
        e.draw(None, 0.0).unwrap();
        let resent =
            |c: &Command| !matches!(c, Command::DefinePath { .. } | Command::DefineImage { .. });
        let mut want = decode(&golden(name)).unwrap();
        want.retain(resent);
        assert_eq!(decode(e.draw_list()).unwrap(), want, "{name} again");
    }
}

#[test]
fn draw_follows_edits_and_undo() {
    let mut e = open("bounce");
    e.apply(&parse_commands(r#"[{"op":"set","id":2,"key":"x","value":120}]"#).unwrap())
        .unwrap();
    e.draw(None, 0.0).unwrap();
    let tx = decode(e.draw_list())
        .unwrap()
        .into_iter()
        .filter_map(|c| match c {
            Command::Transform(m) => Some(m.0[4]),
            _ => None,
        })
        .nth(1);
    assert_eq!(tx, Some(120.0));
    e.undo().unwrap();
    e.draw(None, 0.0).unwrap();
    let tx_undone = decode(e.draw_list())
        .unwrap()
        .into_iter()
        .filter_map(|c| match c {
            Command::Transform(m) => Some(m.0[4]),
            _ => None,
        })
        .nth(1);
    assert_eq!(tx_undone, Some(100.0));
    e.invalidate_draw();
    e.draw(None, 0.0).unwrap();
    assert_eq!(e.draw_list(), golden("bounce"));
}

#[test]
fn tree_and_artboard() {
    let mut e = open("groups");
    let tree = q(&mut e, r#"{"query":"tree"}"#);
    assert_eq!(tree["id"], 1);
    assert_eq!(tree["type"], "Artboard");
    assert_eq!(tree["name"], "Groups");
    assert_eq!(child_ids(&tree), [2, 8, 17, 22, 26]);
    assert_eq!(child_ids(find(&tree, 2).unwrap()), [3]);
    assert_eq!(child_ids(find(&tree, 3).unwrap()), [4]);
    assert_eq!(child_ids(find(&tree, 4).unwrap()), [] as [u64; 0]);
    assert_eq!(find(&tree, 9).unwrap()["type"], "Shape");
    assert_eq!(
        q(&mut e, r#"{"query":"artboard"}"#),
        json!({"id":1,"name":"Groups","width":400.0,"height":400.0})
    );
}

#[test]
fn props_values_defaults_mixed_animated() {
    let mut e = open("bounce");
    let p = q(&mut e, r#"{"query":"props","ids":[2]}"#);
    assert_close(
        &p["x"],
        json!({"value": 100, "mixed": false, "animated": false}),
    );
    assert_close(
        &p["y"],
        json!({"value": 40, "mixed": false, "animated": true}),
    );
    assert_close(
        &p["rotation"],
        json!({"value": 0, "mixed": false, "animated": true}),
    );
    assert_close(&p["opacity"]["value"], json!(1));
    assert_eq!(p["name"]["value"], "Box");
    assert!(p.get("id").is_none() && p.get("parentId").is_none());

    let mut g = open("groups");
    let p = q(&mut g, r#"{"query":"props","ids":[9,13]}"#);
    assert_eq!(p["x"]["value"], Value::Null);
    assert_eq!(p["x"]["mixed"], true);
    assert_close(
        &p["y"],
        json!({"value": 0, "mixed": false, "animated": false}),
    );
    assert_eq!(
        query(&mut g, r#"{"query":"props","ids":[99]}"#),
        Err(EditError::UnknownId(99))
    );
}

#[test]
fn bounds_single_multi_rotated() {
    let mut e = open("bounce");
    assert_close(
        &q(&mut e, r#"{"query":"bounds","ids":[2]}"#),
        json!({"aabb":[50,15,100,50],"obb":{
            "corners":[[50,15],[150,15],[150,65],[50,65]],
            "width":100,"height":50,"rotation":0}}),
    );
    assert_eq!(
        query(&mut e, r#"{"query":"bounds","ids":[99]}"#),
        Err(EditError::UnknownId(99))
    );

    let mut g = open("groups");
    assert_close(
        &q(&mut g, r#"{"query":"bounds","ids":[8]}"#)["aabb"],
        json!([280, 80, 60, 40]),
    );
    let multi = q(&mut g, r#"{"query":"bounds","ids":[9,22]}"#);
    assert_close(&multi["aabb"], json!([280, 80, 40, 240]));
    assert_close(&multi["obb"]["rotation"], json!(0));
    assert_close(&multi["obb"]["width"], json!(40));
    let nested = q(&mut g, r#"{"query":"bounds","ids":[4]}"#)["obb"].clone();
    assert_close(&nested["width"], json!(30));
    assert_close(&nested["height"], json!(30));
    assert_close(&nested["rotation"], json!(0.3));

    let mut s = open("shapes");
    assert_close(
        &q(&mut s, r#"{"query":"bounds","ids":[6]}"#)["aabb"],
        json!([120, 35, 80, 50]),
    );

    let created = g
        .apply(
            &parse_commands(r#"[{"op":"create","object":{"type":"Group","parentId":1}}]"#).unwrap(),
        )
        .unwrap();
    let empty = format!(r#"{{"query":"bounds","ids":[{}]}}"#, created[0]);
    assert_eq!(q(&mut g, &empty), Value::Null);
}

#[test]
fn hit_test_topmost_with_chain_and_tolerance() {
    let hit = |e: &mut Editor, x: f32, y: f32, tol: f32| {
        q(
            e,
            &format!(r#"{{"query":"hitTest","x":{x},"y":{y},"tolerance":{tol}}}"#),
        )
    };
    let mut g = open("groups");
    assert_eq!(hit(&mut g, 310.0, 100.0, 0.0), json!([13, 8]));
    assert_eq!(hit(&mut g, 285.0, 100.0, 0.0), json!([9, 8]));
    assert_eq!(hit(&mut g, 10.0, 10.0, 0.0), Value::Null);

    let mut b = open("bounce");
    assert_eq!(hit(&mut b, 151.0, 40.0, 0.0), Value::Null);
    assert_eq!(hit(&mut b, 151.0, 40.0, 2.0), json!([2]));

    let mut s = open("shapes");
    assert_eq!(hit(&mut s, 160.0, 170.0, 0.0), Value::Null);
    assert_eq!(hit(&mut s, 160.0, 141.0, 0.0), json!([18]));

    let mut i = open("images");
    assert_eq!(hit(&mut i, 60.0, 80.0, 0.0), json!([3]));
}

#[test]
fn in_rect_returns_touching_top_level_ids() {
    let mut g = open("groups");
    let in_rect = |e: &mut Editor, r: &str| q(e, &format!(r#"{{"query":"inRect","rect":{r}}}"#));
    assert_eq!(in_rect(&mut g, "[250, 50, 100, 100]"), json!([8]));
    assert_eq!(in_rect(&mut g, "[350, 150, -100, -100]"), json!([8]));
    assert_eq!(
        in_rect(&mut g, "[0, 0, 400, 400]"),
        json!([2, 8, 17, 22, 26])
    );
}

#[test]
fn no_artboard_draws_nothing_and_queries_are_empty() {
    let anim = br#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[
        {"type":"Animation","id":1,"name":"A","duration":1}]}"#;
    let mut e = Editor::open(anim).unwrap();
    assert_eq!(e.draw(None, 0.0), Ok(0));
    assert!(e.draw_list().is_empty());
    for query in [
        r#"{"query":"tree"}"#,
        r#"{"query":"artboard"}"#,
        r#"{"query":"bounds","ids":[1]}"#,
        r#"{"query":"hitTest","x":0,"y":0,"tolerance":4}"#,
    ] {
        assert_eq!(q(&mut e, query), Value::Null, "{query}");
    }
    assert_eq!(
        q(&mut e, r#"{"query":"inRect","rect":[0,0,9,9]}"#),
        json!([])
    );

    let zero = br#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[
        {"type":"Artboard","id":1,"name":"Z","width":0,"height":0}]}"#;
    let mut z = Editor::open(zero).unwrap();
    assert_eq!(z.draw(None, 0.0), Ok(0));
    assert_eq!(q(&mut z, r#"{"query":"tree"}"#)["name"], "Z");
}

#[test]
fn bad_query() {
    for text in [
        r#"{"query":"nope"}"#,
        r#"{"query":"hitTest","x":0,"y":0,"tolerence":4}"#, // typo field
    ] {
        let err = parse_query(text).unwrap_err();
        assert!(matches!(err, EditError::BadQuery(_)), "{text}");
        assert_eq!(err.code(), "badQuery");
    }
}

#[test]
fn tree_reports_shape_mask_mode_only_when_set() {
    let mut e = open("masks");
    let tree = q(&mut e, r#"{"query":"tree"}"#);
    // Shape 2 ("Bg") has no maskMode -> omits "mask" field cleanly.
    assert!(find(&tree, 2).unwrap().get("mask").is_none(), "{tree}");
    // Shape 11 ("AlphaMask") -> "mask": "alpha"; Shape 32 ("LumMaskA") -> "mask": "luminance".
    assert_eq!(find(&tree, 11).unwrap()["mask"], "alpha");
    assert_eq!(find(&tree, 32).unwrap()["mask"], "luminance");
    // Unmasked bounce shape keeps existing schema with no "mask" field.
    let mut b = open("bounce");
    let bt = q(&mut b, r#"{"query":"tree"}"#);
    assert!(find(&bt, 2).unwrap().get("mask").is_none());
}

#[test]
fn tree_reports_hidden_when_opacity_zero() {
    let mut e = open("bounce");
    let tree = q(&mut e, r#"{"query":"tree"}"#);
    assert!(find(&tree, 2).unwrap().get("hidden").is_none());
    e.apply(
        &vbie_editor_core::parse_commands(r#"[{"op":"set","id":2,"key":"opacity","value":0}]"#)
            .unwrap(),
    )
    .unwrap();
    let hidden_tree = q(&mut e, r#"{"query":"tree"}"#);
    assert_eq!(find(&hidden_tree, 2).unwrap()["hidden"], true);
}

#[test]
fn effects_query_returns_v1_6_stack_and_posed_blur_radius() {
    let mut e = open("multi-effects");
    let stack = q(&mut e, r#"{"query":"effects","id":6}"#);
    let arr = stack.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["type"], "DropShadow");
    assert_eq!(arr[1]["type"], "OuterGlow");
    assert_eq!(arr[1]["blurRadius"], 10.0);
    assert_eq!(arr[2]["enabled"], false);

    // Posed at animation 24 time 1.0 -> OuterGlow blurRadius animates to 18.0.
    let posed = q(
        &mut e,
        r#"{"query":"effects","id":6,"animation":24,"time":1.0}"#,
    );
    assert_eq!(posed[1]["blurRadius"], 18.0);

    // InnerShadow + LayerBlur on shape 13, BackgroundBlur on shape 19.
    let s13 = q(&mut e, r#"{"query":"effects","id":13}"#);
    assert_eq!(s13[0]["type"], "InnerShadow");
    assert_eq!(s13[1]["type"], "LayerBlur");
    let s19 = q(&mut e, r#"{"query":"effects","id":19}"#);
    assert_eq!(s19[0]["type"], "BackgroundBlur");
}

#[test]
fn geometry_shapes_lists_only_shapes_with_geometry() {
    let mut e = Editor::new();
    let ids = e
        .apply(
            &parse_commands(
                r#"[{"op":"addShape","parentId":1,"kind":"rect","rect":[0,0,10,10]},
                {"op":"create","object":{"type":"Shape","parentId":1}},
                {"op":"create","object":{"type":"Group","parentId":1}},
                {"op":"addShape","parentId":1,"kind":"ellipse","rect":[0,0,10,10]}]"#,
            )
            .unwrap(),
        )
        .unwrap();
    assert_eq!(
        q(&mut e, r#"{"query":"geometryShapes"}"#),
        json!([ids[0], ids[3]])
    );
}
