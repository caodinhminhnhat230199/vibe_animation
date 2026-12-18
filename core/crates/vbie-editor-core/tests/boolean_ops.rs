#![allow(clippy::unwrap_used)]

use serde_json::{Value as Json, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};

fn apply(e: &mut Editor, cmds: Json) -> Result<Vec<u32>, EditError> {
    e.apply(&parse_commands(&cmds.to_string()).unwrap())
}

fn query(e: &mut Editor, q: Json) -> Json {
    e.query(&parse_query(&q.to_string()).unwrap()).unwrap()
}

fn two_overlapping_rects() -> (Editor, u32, u32) {
    let mut e = Editor::new();
    let board = query(&mut e, json!({"query": "artboard"}))["id"]
        .as_u64()
        .unwrap() as u32;
    let a = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "rect", "rect": [50, 50, 100, 100]}]),
    )
    .unwrap()[0];
    let b = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "rect", "rect": [100, 50, 100, 100]}]),
    )
    .unwrap()[0];
    (e, a, b)
}

#[test]
fn boolean_union_combines_overlapping_rects_and_undoes_in_one_step() {
    let (mut e, a, b) = two_overlapping_rects();
    let created = apply(
        &mut e,
        json!([{"op": "booleanOp", "ids": [a, b], "kind": "union"}]),
    )
    .unwrap();
    assert_eq!(created.len(), 1);
    let merged = created[0];

    let bounds = query(&mut e, json!({"query": "bounds", "ids": [merged]}));
    let aabb = bounds["aabb"].as_array().unwrap();
    assert!((aabb[0].as_f64().unwrap() - 50.0).abs() < 1.0);
    assert!((aabb[1].as_f64().unwrap() - 50.0).abs() < 1.0);
    assert!((aabb[2].as_f64().unwrap() - 150.0).abs() < 1.0);
    assert!((aabb[3].as_f64().unwrap() - 100.0).abs() < 1.0);

    // One undo restores both original rects.
    assert!(e.undo().unwrap());
    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(tree["children"].as_array().unwrap().len(), 2);
}

#[test]
fn boolean_subtract_intersect_and_exclude_produce_valid_bounds() {
    // Subtract: [50..150] - [100..200] -> [50..100] x [50..150].
    let (mut e, a, b) = two_overlapping_rects();
    let sub = apply(
        &mut e,
        json!([{"op": "booleanOp", "ids": [a, b], "kind": "subtract"}]),
    )
    .unwrap()[0];
    let sub_aabb = query(&mut e, json!({"query": "bounds", "ids": [sub]}))["aabb"]
        .as_array()
        .unwrap()
        .clone();
    assert!((sub_aabb[0].as_f64().unwrap() - 50.0).abs() < 1.0);
    assert!((sub_aabb[2].as_f64().unwrap() - 50.0).abs() < 1.0);

    // Intersect: [50..150] & [100..200] -> [100..150] x [50..150].
    let (mut e2, a2, b2) = two_overlapping_rects();
    let inter = apply(
        &mut e2,
        json!([{"op": "booleanOp", "ids": [a2, b2], "kind": "intersect"}]),
    )
    .unwrap()[0];
    let inter_aabb = query(&mut e2, json!({"query": "bounds", "ids": [inter]}))["aabb"]
        .as_array()
        .unwrap()
        .clone();
    assert!((inter_aabb[0].as_f64().unwrap() - 100.0).abs() < 1.0);
    assert!((inter_aabb[2].as_f64().unwrap() - 50.0).abs() < 1.0);

    // Exclude: produces two separate contours spanning [50..200].
    let (mut e3, a3, b3) = two_overlapping_rects();
    let excl = apply(
        &mut e3,
        json!([{"op": "booleanOp", "ids": [a3, b3], "kind": "exclude"}]),
    )
    .unwrap()[0];
    let path_info = query(&mut e3, json!({"query": "path", "id": excl}));
    assert_eq!(path_info["paths"].as_array().unwrap().len(), 2);
}

#[test]
fn boolean_works_on_cubic_ellipses_and_rejects_invalid_inputs() {
    let mut e = Editor::new();
    let board = query(&mut e, json!({"query": "artboard"}))["id"]
        .as_u64()
        .unwrap() as u32;
    let c1 = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "ellipse", "rect": [40, 40, 80, 80]}]),
    )
    .unwrap()[0];
    let c2 = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "ellipse", "rect": [80, 40, 80, 80]}]),
    )
    .unwrap()[0];
    let u = apply(
        &mut e,
        json!([{"op": "booleanOp", "ids": [c1, c2], "kind": "union"}]),
    )
    .unwrap()[0];
    let aabb = query(&mut e, json!({"query": "bounds", "ids": [u]}))["aabb"]
        .as_array()
        .unwrap()
        .clone();
    assert!((aabb[2].as_f64().unwrap() - 120.0).abs() < 2.0);

    // Fewer than 2 distinct shapes fails cleanly.
    let err = apply(
        &mut e,
        json!([{"op": "booleanOp", "ids": [u], "kind": "union"}]),
    )
    .unwrap_err();
    assert_eq!(err.code(), "badCommand");

    // Intersecting two disjoint rects fails with Invalid without mutating the doc.
    let d1 = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "rect", "rect": [0, 0, 20, 20]}]),
    )
    .unwrap()[0];
    let d2 = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "rect", "rect": [200, 200, 20, 20]}]),
    )
    .unwrap()[0];
    let empty_err = apply(
        &mut e,
        json!([{"op": "booleanOp", "ids": [d1, d2], "kind": "intersect"}]),
    )
    .unwrap_err();
    assert_eq!(empty_err.code(), "badCommand");
}
