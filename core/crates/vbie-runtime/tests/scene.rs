//! Scene graph behavior: nested groups, opacity fold vs layer, blend layers, slots.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_runtime::{File, Fit, Instance, Viewport};

/// A v1 document holding `objects` (comma-separated JSON objects).
fn doc(objects: &str) -> String {
    format!(r#"{{"format":"vbie","version":{{"major":1,"minor":0}},"objects":[{objects}]}}"#)
}

/// Debug text of the first draw of a fresh instance advanced by `t`; view = artboard size.
fn frame(json: &str, t: f32) -> String {
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let (width, height) = file.artboard_size(0).unwrap();
    let mut inst = Instance::new(file, None, None).unwrap();
    inst.advance(t);
    let mut enc = Encoder::new();
    let view = Viewport {
        width,
        height,
        fit: Fit::Contain,
    };
    inst.draw(view, &mut enc);
    debug_dump(&decode(enc.as_bytes()).unwrap())
}

/// Lines after the fit `TRANSFORM` (the first one).
fn after_fit(text: &str) -> Vec<&str> {
    text.lines()
        .skip_while(|l| !l.starts_with("TRANSFORM"))
        .skip(1)
        .collect()
}

const BOARD: &str = r#"{"type":"Artboard","id":1,"name":"A","width":100,"height":100}"#;

/// Shape `id` under `parent` with a 10×10 Rect and one Fill of `color` (ids id..id+3).
fn filled_shape(id: u32, parent: u32, color: &str, extra: &str) -> String {
    format!(
        r#"{{"type":"Shape","id":{id},"parentId":{parent}{extra}}},
        {{"type":"Rect","id":{r},"parentId":{id},"width":10,"height":10}},
        {{"type":"Fill","id":{f},"parentId":{id}}},
        {{"type":"SolidColor","id":{c},"parentId":{f},"color":"{color}"}}"#,
        r = id + 1,
        f = id + 2,
        c = id + 3,
    )
}

#[test]
fn nested_groups_concat_transforms() {
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Group","id":2,"parentId":1,"x":10}},
        {{"type":"Group","id":3,"parentId":2,"y":20}},
        {}"#,
        filled_shape(4, 3, "#FF112233", "")
    ));
    assert_eq!(
        after_fit(&frame(&json, 0.0)),
        [
            "SAVE",
            "TRANSFORM 1.000 0.000 0.000 1.000 10.000 0.000",
            "SAVE",
            "TRANSFORM 1.000 0.000 0.000 1.000 0.000 20.000",
            "SAVE",
            "TRANSFORM 1.000 0.000 0.000 1.000 0.000 0.000",
            "FILL_SOLID 1 0xff112233 nonzero",
            "RESTORE",
            "RESTORE",
            "RESTORE",
            "RESTORE",
        ]
    );
}

#[test]
fn single_drawable_opacity_folds() {
    let json = doc(&format!(
        r#"{BOARD}, {{"type":"Group","id":2,"parentId":1,"opacity":0.5}}, {}"#,
        filled_shape(3, 2, "#FF3B5BDB", "")
    ));
    let text = frame(&json, 0.0);
    assert!(text.contains("FILL_SOLID 1 0x803b5bdb nonzero\n"), "{text}");
    assert!(!text.contains("LAYER_BEGIN"), "{text}");
}

#[test]
fn multi_drawable_opacity_layers() {
    let json = doc(&format!(
        r#"{BOARD}, {{"type":"Group","id":2,"parentId":1,"opacity":0.5}}, {}, {}"#,
        filled_shape(3, 2, "#FF3B5BDB", ""),
        filled_shape(7, 2, "#FF112233", "")
    ));
    let text = frame(&json, 0.0);
    let lines = after_fit(&text);
    assert_eq!(lines[2], "LAYER_BEGIN 0.500 normal", "{text}");
    assert!(text.contains("FILL_SOLID 1 0xff3b5bdb nonzero\n"), "{text}");
    assert!(text.contains("FILL_SOLID 2 0xff112233 nonzero\n"), "{text}");
    assert_eq!(
        lines[lines.len() - 3..],
        ["LAYER_END", "RESTORE", "RESTORE"]
    );
}

#[test]
fn blend_mode_opens_layer() {
    let shape = filled_shape(
        2,
        1,
        "#FF3B5BDB",
        r#","blendMode":"multiply","opacity":0.5"#,
    );
    let text = frame(&doc(&format!("{BOARD}, {shape}")), 0.0);
    assert!(text.contains("LAYER_BEGIN 0.500 multiply\n"), "{text}");
    assert!(text.contains("FILL_SOLID 1 0xff3b5bdb nonzero\n"), "{text}");
}

