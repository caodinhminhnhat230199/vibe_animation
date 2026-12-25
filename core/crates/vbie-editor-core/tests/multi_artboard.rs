#![allow(clippy::unwrap_used)]

use serde_json::{Value as Json, json};
use vbie_editor_core::{EditError, Editor, parse_commands, parse_query};
use vbie_raster::Pixmap;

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

/// A document whose second artboard (id 2) is the active one.
fn on_second_board() -> (Editor, u32) {
    let mut e = Editor::new();
    let second = apply(
        &mut e,
        json!([{"op": "addArtboard", "name": "Card", "width": 320, "height": 200}]),
    )
    .unwrap()[0];
    e.set_active_artboard(Some(second)).unwrap();
    (e, second)
}

fn tool(e: &mut Editor, name: &str, args: Json) -> Json {
    match vbie_editor_core::tools::call_tool(e, name, &args, &[]).unwrap() {
        vbie_editor_core::tools::ToolResult::Json(v) => v,
        other => panic!("{name} gave {other:?}"),
    }
}

#[test]
fn agent_drawings_land_on_the_active_artboard() {
    let (mut e, second) = on_second_board();
    tool(
        &mut e,
        "import_svg",
        json!({"name": "logo", "svg": "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'><rect width='10' height='10'/></svg>"}),
    );
    tool(
        &mut e,
        "draw_pixels",
        json!({"name": "gem", "at": [50, 50], "pixelSize": 4, "palette": {"r": "#FF0000"},
            "frames": [["rr", ".r"], ["r.", "rr"]]}),
    );
    tool(
        &mut e,
        "brush_stroke",
        json!({"name": "line", "strokes": [{"points": [[0, 0], [40, 40]], "width": 4, "color": "#112233"}]}),
    );
    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(tree["id"], second);
    let names: Vec<&str> = tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["logo", "gem", "line"]);
    // The flipbook's animation belongs to the second artboard, and only there.
    let anims = query(&mut e, json!({"query": "animations"}));
    assert_eq!(anims.as_array().unwrap().len(), 1);
    let id = u32::try_from(anims[0]["id"].as_u64().unwrap()).unwrap();
    assert!(e.draw(Some(id), 0.0).unwrap() > 0);
    e.set_active_artboard(None).unwrap();
    assert_eq!(query(&mut e, json!({"query": "animations"})), json!([]));
    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(
        tree.get("children")
            .map_or(0, |c| c.as_array().unwrap().len()),
        0
    );
}

#[test]
fn a_new_animation_and_machine_work_on_the_active_artboard() {
    let (mut e, second) = on_second_board();
    let ids = apply(
        &mut e,
        json!([
            {"op": "addShape", "parentId": second, "kind": "rect", "rect": [10, 10, 100, 60]},
            {"op": "addAnimation", "duration": 1}
        ]),
    )
    .unwrap();
    let (shape, anim) = (ids[0], ids[1]);
    // Keyless, so no artboard owns it yet: it can be posed, and `keyed` writes its first key.
    assert!(e.draw(Some(anim), 0.0).unwrap() > 0);
    apply(
        &mut e,
        json!([{"op": "keyed", "animationId": anim, "time": 0.0,
            "commands": [{"op": "set", "id": shape, "key": "x", "value": 5}]}]),
    )
    .unwrap();
    apply(
        &mut e,
        json!([{"op": "setKeyframe", "animationId": anim, "id": shape, "key": "x", "time": 1, "value": 105}]),
    )
    .unwrap();
    let props = query(
        &mut e,
        json!({"query": "props", "ids": [shape], "animation": anim, "time": 1}),
    );
    assert_eq!(props["x"]["value"], 105.0);
    // The other artboard neither lists it nor takes its keys.
    e.set_active_artboard(None).unwrap();
    assert_eq!(query(&mut e, json!({"query": "animations"})), json!([]));
    let on_first = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10]}]),
    )
    .unwrap()[0];
    let mixed = apply(
        &mut e,
        json!([{"op": "setKeyframe", "animationId": anim, "id": on_first, "key": "x", "time": 0, "value": 1}]),
    )
    .unwrap_err();
    assert_eq!(mixed.code(), "badCommand");

    // A machine that plays it previews on its own artboard.
    e.set_active_artboard(Some(second)).unwrap();
    let hover = tool(
        &mut e,
        "build_interaction",
        json!({"kind": "hover", "targetId": shape, "onAnimationId": anim, "offAnimationId": anim}),
    );
    let machines = query(&mut e, json!({"query": "stateMachines"}));
    assert_eq!(machines.as_array().unwrap().len(), 1, "{hover}");
    let machine = u32::try_from(machines[0]["id"].as_u64().unwrap()).unwrap();
    e.play_start(machine).unwrap();
    e.play_stop();
    e.set_active_artboard(None).unwrap();
    assert_eq!(query(&mut e, json!({"query": "stateMachines"})), json!([]));
}

