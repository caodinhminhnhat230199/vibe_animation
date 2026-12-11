//! "A designer builds loading/success" as a machine check (P2c Call 16): the script in
//! `loading-success.commands.json` builds `fixtures/loading-success.vbie{.json,}` with core
//! commands only. Run with `VBIE_UPDATE_GOLDEN=1` to (re)write both fixture files.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::Value;
use std::path::PathBuf;
use vbie_editor_core::{Editor, parse_commands};
use vbie_raster::Pixmap;

/// The `LoadingSuccess` animation the script creates.
const ANIMATION: u32 = 15;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn update() -> bool {
    std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1")
}

/// Applies every batch of the script to a new editor; returns it and the batch count.
fn build() -> (Editor, usize) {
    let script: Vec<Value> =
        serde_json::from_str(include_str!("loading-success.commands.json")).unwrap();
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
fn script_builds_the_loading_success_fixture() {
    let (mut e, batches) = build();
    golden(
        "loading-success.vbie.json",
        vbie_format::write_json(e.document()).as_bytes(),
    );
    golden("loading-success.vbie", &e.export_binary());
    vbie_format::validate(&mut e.document().clone()).unwrap();
    for _ in 0..batches {
        assert_eq!(e.undo(), Ok(true));
    }
    assert_eq!(e.document(), Editor::new().document());
}

#[test]
fn frames_match_the_image_goldens() {
    if update() {
        return; // the image goldens are rewritten after this fixture (fixtures/README.md)
    }
    let (mut e, _) = build();
    for t in [0.0, 0.25, 0.5, 1.0] {
        let stem = format!("t{:04}", (t * 1000.0_f32).round() as u32);
        let png = e.render_frame(Some(ANIMATION), t, 200, 200).unwrap();
        let path = fixtures().join(format!("golden-img/loading-success/{stem}.png"));
        let want = Pixmap::decode_png(&std::fs::read(path).unwrap()).unwrap();
        let got = Pixmap::decode_png(&png).unwrap();
        assert_eq!((got.width(), got.height()), (200, 200), "{stem}");
        assert!(got.data() == want.data(), "{stem} pixels differ");
    }
}