#[test]
fn nested_fold_multiplies() {
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Group","id":2,"parentId":1,"opacity":0.5}},
        {{"type":"Group","id":3,"parentId":2,"opacity":0.5}},
        {}"#,
        filled_shape(4, 3, "#FF000000", "")
    ));
    let text = frame(&json, 0.0);
    assert!(text.contains("FILL_SOLID 1 0x40000000 nonzero\n"), "{text}");
}

#[test]
fn zero_opacity_skips_subtree() {
    let json = doc(&format!(
        r#"{BOARD}, {{"type":"Group","id":2,"parentId":1,"opacity":0}}, {}"#,
        filled_shape(3, 2, "#FF3B5BDB", "")
    ));
    let text = frame(&json, 0.0);
    assert_eq!(after_fit(&text), ["RESTORE"], "{text}");
    assert!(text.starts_with("DEFINE_PATH 1 "), "{text}");
}

/// Animation 10 (1 s, oneShot) with one KeyedProperty 11 on `object`.`property`.
fn keyed(object: u32, property: &str, frames: &str) -> String {
    format!(
        r#"{{"type":"Animation","id":10,"name":"A","duration":1,"loop":"oneShot"}},
        {{"type":"KeyedProperty","id":11,"parentId":10,"objectId":{object},"property":"{property}"}},
        {frames}"#
    )
}

#[test]
fn opacity_is_animatable() {
    let frames = r#"{"type":"Keyframe","id":12,"parentId":11,"time":0,"value":0},
        {"type":"Keyframe","id":13,"parentId":11,"time":1,"value":1}"#;
    let json = doc(&format!(
        r#"{BOARD}, {{"type":"Group","id":2,"parentId":1}}, {}, {}"#,
        filled_shape(3, 2, "#FF3B5BDB", ""),
        keyed(2, "opacity", frames)
    ));
    let text = frame(&json, 0.5);
    assert!(text.contains("FILL_SOLID 1 0x803b5bdb nonzero\n"), "{text}");
}

#[test]
fn color_keyframes_animate_fill() {
    let frames = r##"{"type":"KeyframeColor","id":12,"parentId":11,"time":0,"colorValue":"#FF000000"},
        {"type":"KeyframeColor","id":13,"parentId":11,"time":1,"colorValue":"#FFFFFFFF"}"##;
    let json = doc(&format!(
        "{BOARD}, {}, {}",
        filled_shape(2, 1, "#FF3B5BDB", ""),
        keyed(5, "color", frames)
    ));
    let text = frame(&json, 0.5);
    assert!(text.contains("FILL_SOLID 1 0xff808080 nonzero\n"), "{text}");
}

#[test]
fn mismatched_key_kind_is_ignored() {
    let frames = r#"{"type":"Keyframe","id":12,"parentId":11,"time":0,"value":0},
        {"type":"Keyframe","id":13,"parentId":11,"time":1,"value":1}"#;
    let shape = filled_shape(2, 1, "#FF3B5BDB", "");
    let plain = doc(&format!("{BOARD}, {shape}"));
    let keyed = doc(&format!("{BOARD}, {shape}, {}", keyed(5, "color", frames)));
    assert_eq!(frame(&keyed, 0.5), frame(&plain, 0.5));
}

#[test]
fn path_ids_are_one_per_shape_in_tree_order() {
    let json = br##"{"format":"vbie","version":{"major":0,"minor":1},"objects":[
        {"type":"Artboard","id":1,"name":"A","width":10,"height":10},
        {"type":"Shape","id":2,"parentId":1,"name":"S","x":0,"y":0},
        {"type":"Shape","id":3,"parentId":1,"name":"T","x":0,"y":0},
        {"type":"Rect","id":4,"parentId":2,"width":4,"height":4},
        {"type":"Rect","id":5,"parentId":3,"width":4,"height":4},
        {"type":"Rect","id":6,"parentId":2,"width":4,"height":4},
        {"type":"Artboard","id":7,"name":"B","width":10,"height":10},
        {"type":"Shape","id":8,"parentId":7,"name":"U","x":0,"y":0},
        {"type":"Rect","id":9,"parentId":8,"width":4,"height":4}]}"##;
    let json = std::str::from_utf8(json).unwrap();
    let text = frame(json, 0.0);
    let ids: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("DEFINE_PATH "))
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert_eq!(ids, ["1", "2"]);
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let mut b = Instance::new(file, Some("B"), None).unwrap();
    let mut enc = Encoder::new();
    let view = Viewport {
        width: 10.0,
        height: 10.0,
        fit: Fit::Contain,
    };
    b.draw(view, &mut enc);
    assert!(matches!(
        decode(enc.as_bytes()).unwrap()[0],
        vbie_draw::Command::DefinePath { id: 1, .. }
    ));
}

