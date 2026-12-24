#![allow(clippy::unwrap_used, clippy::expect_used)]

use vbie_draw::{Command, decode};
use vbie_editor_core::{
    DIRTY_ASSETS, DIRTY_DRAW, DIRTY_PROPS, DIRTY_TREE, Editor, Query, parse_commands,
};

#[test]
fn metadata_and_slot_patch_avoid_full_rebuilds_and_resends() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures/kitchen-sink.vbie.json");
    let bytes = std::fs::read(path).unwrap();
    let mut e = Editor::open(&bytes).unwrap();
    e.draw(None, 0.0).unwrap();
    let first = decode(e.draw_list()).unwrap();
    assert!(
        first
            .iter()
            .any(|c| matches!(c, Command::DefineImage { .. }))
    );
    assert!(
        first
            .iter()
            .any(|c| matches!(c, Command::DefinePath { .. }))
    );
    e.clear_dirty_mask();

    // Pure metadata edit dirties tree + props only; zero draw/asset dirtying and zero resends.
    e.apply(&parse_commands(r#"[{"op":"set","id":2,"key":"name","value":"Renamed"}]"#).unwrap())
        .unwrap();
    assert_eq!(e.dirty_mask(), DIRTY_TREE | DIRTY_PROPS);
    e.draw(None, 0.0).unwrap();
    let meta_cmds = decode(e.draw_list()).unwrap();
    assert!(
        !meta_cmds
            .iter()
            .any(|c| matches!(c, Command::DefineImage { .. }))
    );
    assert!(
        !meta_cmds
            .iter()
            .any(|c| matches!(c, Command::DefinePath { .. }))
    );
    e.clear_dirty_mask();

    // In-place transform patch updates transform matrix without rebuilding File or resending assets/paths.
    e.apply(&parse_commands(r#"[{"op":"set","id":2,"key":"x","value":155.0}]"#).unwrap())
        .unwrap();
    assert_eq!(e.dirty_mask(), DIRTY_PROPS | DIRTY_DRAW);
    e.draw(None, 0.0).unwrap();
    let patch_cmds = decode(e.draw_list()).unwrap();
    assert!(
        !patch_cmds
            .iter()
            .any(|c| matches!(c, Command::DefineImage { .. }))
    );
    assert!(
        !patch_cmds
            .iter()
            .any(|c| matches!(c, Command::DefinePath { .. }))
    );

    // Render frame & bounds query after in-place slot patch MUST see the updated coordinate (no stale File).
    let bounds = e
        .query(&Query::Bounds {
            ids: vec![2],
            animation: None,
            time: 0.0,
        })
        .unwrap();
    assert!((bounds["aabb"][0].as_f64().unwrap() - (-41.0)).abs() < 1.0);
    let png_before_color = e.render_frame(None, 0.0, 64, 64).unwrap();
    assert!(png_before_color.starts_with(b"\x89PNG"));

    // Color slot patch works in-place too (`id: 15` is a SolidColor under Shape 12, opacity 0.9).
    e.apply(
        &parse_commands(r##"[{"op":"set","id":15,"key":"color","value":"#FF112233"}]"##).unwrap(),
    )
    .unwrap();
    e.draw(None, 0.0).unwrap();
    let color_cmds = decode(e.draw_list()).unwrap();
    assert!(color_cmds.iter().any(|c| matches!(
        c,
        Command::FillSolid { argb, .. } if (*argb & 0x00FF_FFFF) == 0x0011_2233
    )));
    let png_after_color = e.render_frame(None, 0.0, 64, 64).unwrap();
    assert_ne!(png_before_color, png_after_color);
    assert!(
        !color_cmds
            .iter()
            .any(|c| matches!(c, Command::DefineImage { .. }))
    );

    // invalidate_draw sets DIRTY_DRAW and forces full resend on next draw.
    e.clear_dirty_mask();
    e.invalidate_draw();
    assert_ne!(e.dirty_mask() & DIRTY_DRAW, 0);
    e.draw(None, 0.0).unwrap();
    let full_cmds = decode(e.draw_list()).unwrap();
    assert!(
        full_cmds
            .iter()
            .any(|c| matches!(c, Command::DefineImage { .. }))
    );
    assert!(
        full_cmds
            .iter()
            .any(|c| matches!(c, Command::DefinePath { .. }))
    );
    assert_ne!(DIRTY_ASSETS, 0);
}

#[test]
fn large_300_node_drag_stays_incremental() {
    let mut e = Editor::new();
    let mut batch = Vec::new();
    for i in 0..300 {
        let x = (i % 20) as f32 * 18.0;
        let y = (i / 20) as f32 * 18.0;
        batch.push(serde_json::json!({
            "op": "addShape",
            "parentId": 1,
            "kind": "rect",
            "rect": [x, y, 12.0, 12.0]
        }));
    }
    let created = e
        .apply(&parse_commands(&serde_json::Value::Array(batch).to_string()).unwrap())
        .unwrap();
    assert_eq!(created.len(), 300);
    e.draw(None, 0.0).unwrap();
    assert!(
        decode(e.draw_list())
            .unwrap()
            .iter()
            .any(|c| matches!(c, Command::DefinePath { .. }))
    );

    e.begin().unwrap();
    for step in 1..=20 {
        e.apply(
            &parse_commands(&format!(
                r#"[{{"op":"set","id":{},"key":"x","value":{}}}]"#,
                created[0],
                step as f32 * 5.0
            ))
            .unwrap(),
        )
        .unwrap();
        e.draw(None, 0.0).unwrap();
        let frame = decode(e.draw_list()).unwrap();
        assert!(
            !frame
                .iter()
                .any(|c| matches!(c, Command::DefinePath { .. })),
            "drag step {step} unexpectedly redefined paths"
        );
    }
    e.commit().unwrap();
}

#[test]
fn deleting_shapes_emits_free_path_on_next_draw() {
    let mut e = Editor::new();
    let created = e
        .apply(
            &parse_commands(
                r#"[
                    {"op":"addShape","parentId":1,"kind":"rect","rect":[10,10,20,20]},
                    {"op":"addShape","parentId":1,"kind":"rect","rect":[40,10,20,20]}
                ]"#,
            )
            .unwrap(),
        )
        .unwrap();
    e.draw(None, 0.0).unwrap();

    e.apply(&parse_commands(&format!(r#"[{{"op":"delete","id":{}}}]"#, created[1])).unwrap())
        .unwrap();
    e.draw(None, 0.0).unwrap();
    let cmds = decode(e.draw_list()).unwrap();
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::FreePath { id: 2 }))
    );
}

#[test]
fn seeking_after_live_edit_keeps_new_base_slots() {
    let mut editor = Editor::new();
    let ids = editor
        .apply(
            &parse_commands(
                r#"[
        {"op":"addShape","parentId":1,"kind":"rect","rect":[0,0,20,20]},
        {"op":"addAnimation","name":"Unkeyed","duration":1}
    ]"#,
            )
            .unwrap(),
        )
        .unwrap();
    let [shape, animation] = ids.as_slice() else {
        panic!("expected shape and animation")
    };
    editor.draw(None, 0.0).unwrap();
    editor
        .apply(
            &parse_commands(&format!(
                r#"[{{"op":"set","id":{shape},"key":"x","value":100}}]"#
            ))
            .unwrap(),
        )
        .unwrap();
    editor.draw(None, 0.0).unwrap();

    for animation in [Some(*animation), None] {
        let bounds = editor
            .query(&Query::Bounds {
                ids: vec![*shape],
                animation,
                time: 0.5,
            })
            .unwrap();
        assert_eq!(bounds["aabb"][0].as_f64(), Some(90.0));
    }
}

#[test]
fn undo_before_draw_does_not_free_live_paths() {
    let mut editor = Editor::new();
    let ids = editor
        .apply(
            &parse_commands(
                r#"[
        {"op":"addShape","parentId":1,"kind":"rect","rect":[0,0,20,20]},
        {"op":"addShape","parentId":1,"kind":"rect","rect":[30,30,20,20]}
    ]"#,
            )
            .unwrap(),
        )
        .unwrap();
    editor.draw(None, 0.0).unwrap();
    editor
        .apply(&parse_commands(&format!(r#"[{{"op":"delete","id":{}}}]"#, ids[1])).unwrap())
        .unwrap();
    editor
        .query(&Query::Bounds {
            ids: vec![ids[0]],
            animation: None,
            time: 0.0,
        })
        .unwrap();
    assert!(editor.undo().unwrap());
    editor.draw(None, 0.0).unwrap();
    let draw = decode(editor.draw_list()).unwrap();
    assert!(
        draw.iter()
            .any(|command| matches!(command, Command::DefinePath { id: 2, .. }))
    );
    assert!(
        !draw
            .iter()
            .any(|command| matches!(command, Command::FreePath { id: 2 }))
    );
}

#[test]
fn renaming_a_state_machine_refreshes_playback_lookup() {
    let mut editor = Editor::new();
    let ids = editor
        .apply(&parse_commands(r#"[{"op":"addStateMachine","name":"Before"}]"#).unwrap())
        .unwrap();
    editor.draw(None, 0.0).unwrap();
    editor
        .apply(
            &parse_commands(&format!(
                r#"[{{"op":"set","id":{},"key":"name","value":"After"}}]"#,
                ids[0]
            ))
            .unwrap(),
        )
        .unwrap();
    editor.play_start(ids[0]).unwrap();
}

#[test]
fn reusing_image_wire_ids_sends_changed_bytes() {
    let bytes = include_bytes!("../../../../fixtures/kitchen-sink.vbie.json");
    let mut editor = Editor::open(bytes).unwrap();
    editor.draw(None, 0.0).unwrap();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8DwHwQBEPgD/U6VwW8AAAAASUVORK5CYII=";
    editor.apply(&parse_commands(&format!(r#"[
        {{"op":"create","index":0,"object":{{"type":"ImageAsset","id":999,"props":{{"mime":"png","bytes":"{png}"}}}}}},
        {{"op":"set","id":126,"key":"assetId","value":999}}
    ]"#)).unwrap()).unwrap();
    editor.draw(None, 0.0).unwrap();
    assert!(decode(editor.draw_list()).unwrap().iter().any(
        |command| matches!(command, Command::DefineImage { id: 1, bytes, .. } if bytes.len() == 71)
    ));
}

#[test]
fn rolling_back_a_drag_preview_stays_incremental() {
    let bytes = include_bytes!("../../../../fixtures/kitchen-sink.vbie.json");
    let mut e = Editor::open(bytes).unwrap();
    e.draw(None, 0.0).unwrap();
    let bounds = |e: &mut Editor| {
        e.query(&Query::Bounds {
            ids: vec![2],
            animation: None,
            time: 0.0,
        })
        .unwrap()
    };
    let start = bounds(&mut e);
    e.clear_dirty_mask();

    // What LiveEdit does on every pointer move: roll back, begin, apply, draw.
    e.begin().unwrap();
    for step in 1..=3 {
        if step > 1 {
            e.rollback().unwrap();
            assert_eq!(e.dirty_mask(), DIRTY_PROPS | DIRTY_DRAW);
            e.begin().unwrap();
        }
        let set = format!(r#"[{{"op":"set","id":2,"key":"x","value":{}}}]"#, step * 50);
        e.apply(&parse_commands(&set).unwrap()).unwrap();
        e.draw(None, 0.0).unwrap();
        assert!(
            !decode(e.draw_list())
                .unwrap()
                .iter()
                .any(|c| matches!(c, Command::DefineImage { .. } | Command::DefinePath { .. })),
            "move {step} resent assets or paths"
        );
    }
    e.rollback().unwrap();
    assert_eq!(bounds(&mut e), start);
}

#[test]
fn rolling_back_a_created_image_asset_dirties_assets() {
    let mut e = Editor::new();
    e.clear_dirty_mask();
    e.begin().unwrap();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8DwHwQBEPgD/U6VwW8AAAAASUVORK5CYII=";
    e.apply(&parse_commands(&format!(r#"[{{"op":"create","index":0,"object":{{"type":"ImageAsset","props":{{"mime":"png","bytes":"{png}"}}}}}}]"#)).unwrap()).unwrap();
    e.clear_dirty_mask();
    e.rollback().unwrap();
    assert_eq!(
        e.dirty_mask(),
        DIRTY_TREE | DIRTY_PROPS | DIRTY_DRAW | DIRTY_ASSETS
    );
}