#[test]
fn a_machine_without_keys_here_says_why_it_cannot_play() {
    let (mut e, _) = on_second_board();
    let machine = apply(&mut e, json!([{"op": "addStateMachine"}])).unwrap()[0];
    let error = e.play_start(machine).unwrap_err();
    assert_eq!(error.code(), "badCommand");
    assert!(
        error
            .to_string()
            .contains("needs an animation with keys here")
    );
}

#[test]
fn image_tools_draw_on_the_active_artboard() {
    let (mut e, second) = on_second_board();
    let mut pixels = Pixmap::new(40, 40).unwrap();
    // A red square on a white background, which the tools strip.
    for (i, pixel) in pixels
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let inside = (10..30).contains(&(i % 40)) && (10..30).contains(&(i / 40));
        pixel.copy_from_slice(if inside {
            &[200, 40, 40, 255]
        } else {
            &[255; 4]
        });
    }
    let png = pixels.encode_png().unwrap();
    let outline = json!([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let region = vbie_editor_core::RasterRegion {
        name: "Part".into(),
        outline: serde_json::from_value(outline.clone()).unwrap(),
        pivot: None,
        parent: None,
    };
    e.import_raster_parts(&png, "Cat", [0.0, 0.0], &[region])
        .unwrap();
    let args = json!({"name": "Hero", "at": [50, 50], "fit": "artboard", "parts": [{"name": "body", "outline": outline}]});
    vbie_editor_core::tools::call_reference_tool(&mut e, "rig_character", &args, &png).unwrap();
    let objects = &e.document().objects;
    let on = |board: u32| {
        let own = |o: &&vbie_format::Object| o.parent_id() == Some(board);
        objects.iter().filter(own).count()
    };
    assert_eq!((on(1), on(second)), (0, 2));
}

#[test]
fn bones_and_constraints_work_on_the_active_artboard() {
    let (mut e, second) = on_second_board();
    let bone = apply(
        &mut e,
        json!([{"op": "addBone", "parentId": second, "x": 10, "y": 10, "boneLength": 40}]),
    )
    .unwrap()[0];
    let shape = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": second, "kind": "ellipse", "rect": [90, 90, 10, 10]}]),
    )
    .unwrap()[0];
    apply(
        &mut e,
        json!([{"op": "addConstraint", "parentId": bone, "kind": {"type": "ik"}, "targetId": shape}]),
    )
    .unwrap();
    let rig = query(&mut e, json!({"query": "rig"}));
    assert_eq!(rig["bones"].as_array().unwrap().len(), 1);
    assert_eq!(rig["constraints"].as_array().unwrap().len(), 1);
}

