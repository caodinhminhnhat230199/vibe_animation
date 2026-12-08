//! Shapes, strokes and gradients: geometry concatenation, paint order, gradient normalization.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_runtime::{File, Fit, Instance, Viewport};

fn doc(objects: &str) -> String {
    format!(r#"{{"format":"vbie","version":{{"major":1,"minor":0}},"objects":[{objects}]}}"#)
}

fn frame(json: &str) -> String {
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let (width, height) = file.artboard_size(0).unwrap();
    let mut inst = Instance::new(file, None, None).unwrap();
    let mut enc = Encoder::new();
    let view = Viewport {
        width,
        height,
        fit: Fit::Contain,
    };
    inst.draw(view, &mut enc);
    debug_dump(&decode(enc.as_bytes()).unwrap())
}

/// Lines of the frame that start with `prefix`.
fn lines(text: &str, prefix: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with(prefix))
        .map(str::to_owned)
        .collect()
}

const BOARD: &str = r#"{"type":"Artboard","id":1,"name":"A","width":100,"height":100}"#;
const SHAPE: &str = r#"{"type":"Shape","id":2,"parentId":1}"#;
const RECT: &str = r#"{"type":"Rect","id":3,"parentId":2,"width":10,"height":10}"#;

/// A frame of one Shape (id 2) with a Rect and `extra` objects (ids from 10).
fn shape_frame(extra: &str) -> String {
    frame(&doc(&format!("{BOARD},{SHAPE},{RECT},{extra}")))
}

const STOPS: &str = r##"
    {"type":"GradientStop","id":20,"parentId":11,"position":1,"color":"#FF0000FF"},
    {"type":"GradientStop","id":21,"parentId":11,"position":-0.5,"color":"#FFFF0000"},
    {"type":"GradientStop","id":22,"parentId":11,"position":0.5,"color":"#FF00FF00"}"##;

/// A Fill (id 10) holding `paint` (id 11) and then `STOPS` when `stops`.
fn fill_with(paint: &str, stops: &str) -> String {
    let fill = r#"{"type":"Fill","id":10,"parentId":2}"#;
    [fill, paint, stops]
        .join(",")
        .trim_end_matches(',')
        .to_owned()
}

const LINEAR: &str = r#"{"type":"LinearGradient","id":11,"parentId":10,"endX":10}"#;

