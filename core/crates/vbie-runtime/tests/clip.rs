//! Clip paths (relative matrices, skip rules) and images (ids, DEFINE timing, opacity).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_runtime::{File, Fit, Instance, Viewport};

fn doc(objects: &str) -> String {
    format!(r#"{{"format":"vbie","version":{{"major":1,"minor":0}},"objects":[{objects}]}}"#)
}

const BOARD: &str = r#"{"type":"Artboard","id":1,"name":"A","width":100,"height":100}"#;
/// Shape 2 at x 50 with a 20×20 Rect and no paint: a pure clip source.
const SOURCE: &str = r#"{"type":"Shape","id":2,"parentId":1,"x":50},
    {"type":"Rect","id":3,"parentId":2,"width":20,"height":20}"#;
/// Shape 6 under Group 4 with a Fill.
const FILLED: &str = r##"{"type":"Shape","id":6,"parentId":4},
    {"type":"Rect","id":7,"parentId":6,"width":10,"height":10},
    {"type":"Fill","id":8,"parentId":6},
    {"type":"SolidColor","id":9,"parentId":8,"color":"#FF112233"}"##;

const VIEW: Viewport = Viewport {
    width: 100.0,
    height: 100.0,
    fit: Fit::Contain,
};

fn instance(json: &str) -> Instance {
    Instance::new(
        Arc::new(File::from_json(json.as_bytes()).unwrap()),
        None,
        None,
    )
    .unwrap()
}

fn draw(inst: &mut Instance) -> (Vec<u8>, String) {
    let mut enc = Encoder::new();
    inst.draw(VIEW, &mut enc);
    let text = debug_dump(&decode(enc.as_bytes()).unwrap());
    (enc.as_bytes().to_vec(), text)
}

fn frame(json: &str, t: f32) -> String {
    let mut inst = instance(json);
    inst.advance(t);
    draw(&mut inst).1
}

fn after_fit(text: &str) -> Vec<&str> {
    text.lines()
        .skip_while(|l| !l.starts_with("TRANSFORM"))
        .skip(1)
        .collect()
}

fn lines(text: &str, prefix: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with(prefix))
        .map(str::to_owned)
        .collect()
}

/// Group 4 at x 10 clipped by `SOURCE`, holding `FILLED`.
fn clipped_group(extra: &str) -> String {
    doc(&format!(
        r#"{BOARD}, {SOURCE},
        {{"type":"Group","id":4,"parentId":1,"x":10}},
        {{"type":"ClipPath","id":5,"parentId":4,"sourceId":2}},
        {FILLED}{extra}"#
    ))
}

#[test]
fn clip_path_uses_relative_matrix() {
    let text = frame(&clipped_group(""), 0.0);
    let l = after_fit(&text);
    assert_eq!(
        l[..3],
        [
            "SAVE",
            "TRANSFORM 1.000 0.000 0.000 1.000 50.000 0.000",
            "RESTORE"
        ]
    );
    assert_eq!(l[3], "SAVE");
    assert_eq!(l[4], "TRANSFORM 1.000 0.000 0.000 1.000 10.000 0.000");
    assert_eq!(
        l[5],
        "CLIP_PATH 1 nonzero 1.000 0.000 0.000 1.000 40.000 0.000"
    );
    assert_eq!(l[6], "SAVE", "{text}");
    assert!(lines(&text, "FILL_SOLID").len() == 1 && lines(&text, "FILL").len() == 1);
}

#[test]
fn clip_matrix_is_inverse_world_times_source() {
    // W = T(10)·S(0.5, 1), S = T(50): W⁻¹·S has tx 80; the reversed S·W⁻¹ would give 30.
    let json = clipped_group("").replace(
        r#""id":4,"parentId":1,"x":10"#,
        r#""id":4,"parentId":1,"x":10,"scaleX":0.5"#,
    );
    assert_eq!(
        lines(&frame(&json, 0.0), "CLIP_PATH"),
        ["CLIP_PATH 1 nonzero 2.000 0.000 0.000 1.000 80.000 0.000"]
    );
}