#[test]
fn deep_nesting_is_bounded() {
    let mut objects = BOARD.to_owned();
    for id in 2..2002u32 {
        objects += &format!(r#", {{"type":"Group","id":{id},"parentId":{}}}"#, id - 1);
    }
    let text = frame(&doc(&objects), 0.0);
    let saves = text.lines().filter(|l| *l == "SAVE").count();
    assert!(saves > 1 && saves < 1000, "{saves}");
}

#[test]
fn draw_enums_match_registry() {
    for v in 0..=u8::MAX {
        let w = u32::from(v);
        assert_eq!(
            vbie_schema::BlendMode::from_u32(w).map(|e| e as u8),
            vbie_draw::BlendMode::from_u8(v).map(|e| e as u8)
        );
        assert_eq!(
            vbie_schema::StrokeCap::from_u32(w).map(|e| e as u8),
            vbie_draw::StrokeCap::from_u8(v).map(|e| e as u8)
        );
        assert_eq!(
            vbie_schema::StrokeJoin::from_u32(w).map(|e| e as u8),
            vbie_draw::StrokeJoin::from_u8(v).map(|e| e as u8)
        );
        assert_eq!(
            vbie_schema::ImageMime::from_u32(w).map(|e| e as u8),
            vbie_draw::ImageMime::from_u8(v).map(|e| e as u8)
        );
        assert_eq!(
            vbie_schema::FillRule::from_u32(w).map(|e| e as u8),
            vbie_draw::FillRule::from_u8(v).map(|e| e as u8)
        );
    }
}

#[test]
fn non_finite_local_matrix_skips_subtree() {
    let json = doc(&format!(
        r#"{BOARD},
        {{"type":"Group","id":2,"parentId":1,"scaleX":3e38,"originX":10}},
        {}, {}"#,
        filled_shape(3, 2, "#FF3B5BDB", ""),
        filled_shape(7, 1, "#FF112233", "")
    ));
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let mut inst = Instance::new(file, None, None).unwrap();
    let mut enc = Encoder::new();
    let view = Viewport {
        width: 100.0,
        height: 100.0,
        fit: Fit::Contain,
    };
    inst.draw(view, &mut enc);
    let cmds = decode(enc.as_bytes()).unwrap();
    for c in &cmds {
        if let vbie_draw::Command::Transform(m) = c {
            assert!(m.0.iter().all(|v| v.is_finite()), "{m:?}");
        }
    }
    let text = debug_dump(&cmds);
    assert!(!text.contains("FILL_SOLID 1 "), "{text}");
    assert!(text.contains("FILL_SOLID 2 0xff112233 nonzero\n"), "{text}");
}

#[test]
fn many_artboards_and_keyed_properties_load() {
    let n = 2000u32;
    let mut objects = String::new();
    for i in 0..n {
        let (b, s) = (1 + 2 * i, 2 + 2 * i);
        objects += &format!(
            r#"{{"type":"Artboard","id":{b},"name":"A{i}","width":10,"height":10}},
            {{"type":"Shape","id":{s},"parentId":{b}}},"#
        );
    }
    objects += r#"{"type":"Animation","id":100000,"name":"M","duration":1,"loop":"oneShot"}"#;
    for i in 0..n {
        objects += &format!(
            r#",{{"type":"KeyedProperty","id":{},"parentId":100000,"objectId":{},"property":"x"}}"#,
            100_001 + i,
            2 + 2 * (n - 1 - i)
        );
    }
    let file = File::from_json(doc(&objects).as_bytes()).unwrap();
    assert_eq!(file.artboard_names().len(), n as usize);
    // The animation belongs to the artboard of its first resolved key: the last one.
    let last = Arc::new(file);
    let mut inst = Instance::new(last.clone(), Some(&format!("A{}", n - 1)), None).unwrap();
    assert!(inst.advance(0.5));
    let mut first = Instance::new(last, None, None).unwrap();
    assert!(!first.advance(0.5));
}

#[test]
fn non_finite_composed_transform_skips_subtree() {
    // Each scale is finite, so each TRANSFORM is; their product is not.
    let json = doc(&format!(
        r##"{BOARD},
        {{"type":"Group","id":2,"parentId":1,"scaleX":1e30,"scaleY":1e30}},
        {{"type":"Group","id":3,"parentId":2,"scaleX":1e30,"scaleY":1e30}},
        {},
        {}"##,
        filled_shape(4, 3, "#FF000000", ""),
        filled_shape(10, 2, "#FF00FF00", "")
    ));
    let text = frame(&json, 0.0);
    let with = |p: &str| text.lines().filter(|l| l.starts_with(p)).count();
    assert!(text.contains("FILL_SOLID 2 0xff00ff00 nonzero"), "{text}");
    assert_eq!(with("FILL_SOLID"), 1, "{text}");
    assert_eq!(with("TRANSFORM"), 3, "{text}"); // fit, Group 2, Shape 10
}

#[test]
fn alpha_mask_wraps_following_siblings_and_hides_source() {
    let json = doc(&format!(
        r##"{BOARD},
        {},
        {},
        {{"type":"Group","id":20,"parentId":1}},
        {}"##,
        filled_shape(
            2,
            1,
            "#FFFFFFFF",
            r#","maskMode":"alpha","blendMode":"multiply""#
        ),
        filled_shape(10, 1, "#FFFF0000", ""),
        filled_shape(21, 20, "#FF00FF00", ""),
    ));
    let text = frame(&json, 0.0);
    let lines = after_fit(&text);
    assert_eq!(lines[0], "MASK_BEGIN alpha", "{lines:?}");
    let mc = lines.iter().position(|&l| l == "MASK_CONTENT").unwrap();
    let me = lines.iter().position(|&l| l == "MASK_END").unwrap();
    assert!(0 < mc && mc < me && me == lines.len() - 2, "{lines:?}");
    // Mask shape does not carry its Shape.blend into the mask layer.
    assert!(
        !lines[..mc].iter().any(|l| l.starts_with("LAYER_BEGIN")),
        "{lines:?}"
    );
    assert!(
        lines[..mc].contains(&"FILL_SOLID 1 0xffffffff nonzero"),
        "{lines:?}"
    );
    assert!(
        lines[mc..me].contains(&"FILL_SOLID 2 0xffff0000 nonzero"),
        "{lines:?}"
    );
    assert!(
        lines[mc..me].contains(&"FILL_SOLID 3 0xff00ff00 nonzero"),
        "{lines:?}"
    );
    assert_eq!(lines.iter().filter(|l| l.starts_with("MASK_")).count(), 3);
}

#[test]
fn second_mask_starts_new_scope() {
    let json = doc(&format!(
        r##"{BOARD},{},{},{},{}"##,
        filled_shape(2, 1, "#FFFFFFFF", r#","maskMode":"alpha""#),
        filled_shape(10, 1, "#FFFF0000", ""),
        filled_shape(
            20,
            1,
            "#FFFFFFFF",
            r#","maskMode":"luminance","invert":true"#
        ),
        filled_shape(30, 1, "#FF0000FF", ""),
    ));
    let text = frame(&json, 0.0);
    let lines = after_fit(&text);
    let ops: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.starts_with("MASK_"))
        .collect();
    assert_eq!(
        ops,
        [
            "MASK_BEGIN alpha",
            "MASK_CONTENT",
            "MASK_END",
            "MASK_BEGIN luminance-inverted",
            "MASK_CONTENT",
            "MASK_END",
        ]
    );
}

#[test]
fn trailing_mask_with_no_targets_emits_nothing() {
    let json = doc(&format!(
        r##"{BOARD},{},{}"##,
        filled_shape(2, 1, "#FFFF0000", ""),
        filled_shape(10, 1, "#FFFFFFFF", r#","maskMode":"alpha""#),
    ));
    let text = frame(&json, 0.0);
    assert!(!text.contains("MASK_"), "{text}");
    assert!(text.contains("FILL_SOLID 1 0xffff0000 nonzero"), "{text}");
    assert!(!text.contains("FILL_SOLID 2 "), "{text}");

    // Empty back-to-back mask also emits nothing before the second active mask.
    let back_to_back = doc(&format!(
        r##"{BOARD},{},{},{}"##,
        filled_shape(2, 1, "#FFFFFFFF", r#","maskMode":"alpha""#),
        filled_shape(10, 1, "#FFFFFFFF", r#","maskMode":"alpha""#),
        filled_shape(20, 1, "#FF00FF00", ""),
    ));
    let text = frame(&back_to_back, 0.0);
    assert_eq!(
        text.lines().filter(|l| l.starts_with("MASK_BEGIN")).count(),
        1,
        "{text}"
    );
    assert!(!text.contains("FILL_SOLID 1 "), "{text}");
    assert!(text.contains("FILL_SOLID 2 0xffffffff nonzero"), "{text}");
}

#[test]
fn empty_or_invisible_mask_skips_targets_unless_inverted() {
    for (mask_parent, extra, bad_clip) in [
        ("", r#","opacity":0"#, ""),
        (
            r#",{"type":"Group","id":2,"parentId":1,"scaleX":1e30,"scaleY":1e30}"#,
            r#","scaleX":1e30,"scaleY":1e30"#,
            "",
        ),
        (
            "",
            "",
            r#",{"type":"ClipPath","id":90,"parentId":3,"sourceId":91},{"type":"Shape","id":91,"parentId":1,"scaleX":0}"#,
        ),
    ] {
        let parent_id = if mask_parent.is_empty() { 1 } else { 2 };
        let non_inv = doc(&format!(
            r##"{BOARD}{mask_parent},{}{bad_clip},{}"##,
            filled_shape(
                3,
                parent_id,
                "#FFFFFFFF",
                &format!(r#","maskMode":"alpha"{extra}"#)
            ),
            filled_shape(20, parent_id, "#FFFF0000", ""),
        ));
        let inv = doc(&format!(
            r##"{BOARD}{mask_parent},{}{bad_clip},{}"##,
            filled_shape(
                3,
                parent_id,
                "#FFFFFFFF",
                &format!(r#","maskMode":"alpha","invert":true{extra}"#)
            ),
            filled_shape(20, parent_id, "#FFFF0000", ""),
        ));
        assert!(
            !frame(&non_inv, 0.0).contains("FILL_SOLID"),
            "non-inv should hide targets"
        );
        let inv_text = frame(&inv, 0.0);
        assert!(
            !inv_text.contains("MASK_"),
            "inv should emit unmasked targets: {inv_text}"
        );
        assert!(inv_text.contains("0xffff0000 nonzero"), "{inv_text}");
    }
}

#[test]
fn group_opacity_folds_into_masked_content_not_mask() {
    let single = doc(&format!(
        r##"{BOARD},{{"type":"Group","id":2,"parentId":1,"opacity":0.5}},{},{}"##,
        filled_shape(3, 2, "#FFFFFFFF", r#","maskMode":"alpha""#),
        filled_shape(10, 2, "#FFFF0000", ""),
    ));
    let text = frame(&single, 0.0);
    assert!(!text.contains("LAYER_BEGIN"), "{text}");
    assert!(text.contains("FILL_SOLID 1 0xffffffff nonzero\n"), "{text}");
    assert!(text.contains("FILL_SOLID 2 0x80ff0000 nonzero\n"), "{text}");

    let two = doc(&format!(
        r##"{BOARD},{{"type":"Group","id":2,"parentId":1,"opacity":0.5}},{},{},{}"##,
        filled_shape(3, 2, "#FFFFFFFF", r#","maskMode":"alpha""#),
        filled_shape(10, 2, "#FFFF0000", ""),
        filled_shape(20, 2, "#FF0000FF", ""),
    ));
    let text = frame(&two, 0.0);
    assert_eq!(
        text.lines()
            .filter(|l| *l == "LAYER_BEGIN 0.500 normal")
            .count(),
        1,
        "{text}"
    );
    assert!(text.contains("FILL_SOLID 1 0xffffffff nonzero\n"), "{text}");
    assert!(text.contains("FILL_SOLID 2 0xffff0000 nonzero\n"), "{text}");
    assert!(text.contains("FILL_SOLID 3 0xff0000ff nonzero\n"), "{text}");
}

#[test]
fn masked_shape_as_clip_source_still_works() {
    let json = doc(&format!(
        r##"{BOARD},{},{},{},{{"type":"ClipPath","id":30,"parentId":20,"sourceId":2}}"##,
        filled_shape(2, 1, "#FFFFFFFF", r#","maskMode":"alpha","x":10"#),
        filled_shape(10, 1, "#FFFF0000", ""),
        filled_shape(20, 1, "#FF00FF00", ""),
    ));
    let text = frame(&json, 0.0);
    assert!(text.contains("CLIP_PATH 1 nonzero "), "{text}");
}