#[test]
fn shape_concatenates_geometry_children() {
    let text = shape_frame(r#"{"type":"Ellipse","id":4,"parentId":2,"width":4,"height":4}"#);
    let defs = lines(&text, "DEFINE_PATH");
    assert_eq!(defs.len(), 1);
    assert!(defs[0].starts_with("DEFINE_PATH 1 "), "{}", defs[0]);
    let verbs: String = defs[0]
        .split(' ')
        .filter(|w| matches!(*w, "M" | "L" | "C" | "Z"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(verbs, "M L L L Z M C C C C Z");
}

#[test]
fn stroke_emits_style_and_paint() {
    let text = shape_frame(
        r##"{"type":"Stroke","id":10,"parentId":2,"thickness":3,"cap":"round","join":"bevel"},
        {"type":"SolidColor","id":11,"parentId":10,"color":"#FF112233"}"##,
    );
    assert_eq!(
        lines(&text, "STROKE"),
        ["STROKE 1 3.000 round bevel 4.000 solid 0xff112233"]
    );
}

#[test]
fn fill_and_stroke_follow_file_order() {
    let text = shape_frame(
        r##"{"type":"Stroke","id":10,"parentId":2},
        {"type":"SolidColor","id":11,"parentId":10,"color":"#FF000000"},
        {"type":"Fill","id":12,"parentId":2},
        {"type":"SolidColor","id":13,"parentId":12,"color":"#FFFFFFFF"}"##,
    );
    let ops = lines(&text, "STROKE")
        .into_iter()
        .chain(lines(&text, "FILL"))
        .count();
    assert_eq!(ops, 2);
    let stroke = text.find("STROKE").unwrap();
    assert!(stroke < text.find("FILL_SOLID").unwrap());
}

#[test]
fn gradient_normalization() {
    let fill = |paint: &str, stops: &str| lines(&shape_frame(&fill_with(paint, stops)), "FILL_");
    assert_eq!(
        fill(LINEAR, STOPS),
        [
            "FILL_LINEAR 1 nonzero 0.000 0.000 10.000 0.000 0.000 0xffff0000 0.500 0xff00ff00 1.000 0xff0000ff"
        ]
    );
    let one = r##"{"type":"GradientStop","id":20,"parentId":11,"position":0,"color":"#FF00FF00"}"##;
    assert_eq!(fill(LINEAR, one), ["FILL_SOLID 1 0xff00ff00 nonzero"]);
    assert!(fill(LINEAR, "").is_empty());
    let degenerate = r#"{"type":"LinearGradient","id":11,"parentId":10,"startX":5,"startY":5,"endX":5,"endY":5}"#;
    assert_eq!(fill(degenerate, STOPS), ["FILL_SOLID 1 0xff0000ff nonzero"]);
    let radial = r#"{"type":"RadialGradient","id":11,"parentId":10}"#;
    assert_eq!(fill(radial, STOPS), ["FILL_SOLID 1 0xff0000ff nonzero"]);
    let stroke = format!(r#"{{"type":"Stroke","id":10,"parentId":2}},{degenerate},{STOPS}"#);
    assert_eq!(
        lines(&shape_frame(&stroke), "STROKE"),
        ["STROKE 1 1.000 butt miter 4.000 solid 0xff0000ff"]
    );
}

#[test]
fn opacity_folds_into_gradient_stops() {
    let json = doc(&format!(
        r##"{BOARD},
        {{"type":"Group","id":5,"parentId":1,"opacity":0.5}},
        {{"type":"Shape","id":2,"parentId":5}},{RECT},
        {{"type":"Fill","id":10,"parentId":2}},{LINEAR},
        {{"type":"GradientStop","id":20,"parentId":11,"position":0,"color":"#FFFF0000"}},
        {{"type":"GradientStop","id":21,"parentId":11,"position":1,"color":"#800000FF"}}"##
    ));
    assert_eq!(
        lines(&frame(&json), "FILL_"),
        ["FILL_LINEAR 1 nonzero 0.000 0.000 10.000 0.000 0.000 0x80ff0000 1.000 0x400000ff"]
    );
}

#[test]
fn zero_thickness_stroke_is_skipped() {
    let json = doc(&format!(
        r##"{BOARD},
        {{"type":"Group","id":5,"parentId":1,"opacity":0.5}},
        {{"type":"Shape","id":2,"parentId":5}},{RECT},
        {{"type":"Stroke","id":10,"parentId":2,"thickness":0}},
        {{"type":"SolidColor","id":11,"parentId":10,"color":"#FF000000"}},
        {{"type":"Fill","id":12,"parentId":2}},
        {{"type":"SolidColor","id":13,"parentId":12,"color":"#FF000000"}}"##
    ));
    let text = frame(&json);
    assert!(lines(&text, "STROKE").is_empty());
    assert_eq!(lines(&text, "LAYER_BEGIN"), ["LAYER_BEGIN 0.500 normal"]);
    assert_eq!(lines(&text, "FILL_SOLID").len(), 1);
}

#[test]
fn paint_last_child_wins() {
    let both = format!(
        r##"{{"type":"Fill","id":10,"parentId":2}},
        {{"type":"SolidColor","id":12,"parentId":10,"color":"#FF000000"}},{LINEAR},{STOPS}"##
    );
    let text = shape_frame(&both);
    assert_eq!(lines(&text, "FILL_").len(), 1);
    assert!(text.contains("FILL_LINEAR"));
}

#[test]
fn polygon_points_below_three_clamp() {
    let json = doc(&format!(
        r#"{BOARD},{SHAPE},{{"type":"Polygon","id":3,"parentId":2,"width":10,"height":10,"points":2}}"#
    ));
    let def = &lines(&frame(&json), "DEFINE_PATH")[0];
    let verbs: Vec<&str> = def
        .split(' ')
        .filter(|w| matches!(*w, "M" | "L" | "C" | "Z"))
        .collect();
    assert_eq!(verbs, ["M", "L", "L", "Z"]);
}