#[test]
fn inexpressible_artboard_clip_draws_definitions_only() {
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Shape","id":2,"parentId":1}},
        {{"type":"PointsPath","id":3,"parentId":2}},
        {{"type":"ClipPath","id":5,"parentId":1,"sourceId":2}},
        {{"type":"Group","id":4,"parentId":1}},
        {FILLED}"#
    ));
    let mut inst = instance(&json);
    let first = draw(&mut inst).1;
    assert_eq!(
        first,
        "DEFINE_PATH 2 M -5.000 -5.000 L 5.000 -5.000 L 5.000 5.000 L -5.000 5.000 Z\n"
    );
    assert_eq!(draw(&mut inst).1, "");
}

#[test]
fn artboard_clip_follows_fit() {
    let json = doc(&format!(
        r#"{BOARD}, {SOURCE}, {{"type":"ClipPath","id":5,"parentId":1,"sourceId":2}}"#
    ));
    let text = frame(&json, 0.0);
    let l: Vec<_> = text
        .lines()
        .skip_while(|l| !l.starts_with("SAVE"))
        .collect();
    assert!(l[1].starts_with("TRANSFORM"), "{text}");
    assert_eq!(
        l[2],
        "CLIP_PATH 1 nonzero 1.000 0.000 0.000 1.000 50.000 0.000"
    );
}

#[test]
fn shape_can_clip_itself() {
    let json = doc(&format!(
        r#"{BOARD}, {shape},
        {{"type":"ClipPath","id":5,"parentId":6,"sourceId":6}}"#,
        shape = FILLED.replace(r#""id":6,"parentId":4"#, r#""id":6,"parentId":1,"x":5"#)
    ));
    let text = frame(&json, 0.0);
    assert!(
        text.contains("CLIP_PATH 1 nonzero 1.000 0.000 0.000 1.000 0.000 0.000\n"),
        "{text}"
    );
}

fn keyed(object: u32, property: &str, frames: &str) -> String {
    format!(
        r#",{{"type":"Animation","id":20,"name":"A","duration":1,"loop":"oneShot"}},
        {{"type":"KeyedProperty","id":21,"parentId":20,"objectId":{object},"property":"{property}"}},
        {frames}"#
    )
}

#[test]
fn clip_with_singular_world_skips_subtree() {
    let frames = r#"{"type":"Keyframe","id":22,"parentId":21,"time":0,"value":1},
        {"type":"Keyframe","id":23,"parentId":21,"time":1,"value":0}"#;
    let json = clipped_group(&keyed(4, "scaleX", frames));
    let g = after_fit(&frame(&json, 0.0))[3..].join("\n");
    assert!(g.contains("CLIP_PATH"));
    for t in [0.0, 0.5, 1.0] {
        let mut inst = instance(&json);
        inst.advance(t);
        let (bytes, text) = draw(&mut inst);
        let floats = decode(&bytes).unwrap();
        assert!(
            !format!("{floats:?}").contains("NaN") && !text.contains("inf"),
            "{text}"
        );
        if t == 1.0 {
            // the paint-less source (SAVE, TRANSFORM, RESTORE) and the fit RESTORE
            assert_eq!(after_fit(&text).len(), 4, "{text}");
            assert!(!text.contains("CLIP_PATH"));
        }
    }
}

#[test]
fn clip_to_empty_source_skips_subtree() {
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Shape","id":2,"parentId":1}},
        {{"type":"PointsPath","id":3,"parentId":2}},
        {{"type":"Vertex","id":10,"parentId":3}},
        {{"type":"Group","id":4,"parentId":1}},
        {{"type":"ClipPath","id":5,"parentId":4,"sourceId":2}},
        {FILLED}"#
    ));
    let text = frame(&json, 0.0);
    assert!(
        !text.contains("FILL_SOLID") && !text.contains("CLIP_PATH"),
        "{text}"
    );
}

#[test]
fn clip_source_in_other_artboard_is_ignored() {
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Group","id":4,"parentId":1}},
        {{"type":"ClipPath","id":5,"parentId":4,"sourceId":50}},
        {FILLED},
        {{"type":"Artboard","id":40,"name":"B","width":10,"height":10}},
        {{"type":"Shape","id":50,"parentId":40}},
        {{"type":"Rect","id":51,"parentId":50,"width":4,"height":4}}"#
    ));
    let text = frame(&json, 0.0);
    assert!(text.contains("FILL_SOLID"), "{text}");
    assert!(!text.contains("CLIP_PATH"), "{text}");
}

