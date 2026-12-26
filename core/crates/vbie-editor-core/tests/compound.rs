#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::{Value, json};
use vbie_editor_core::{Command, EditError, Editor, parse_commands, parse_query};
use vbie_schema::{prop_def, type_def};

fn open(name: &str) -> Editor {
    let path = format!(
        "{}/../../../fixtures/{name}.vbie.json",
        env!("CARGO_MANIFEST_DIR")
    );
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn cmds(json: &str) -> Vec<Command> {
    parse_commands(json).unwrap()
}

fn run(e: &mut Editor, json: &str) -> Result<Vec<u32>, EditError> {
    e.apply(&cmds(json))
}

fn q(e: &mut Editor, json: &str) -> Value {
    e.query(&parse_query(json).unwrap()).unwrap()
}

/// The `props` query value of `key` on `id`.
fn prop(e: &mut Editor, id: u32, key: &str) -> Value {
    q(e, &format!(r#"{{"query":"props","ids":[{id}]}}"#))[key]["value"].clone()
}

#[track_caller]
fn near(got: &Value, want: f64) {
    let g = got.as_f64().unwrap();
    assert!((g - want).abs() < 1e-3, "got {g}, want {want}");
}

/// Type name and stored `(name, value)` pairs of `id`, in stored order.
fn stored(e: &Editor, id: u32) -> (&'static str, Vec<(&'static str, String)>) {
    let o = e.document().objects.iter().find(|o| o.id() == id).unwrap();
    let props = o
        .properties
        .iter()
        .map(|p| (prop_def(p.key).unwrap().name, format!("{:?}", p.value)))
        .collect();
    (type_def(o.type_key).unwrap().name, props)
}

fn keys(e: &Editor, id: u32) -> Vec<&'static str> {
    stored(e, id).1.into_iter().map(|(k, _)| k).collect()
}

fn children(e: &Editor, parent: u32) -> Vec<u32> {
    let objects = &e.document().objects;
    let kids = objects.iter().filter(|o| o.parent_id() == Some(parent));
    kids.map(|o| o.id()).collect()
}

fn bounds(e: &mut Editor, id: u32) -> Vec<f64> {
    let b = q(e, &format!(r#"{{"query":"bounds","ids":[{id}]}}"#));
    let corners = b["obb"]["corners"].as_array().unwrap().iter();
    let flat = b["aabb"]
        .as_array()
        .unwrap()
        .iter()
        .chain(corners.flat_map(|c| c.as_array().unwrap()));
    flat.map(|v| v.as_f64().unwrap()).collect()
}

fn add_shape(kind: &str, rect: &str) -> String {
    format!(r#"[{{"op":"addShape","parentId":1,"kind":"{kind}","rect":{rect}}}]"#)
}

#[test]
fn nested_create_assigns_ids_depth_first() {
    let mut e = open("bounce");
    let before = e.document().clone();
    let c = r##"[{"op":"create","object":{"type":"Fill","parentId":2,"children":[{"type":"SolidColor","props":{"color":"#FF00FF00"}}]}}]"##;
    assert_eq!(run(&mut e, c), Ok(vec![14]));
    let (ty, props) = stored(&e, 15);
    assert_eq!(ty, "SolidColor");
    assert!(props.contains(&("parentId", "Id(14)".into())));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
}

#[test]
fn nested_child_rules() {
    let mut e = open("bounce");
    let bad = r#"[{"op":"create","object":{"type":"Shape","parentId":1,"children":[{"type":"Rect","parentId":4,"props":{"width":1,"height":1}}]}}]"#;
    let err = run(&mut e, bad).unwrap_err();
    assert_eq!(err.code(), "badCommand");
    assert_eq!(
        err.to_string(),
        "bad command: a child object takes its parent from the tree"
    );
    let ok = r#"[{"op":"create","object":{"type":"Shape","parentId":1,"children":[{"type":"Rect","id":50,"props":{"width":1,"height":1}}]}}]"#;
    assert_eq!(run(&mut e, ok), Ok(vec![14]));
    assert_eq!(children(&e, 14), [50]);
}

#[test]
fn created_lists_roots() {
    let mut e = open("bounce");
    let c = r##"[{"op":"create","object":{"type":"Fill","parentId":2,"children":[{"type":"SolidColor","props":{"color":"#FF00FF00"}}]}},
        {"op":"addShape","parentId":1,"kind":"rect","rect":[0,0,10,10]}]"##;
    assert_eq!(run(&mut e, c), Ok(vec![14, 16]));
}

#[test]
fn add_shape_rect_builds_shape_geometry_and_fill() {
    let mut e = Editor::new();
    assert_eq!(
        run(&mut e, &add_shape("rect", "[10,20,100,50]")),
        Ok(vec![2])
    );
    assert_eq!(stored(&e, 2).0, "Shape");
    assert_eq!(prop(&mut e, 2, "name"), json!("Rectangle 1"));
    near(&prop(&mut e, 2, "x"), 60.0);
    near(&prop(&mut e, 2, "y"), 45.0);
    assert_eq!(children(&e, 1), [2]);
    assert_eq!(stored(&e, 3).0, "Rect");
    near(&prop(&mut e, 3, "width"), 100.0);
    near(&prop(&mut e, 3, "height"), 50.0);
    assert_eq!(children(&e, 2), [3, 4]);
    assert_eq!(stored(&e, 4).0, "Fill");
    assert_eq!(stored(&e, 5).0, "SolidColor");
    assert_eq!(children(&e, 4), [5]);
    assert_eq!(prop(&mut e, 5, "color"), json!("#FFD9D9D9"));
    let b = bounds(&mut e, 2);
    [10.0, 20.0, 100.0, 50.0]
        .iter()
        .enumerate()
        .for_each(|(i, w)| near(&json!(b[i]), *w));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), Editor::new().document());
}

#[test]
fn add_shape_kinds_names_and_negative_rect() {
    let mut e = Editor::new();
    assert_eq!(
        run(&mut e, &add_shape("ellipse", "[110,70,-100,-50]")),
        Ok(vec![2])
    );
    assert_eq!(prop(&mut e, 2, "name"), json!("Ellipse 1"));
    near(&prop(&mut e, 2, "x"), 60.0);
    near(&prop(&mut e, 2, "y"), 45.0);
    assert_eq!(stored(&e, 3).0, "Ellipse");
    near(&prop(&mut e, 3, "width"), 100.0);
    near(&prop(&mut e, 3, "height"), 50.0);

    let poly = run(&mut e, &add_shape("polygon", "[0,0,10,10]")).unwrap()[0];
    assert_eq!(prop(&mut e, poly, "name"), json!("Polygon 1"));
    assert_eq!(stored(&e, poly + 1).0, "Polygon");
    assert_eq!(prop(&mut e, poly + 1, "points"), json!(3));

    let star = run(&mut e, &add_shape("star", "[0,0,10,10]")).unwrap()[0];
    assert_eq!(prop(&mut e, star, "name"), json!("Star 1"));
    assert_eq!(stored(&e, star + 1).0, "Star");
    near(&prop(&mut e, star + 1, "innerRadius"), 0.382);
    assert!(!keys(&e, star + 1).contains(&"points"));

    let r1 = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    let r2 = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    assert_eq!(prop(&mut e, r1, "name"), json!("Rectangle 1"));
    assert_eq!(prop(&mut e, r2, "name"), json!("Rectangle 2"));
    let rename = format!(r#"[{{"op":"set","id":{r1},"key":"name","value":"Rectangle 7"}}]"#);
    run(&mut e, &rename).unwrap();
    let r3 = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    assert_eq!(prop(&mut e, r3, "name"), json!("Rectangle 8"));

    let mut b = open("bounce");
    let wrong = r#"[{"op":"addShape","parentId":2,"kind":"rect","rect":[0,0,1,1]}]"#;
    assert_eq!(run(&mut b, wrong).unwrap_err().code(), "wrongParent");
    let huge = add_shape("rect", "[0,0,1e39,1]");
    assert_eq!(run(&mut b, &huge).unwrap_err().code(), "nonFinite");
}

#[test]
fn add_path_centers_the_shape_and_marks_cubic_vertices() {
    let mut e = Editor::new();
    let c = r#"[{"op":"addPath","parentId":1,"closed":true,"vertices":[{"x":10,"y":10},{"x":110,"y":10,"inX":-20,"outX":20},{"x":110,"y":60}]}]"#;
    assert_eq!(run(&mut e, c), Ok(vec![2]));
    assert_eq!(prop(&mut e, 2, "name"), json!("Vector 1"));
    near(&prop(&mut e, 2, "x"), 60.0);
    near(&prop(&mut e, 2, "y"), 35.0);
    assert_eq!(stored(&e, 3).0, "PointsPath");
    assert_eq!(prop(&mut e, 3, "closed"), json!(true));
    assert_eq!(children(&e, 3), [4, 5, 6]);
    assert_eq!(keys(&e, 4), ["id", "parentId", "x", "y"]);
    near(&prop(&mut e, 4, "x"), -50.0);
    near(&prop(&mut e, 4, "y"), -25.0);
    let v5 = keys(&e, 5);
    assert!(!v5.contains(&"inY") && !v5.contains(&"outY"));
    near(&prop(&mut e, 5, "x"), 50.0);
    near(&prop(&mut e, 5, "y"), -25.0);
    assert_eq!(prop(&mut e, 5, "vertexKind"), json!("cubic"));
    near(&prop(&mut e, 5, "inX"), -20.0);
    near(&prop(&mut e, 5, "outX"), 20.0);
    near(&prop(&mut e, 6, "x"), 50.0);
    near(&prop(&mut e, 6, "y"), 25.0);
    assert_eq!(stored(&e, 7).0, "Stroke");
    near(&prop(&mut e, 7, "thickness"), 1.0);
    assert_eq!(stored(&e, 8).0, "SolidColor");
    assert_eq!(prop(&mut e, 8, "color"), json!("#FF000000"));
    assert_eq!(children(&e, 2), [3, 7]);

    let one = r#"[{"op":"addPath","parentId":1,"vertices":[{"x":0,"y":0}]}]"#;
    let err = run(&mut e, one).unwrap_err();
    assert_eq!(err.code(), "badCommand");
    assert_eq!(
        err.to_string(),
        "bad command: a path needs at least two vertices"
    );
}

#[test]
fn place_keeps_world_transform() {
    let mut e = open("groups");
    let before = e.document().clone();
    let was = bounds(&mut e, 4);
    assert_eq!(
        run(&mut e, r#"[{"op":"place","ids":[4],"parentId":1}]"#),
        Ok(vec![])
    );
    assert_eq!(
        e.document()
            .objects
            .iter()
            .find(|o| o.id() == 4)
            .unwrap()
            .parent_id(),
        Some(1)
    );
    assert!(children(&e, 3).is_empty());
    assert_eq!(children(&e, 1).last(), Some(&4));
    near(&prop(&mut e, 4, "rotation"), 0.3);
    near(&prop(&mut e, 4, "x"), 113.402);
    near(&prop(&mut e, 4, "y"), 87.491);
    let now = bounds(&mut e, 4);
    was.iter().zip(&now).for_each(|(w, n)| near(&json!(n), *w));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
}

#[test]
fn place_orders_contiguously_and_keeps_same_parent_values() {
    let mut e = open("groups");
    let k22 = keys(&e, 22);
    run(
        &mut e,
        r#"[{"op":"place","ids":[22,2],"parentId":1,"index":0}]"#,
    )
    .unwrap();
    assert_eq!(children(&e, 1), [2, 22, 8, 17, 26]);
    near(&prop(&mut e, 22, "x"), 300.0);
    near(&prop(&mut e, 22, "y"), 300.0);
    assert_eq!(keys(&e, 22), k22);

    run(&mut e, r#"[{"op":"place","ids":[13],"parentId":1}]"#).unwrap();
    assert_eq!(children(&e, 1), [2, 22, 8, 17, 26, 13]);
    near(&prop(&mut e, 13, "x"), 320.0);
    near(&prop(&mut e, 13, "y"), 100.0);
    assert_eq!(children(&e, 8), [9]);
}

#[test]
fn place_errors() {
    let mut e = open("groups");
    let place =
        |ids: &str, parent: u32| format!(r#"[{{"op":"place","ids":{ids},"parentId":{parent}}}]"#);
    assert_eq!(
        run(&mut e, &place("[4]", 9)).unwrap_err().code(),
        "wrongParent"
    );
    assert_eq!(run(&mut e, &place("[2]", 3)).unwrap_err().code(), "cycle");
    assert_eq!(
        run(&mut e, &place("[5]", 1)).unwrap_err().code(),
        "notTransformable"
    );
}

#[test]
fn add_path_open_stores_no_closed_key_and_undoes_exactly() {
    let mut e = Editor::new();
    let c = r#"[{"op":"addPath","parentId":1,"vertices":[{"x":0,"y":0},{"x":10,"y":5}]}]"#;
    assert_eq!(run(&mut e, c), Ok(vec![2]));
    assert_eq!(stored(&e, 3).0, "PointsPath");
    assert!(!keys(&e, 3).contains(&"closed"));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), Editor::new().document());
}

#[test]
fn add_shape_with_index() {
    let mut e = open("bounce");
    let c = r#"[{"op":"addShape","parentId":1,"kind":"rect","rect":[0,0,10,10],"index":0}]"#;
    assert_eq!(run(&mut e, c), Ok(vec![14]));
    assert_eq!(children(&e, 1), [14, 2]);
}

#[test]
fn next_name_reads_digit_suffixes_only() {
    let mut e = Editor::new();
    let r1 = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    let rename = |n: &str| format!(r#"[{{"op":"set","id":{r1},"key":"name","value":"{n}"}}]"#);
    run(&mut e, &rename("Rectangle +7")).unwrap();
    let r2 = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    assert_eq!(prop(&mut e, r2, "name"), json!("Rectangle 1"));
    run(&mut e, &rename("Rectangle 007")).unwrap();
    let r3 = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    assert_eq!(prop(&mut e, r3, "name"), json!("Rectangle 8"));
}

#[test]
fn place_in_place_makes_no_step() {
    let mut e = open("groups");
    let place = r#"[{"op":"place","ids":[2],"parentId":1,"index":0},{"op":"place","ids":[26],"parentId":1},
        {"op":"place","ids":[17,8],"parentId":1,"index":1}]"#;
    assert_eq!(run(&mut e, place), Ok(vec![]));
    assert!(!e.can_undo());
}

/// The layers panel counts layers only: an effect or a layout stored among them is no slot.
#[test]
fn place_index_counts_layers_not_effects() {
    let mut e = open("groups");
    let effect = r#"[{"op":"create","object":{"type":"DropShadow","parentId":8},"index":0}]"#;
    let shadow = run(&mut e, effect).unwrap()[0];
    assert_eq!(children(&e, 8), [shadow, 9, 13]);
    let up = r#"[{"op":"place","ids":[9],"parentId":8,"index":1}]"#;
    run(&mut e, up).unwrap();
    assert_eq!(children(&e, 8), [shadow, 13, 9]);
    // Ungrouping keeps the slot of the group, whatever its parent stores before it.
    let nested = run(&mut e, r#"[{"op":"group","ids":[13]}]"#).unwrap()[0];
    assert_eq!(children(&e, 8), [shadow, nested, 9]);
    run(&mut e, &format!(r#"[{{"op":"ungroup","ids":[{nested}]}}]"#)).unwrap();
    assert_eq!(children(&e, 8), [shadow, 13, 9]);
}

#[test]
fn place_mid_batch_sees_earlier_commands() {
    let mut e = open("groups");
    let c = r#"[{"op":"set","id":2,"key":"x","value":150},{"op":"place","ids":[4],"parentId":1}]"#;
    run(&mut e, c).unwrap();
    near(&prop(&mut e, 4, "x"), 163.402);
    near(&prop(&mut e, 4, "y"), 87.491);
}

#[test]
fn place_with_an_unposed_parent_only_moves() {
    let mut e = Editor::new();
    let board = r#"[{"op":"create","object":{"type":"Artboard","props":{"name":"B","width":50,"height":50},"children":[{"type":"Group","props":{"x":50}}]}}]"#;
    assert_eq!(run(&mut e, board), Ok(vec![2]));
    let s = run(&mut e, &add_shape("rect", "[0,0,10,10]")).unwrap()[0];
    let k = keys(&e, s);
    for parent in [3, 1] {
        let c = format!(r#"[{{"op":"place","ids":[{s}],"parentId":{parent}}}]"#);
        run(&mut e, &c).unwrap();
        assert_eq!(children(&e, parent), [s]);
        near(&prop(&mut e, s, "x"), 5.0);
        assert_eq!(keys(&e, s), k);
    }
}
