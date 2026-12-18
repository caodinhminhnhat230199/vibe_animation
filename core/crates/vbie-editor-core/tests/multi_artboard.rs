#![allow(clippy::unwrap_used)]

use serde_json::{Value as Json, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};

fn apply(e: &mut Editor, cmds: Json) -> Result<Vec<u32>, EditError> {
    e.apply(&parse_commands(&cmds.to_string()).unwrap())
}

fn query(e: &mut Editor, q: Json) -> Json {
    e.query(&parse_query(&q.to_string()).unwrap()).unwrap()
}

#[test]
fn add_second_artboard_and_switch_active_artboard() {
    let mut e = Editor::new();
    let created = apply(
        &mut e,
        json!([{"op": "addArtboard", "name": "Card", "width": 320, "height": 200}]),
    )
    .unwrap();
    assert_eq!(created.len(), 1);
    let second = created[0];

    let list = query(&mut e, json!({"query": "artboards"}));
    let arr = list.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["active"], true);
    assert_eq!(arr[1]["name"], "Card");
    assert_eq!(arr[1]["active"], false);

    // Switch active artboard to Card -> tree, artboard query, and draw all target Card.
    e.set_active_artboard(Some(second)).unwrap();
    assert_eq!(e.active_artboard(), Some(second));
    assert_eq!(query(&mut e, json!({"query": "artboard"}))["id"], second);
    assert_eq!(query(&mut e, json!({"query": "artboard"}))["width"], 320.0);

    let shape = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": second, "kind": "rect", "rect": [10, 10, 100, 60]}]),
    )
    .unwrap()[0];
    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(tree["id"], second);
    assert_eq!(tree["children"][0]["id"], shape);
    assert!(e.draw(None, 0.0).unwrap() > 0);

    // Invalid artboard id rejected cleanly.
    assert_eq!(
        e.set_active_artboard(Some(shape)).unwrap_err().code(),
        "badCommand"
    );

    // Switching back to None targets first artboard again.
    e.set_active_artboard(None).unwrap();
    assert_eq!(query(&mut e, json!({"query": "artboard"}))["id"], 1);
}

#[test]
fn assets_query_groups_swatches_and_updates_in_one_undo() {
    let mut e = Editor::new();
    let board = query(&mut e, json!({"query": "artboard"}))["id"]
        .as_u64()
        .unwrap() as u32;
    let s1 = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "rect", "rect": [0, 0, 50, 50]}]),
    )
    .unwrap()[0];
    let s2 = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": board, "kind": "ellipse", "rect": [60, 0, 50, 50]}]),
    )
    .unwrap()[0];

    let assets = query(&mut e, json!({"query": "assets"}));
    let swatches = assets["swatches"].as_array().unwrap();
    assert_eq!(swatches.len(), 1);
    assert_eq!(swatches[0]["count"], 2);
    let obj_ids: Vec<u64> = swatches[0]["objectIds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(obj_ids.len(), 2);

    // Batch update every object sharing the swatch in 1 undo step.
    let batch: Vec<Json> = obj_ids
        .iter()
        .map(|&id| json!({"op": "set", "id": id, "key": "color", "value": "#FFFF00AA"}))
        .collect();
    apply(&mut e, Json::Array(batch)).unwrap();

    let updated = query(&mut e, json!({"query": "assets"}));
    assert_eq!(updated["swatches"][0]["color"], "#FFFF00AA");
    assert_eq!(updated["swatches"][0]["count"], 2);

    // Single undo reverts both shapes' colors back!
    assert!(e.undo().unwrap());
    let reverted = query(&mut e, json!({"query": "assets"}));
    assert_ne!(reverted["swatches"][0]["color"], "#FFFF00AA");
    assert!(s1 != s2);

    // Invalid artboard dimensions are rejected cleanly.
    assert_eq!(
        apply(
            &mut e,
            json!([{"op": "addArtboard", "width": 0, "height": 100}])
        )
        .unwrap_err()
        .code(),
        "badCommand"
    );
    assert_eq!(
        apply(
            &mut e,
            json!([{"op": "addArtboard", "width": 20000, "height": 100}])
        )
        .unwrap_err()
        .code(),
        "badCommand"
    );

    // Fixtures with images & fonts report usage counts accurately.
    let images_bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/images.vbie.json"
    ))
    .unwrap();
    let mut img_ed = Editor::open(&images_bytes).unwrap();
    let img_assets = query(&mut img_ed, json!({"query": "assets"}));
    assert!(!img_assets["images"].as_array().unwrap().is_empty());

    let text_bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/text.vbie.json"
    ))
    .unwrap();
    let mut txt_ed = Editor::open(&text_bytes).unwrap();
    let txt_assets = query(&mut txt_ed, json!({"query": "assets"}));
    assert!(!txt_assets["fonts"].as_array().unwrap().is_empty());
    assert!(txt_assets["fonts"][0]["usageCount"].as_u64().unwrap() >= 1);
}