#[test]
fn multiple_clips_intersect() {
    let json = doc(&format!(
        r#"{BOARD}, {SOURCE},
        {{"type":"Group","id":4,"parentId":1,"x":10}},
        {{"type":"ClipPath","id":5,"parentId":4,"sourceId":2}},
        {{"type":"ClipPath","id":15,"parentId":4,"sourceId":2,"fillRule":"evenodd"}},
        {FILLED}"#
    ));
    let text = frame(&json, 0.0);
    let clips = lines(&text, "CLIP_PATH");
    assert_eq!(
        clips,
        [
            "CLIP_PATH 1 nonzero 1.000 0.000 0.000 1.000 40.000 0.000",
            "CLIP_PATH 1 evenodd 1.000 0.000 0.000 1.000 40.000 0.000"
        ]
    );
}

/// A 1 × 1 PNG header (signature and IHDR, 33 bytes).
const IMG: &str = r#"{"type":"ImageAsset","id":30,"bytes":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAAAAAA","mime":"png"}"#;

fn image_doc(parent_opacity: f32) -> String {
    doc(&format!(
        r#"{BOARD}, {IMG},
        {{"type":"Group","id":2,"parentId":1,"opacity":{parent_opacity}}},
        {{"type":"Image","id":3,"parentId":2,"assetId":30,"width":40,"height":20,"opacity":0.5}}"#
    ))
}

#[test]
fn image_defined_once_and_drawn() {
    let mut inst = instance(&image_doc(0.5));
    let (_, first) = draw(&mut inst);
    assert_eq!(lines(&first, "DEFINE_IMAGE"), ["DEFINE_IMAGE 1 png 33"]);
    assert_eq!(
        lines(&first, "IMAGE"),
        ["IMAGE 1 -20.000 -10.000 40.000 20.000 0.250"]
    );
    assert!(
        draw(&mut inst)
            .1
            .lines()
            .all(|l| !l.starts_with("DEFINE_IMAGE"))
    );
    inst.invalidate_paths();
    assert_eq!(lines(&draw(&mut inst).1, "DEFINE_IMAGE").len(), 1);
}

#[test]
fn image_ids_follow_asset_file_order() {
    let json = doc(&format!(
        r#"{BOARD}, {IMG},
        {{"type":"ImageAsset","id":31,"bytes":"/9j/wAALCAABAAEBAREA/9k=","mime":"jpeg"}},
        {{"type":"Image","id":3,"parentId":1,"assetId":31,"width":4,"height":4}}"#
    ));
    let text = frame(&json, 0.0);
    assert_eq!(lines(&text, "DEFINE_IMAGE"), ["DEFINE_IMAGE 2 jpeg 17"]);
    assert_eq!(
        lines(&text, "IMAGE"),
        ["IMAGE 2 -2.000 -2.000 4.000 4.000 1.000"]
    );
}

#[test]
fn image_with_other_drawable_layers() {
    let json = doc(&format!(
        r#"{BOARD}, {IMG},
        {{"type":"Group","id":4,"parentId":1,"opacity":0.5}},
        {{"type":"Image","id":3,"parentId":4,"assetId":30,"width":4,"height":4}},
        {FILLED}"#
    ));
    let text = frame(&json, 0.0);
    assert!(text.contains("LAYER_BEGIN 0.500 normal\n"), "{text}");
    assert_eq!(
        lines(&text, "IMAGE"),
        ["IMAGE 1 -2.000 -2.000 4.000 4.000 1.000"]
    );
}

#[test]
fn clip_with_non_finite_composed_matrix_skips_subtree() {
    // W⁻¹·S is finite (scale 1e38), but the platform composes it with the fit (×10).
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Shape","id":2,"parentId":1,"scaleX":1e38,"scaleY":1e38}},
        {{"type":"Rect","id":3,"parentId":2,"width":20,"height":20}},
        {{"type":"Group","id":4,"parentId":1}},
        {{"type":"ClipPath","id":5,"parentId":4,"sourceId":2}},
        {FILLED}"#
    ));
    let view = Viewport {
        width: 1000.0,
        height: 1000.0,
        fit: Fit::Contain,
    };
    let mut enc = Encoder::new();
    instance(&json).draw(view, &mut enc);
    let text = debug_dump(&decode(enc.as_bytes()).unwrap());
    assert!(lines(&text, "CLIP_PATH").is_empty(), "{text}");
    assert!(lines(&text, "FILL_SOLID").is_empty(), "{text}");
}