#[test]
fn deleting_an_artboard_takes_its_animations_and_machines_in_one_undo() {
    let (mut e, second) = on_second_board();
    let ids = apply(
        &mut e,
        json!([
            {"op": "addShape", "parentId": second, "kind": "rect", "rect": [10, 10, 100, 60]},
            {"op": "addShape", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10]},
            {"op": "addAnimation", "name": "Gone", "duration": 1},
            {"op": "addAnimation", "name": "Keyless", "duration": 1}
        ]),
    )
    .unwrap();
    let (shape, kept_shape, gone, keyless) = (ids[0], ids[1], ids[2], ids[3]);
    apply(
        &mut e,
        json!([{"op": "setKeyframe", "animationId": gone, "id": shape, "key": "x", "time": 0, "value": 5}]),
    )
    .unwrap();
    tool(
        &mut e,
        "build_interaction",
        json!({"kind": "hover", "targetId": shape, "onAnimationId": gone, "offAnimationId": gone}),
    );
    let before = e.document().clone();

    apply(&mut e, json!([{"op": "deleteArtboard", "id": second}])).unwrap();

    // The first artboard is active again, and nothing of the deleted one shows on it.
    assert_eq!(e.active_artboard(), Some(1));
    let boards = query(&mut e, json!({"query": "artboards"}));
    assert_eq!(boards.as_array().unwrap().len(), 1);
    assert_eq!(boards[0]["active"], true);
    let tree = query(&mut e, json!({"query": "tree"}));
    assert_eq!(tree["children"][0]["id"], kept_shape);
    let anims = query(&mut e, json!({"query": "animations"}));
    assert_eq!(anims.as_array().unwrap().len(), 1);
    assert_eq!(anims[0]["id"], keyless);
    assert_eq!(query(&mut e, json!({"query": "stateMachines"})), json!([]));
    assert!(e.draw(None, 0.0).unwrap() > 0);
    // A new artboard does not become the active one by taking the deleted one's id.
    apply(
        &mut e,
        json!([{"op": "addArtboard", "width": 50, "height": 50}]),
    )
    .unwrap();
    assert_eq!(e.active_artboard(), Some(1));
    assert!(e.undo().unwrap());

    assert!(e.undo().unwrap());
    assert_eq!(e.document(), &before);
    assert_eq!(e.active_artboard(), Some(second));
}

#[test]
fn the_last_artboard_and_other_objects_are_not_deleted_as_artboards() {
    let mut e = Editor::new();
    let shape = apply(
        &mut e,
        json!([{"op": "addShape", "parentId": 1, "kind": "rect", "rect": [0, 0, 10, 10]}]),
    )
    .unwrap()[0];
    let before = e.document().clone();
    for (id, code) in [(1, "badCommand"), (shape, "badCommand"), (999, "unknownId")] {
        let error = apply(&mut e, json!([{"op": "deleteArtboard", "id": id}])).unwrap_err();
        assert_eq!(error.code(), code, "{id}");
    }
    assert_eq!(e.document(), &before);
}

/// One cascade for everything: a delete per animation took O(animations * objects).
#[test]
fn deleting_an_artboard_with_many_animations_stays_fast() {
    let mut objects = vec![
        json!({"type": "Artboard", "id": 1, "width": 100, "height": 100}),
        json!({"type": "Artboard", "id": 2, "width": 100, "height": 100}),
        json!({"type": "Shape", "id": 3, "parentId": 2}),
    ];
    for i in 0..20_000 {
        let id = 4 + i * 3;
        objects.push(json!({"type": "Animation", "id": id, "duration": 1}));
        objects.push(json!({"type": "KeyedProperty", "id": id + 1, "parentId": id, "objectId": 3, "property": "x"}));
        objects.push(
            json!({"type": "Keyframe", "id": id + 2, "parentId": id + 1, "time": 0, "value": 1}),
        );
    }
    let file = json!({"format": "vbie", "version": {"major": 1, "minor": 0}, "minRuntime": {"major": 1, "minor": 0}, "objects": objects});
    let mut e = Editor::open(file.to_string().as_bytes()).unwrap();
    let start = std::time::Instant::now();
    apply(&mut e, json!([{"op": "deleteArtboard", "id": 2}])).unwrap();
    assert_eq!(e.document().objects.len(), 1);
    assert!(e.undo().unwrap());
    assert_eq!(e.document().objects.len(), 60_003);
    let took = start.elapsed();
    println!("delete and undo: {took:?}");
    assert!(took.as_secs() < 10, "{took:?}");
}
