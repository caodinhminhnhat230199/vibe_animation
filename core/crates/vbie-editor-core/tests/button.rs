//! The P3a button (idle / hover / pressed / success, `press` and `success` events) as a
//! machine check: the script in `button.commands.json` builds `fixtures/button.vbie{.json,}`
//! with core commands only, state machine included. Run with `VBIE_UPDATE_GOLDEN=1` to
//! (re)write both fixture files.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::Value;
use std::path::PathBuf;
use vbie_editor_core::{Editor, parse_commands, parse_query};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn update() -> bool {
    std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1")
}

/// Applies every batch of the script to a new editor; returns it and the batch count.
fn build() -> (Editor, usize) {
    let script: Vec<Value> = serde_json::from_str(include_str!("button.commands.json")).unwrap();
    let mut e = Editor::new();
    for (i, batch) in script.iter().enumerate() {
        let cmds = parse_commands(&batch["commands"].to_string()).unwrap();
        let created: Vec<u32> = serde_json::from_value(batch["created"].clone()).unwrap();
        assert_eq!(e.apply(&cmds), Ok(created), "batch {i}");
    }
    (e, script.len())
}

/// Writes `bytes` to the fixture `name` under `VBIE_UPDATE_GOLDEN=1`, else compares
/// (`.json` as text, so a mismatch prints a diff).
fn golden(name: &str, bytes: &[u8]) {
    let path = fixtures().join(name);
    if update() {
        std::fs::write(&path, bytes).unwrap();
        return;
    }
    let want = std::fs::read(&path).unwrap();
    if name.ends_with(".json") {
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        assert_eq!(text(want), text(bytes.to_vec()), "{name}");
    } else {
        assert!(want == bytes, "{name} differs");
    }
}

#[test]
fn script_builds_the_button_fixture() {
    let (mut e, batches) = build();
    golden(
        "button.vbie.json",
        vbie_format::write_json(e.document()).as_bytes(),
    );
    let binary = e.export_binary();
    golden("button.vbie", &binary);
    // version 1.1, minRuntime 1.0: a 1.0 runtime still opens it (plan Call 1).
    assert_eq!(binary[4..12], [1, 0, 1, 0, 1, 0, 0, 0]);
    vbie_format::validate(&mut e.document().clone()).unwrap();
    for _ in 0..batches {
        assert_eq!(e.undo(), Ok(true));
    }
    assert_eq!(e.document(), Editor::new().document());
}

#[test]
fn editor_queries_survive_interaction_objects() {
    let (mut e, _) = build();
    let list = e
        .query(&parse_query(r#"{"query":"animations"}"#).unwrap())
        .unwrap();
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Idle", "Hover", "Pressed", "Success"]);
    // Keyed properties only: Success's EventKey (child of the Animation) is not listed.
    let keyed: Vec<usize> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["properties"].as_array().unwrap().len())
        .collect();
    assert_eq!(keyed, [4, 4, 4, 5]);
    assert!(!list.to_string().contains("EventKey"));
    e.query(&parse_query(r#"{"query":"summary"}"#).unwrap())
        .unwrap();
}
