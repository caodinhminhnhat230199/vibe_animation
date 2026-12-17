//! Animated geometry, path effects and the path lifecycle (Call 14).

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::sync::Arc;

use vbie_draw::{Command, Encoder, debug_dump, decode};
use vbie_runtime::{File, Fit, Instance, Viewport};

const VIEW: Viewport = Viewport {
    width: 100.0,
    height: 100.0,
    fit: Fit::Contain,
};

const BOUNCE: &str = include_str!("../../../../fixtures/bounce.vbie.json");

fn doc(objects: &str) -> String {
    format!(r#"{{"format":"vbie","version":{{"major":1,"minor":0}},"objects":[{objects}]}}"#)
}

const BOARD: &str = r#"{"type":"Artboard","id":1,"name":"A","width":100,"height":100}"#;

/// Animation 20 (1 s, one shot) keying `property` of `object` with `(time, value)` frames.
fn keyed(object: u32, property: &str, frames: &[(f32, f32)]) -> String {
    let mut s = format!(
        r#",{{"type":"Animation","id":20,"name":"A","duration":1,"loop":"oneShot"}},
        {{"type":"KeyedProperty","id":21,"parentId":20,"objectId":{object},"property":"{property}"}}"#
    );
    for (i, (t, v)) in frames.iter().enumerate() {
        s += &format!(
            r#",{{"type":"Keyframe","id":{},"parentId":21,"time":{t},"value":{v}}}"#,
            30 + i
        );
    }
    s
}

/// Debug text of successive draws of one instance, advanced by each `dt` before drawing.
fn frames(json: &str, dts: &[f32]) -> Vec<String> {
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let mut inst = Instance::new(file, None, None).unwrap();
    dts.iter()
        .map(|&dt| {
            inst.advance(dt);
            let mut enc = Encoder::new();
            inst.draw(VIEW, &mut enc);
            debug_dump(&decode(enc.as_bytes()).unwrap())
        })
        .collect()
}

fn lines(text: &str, prefix: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with(prefix))
        .map(str::to_owned)
        .collect()
}

fn path_cmds(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| {
            ["DEFINE_PATH", "UPDATE_PATH", "FREE_PATH"]
                .iter()
                .any(|p| l.starts_with(p))
        })
        .map(str::to_owned)
        .collect()
}

/// Shape 2 with a Rect of keyed `width` and a Fill.
fn animated_rect() -> String {
    doc(&format!(
        r##"{BOARD},
        {{"type":"Shape","id":2,"parentId":1}},
        {{"type":"Rect","id":3,"parentId":2,"width":100,"height":50}},
        {{"type":"Fill","id":4,"parentId":2}},
        {{"type":"SolidColor","id":5,"parentId":4,"color":"#FF112233"}}{}"##,
        keyed(3, "width", &[(0.0, 100.0), (1.0, 200.0)])
    ))
}

#[test]
fn animated_width_emits_update_path() {
    let f = frames(&animated_rect(), &[0.0, 0.5]);
    assert!(f[0].contains("DEFINE_PATH 1 M -50.000 "), "{}", f[0]);
    assert_eq!(
        path_cmds(&f[1]),
        ["UPDATE_PATH 1 M -75.000 -25.000 L 75.000 -25.000 L 75.000 25.000 L -75.000 25.000 Z"]
    );
}

#[test]
fn unchanged_dynamic_path_emits_nothing() {
    let f = frames(&animated_rect(), &[0.0, 0.0]);
    assert_eq!(path_cmds(&f[0]).len(), 1);
    assert!(path_cmds(&f[1]).is_empty(), "{}", f[1]);
}

#[test]
fn static_paths_never_update() {
    let f = frames(BOUNCE, &[0.0, 0.25, 0.25]);
    assert_eq!(path_cmds(&f[0]).len(), 1);
    assert!(path_cmds(&f[1]).is_empty() && path_cmds(&f[2]).is_empty());
}

#[test]
fn invalidate_sends_define_with_current_geometry() {
    let file = Arc::new(File::from_json(animated_rect().as_bytes()).unwrap());
    let mut inst = Instance::new(file, None, None).unwrap();
    let mut enc = Encoder::new();
    inst.draw(VIEW, &mut enc);
    inst.advance(0.5);
    inst.draw(VIEW, &mut enc);
    inst.invalidate_paths();
    inst.draw(VIEW, &mut enc);
    let text = debug_dump(&decode(enc.as_bytes()).unwrap());
    let cmds = path_cmds(&text);
    assert_eq!(cmds.len(), 1, "{text}");
    assert!(cmds[0].starts_with("DEFINE_PATH 1 M -75.000 "), "{text}");
}

const LINE: &str = r#"{"type":"PointsPath","id":3,"parentId":2},
    {"type":"Vertex","id":10,"parentId":3,"x":0,"y":0},
    {"type":"Vertex","id":11,"parentId":3,"x":100,"y":0}"#;

/// Shape 2 with a 0→100 line and a Stroke 4 holding `effects`.
fn stroked_line(effects: &str) -> String {
    doc(&format!(
        r##"{BOARD},
        {{"type":"Shape","id":2,"parentId":1}}, {LINE},
        {{"type":"Stroke","id":4,"parentId":2}},
        {{"type":"SolidColor","id":5,"parentId":4,"color":"#FF112233"}}{effects}"##
    ))
}

#[test]
fn effect_path_ids_follow_tree_order() {
    let json = doc(
        r##"{"type":"Artboard","id":1,"name":"A","width":100,"height":100},
        {"type":"Shape","id":2,"parentId":1},
        {"type":"Rect","id":3,"parentId":2,"width":40,"height":40},
        {"type":"Fill","id":4,"parentId":2},
        {"type":"Stroke","id":5,"parentId":2},
        {"type":"Dash","id":6,"parentId":5},
        {"type":"DashSegment","id":7,"parentId":6,"length":10},
        {"type":"Shape","id":8,"parentId":1},
        {"type":"Ellipse","id":9,"parentId":8,"width":10,"height":10},
        {"type":"Fill","id":10,"parentId":8}"##,
    );
    let text = &frames(&json, &[0.0])[0];
    let ids: Vec<String> = path_cmds(text)
        .iter()
        .map(|l| l.split(' ').nth(1).unwrap().to_owned())
        .collect();
    assert_eq!(ids, ["1", "2", "3"], "{text}");
    assert!(path_cmds(text)[1].starts_with("DEFINE_PATH 2 M -20.000 -20.000 L -10.000 -20.000 M"));
    assert_eq!(lines(text, "FILL_SOLID")[0].split(' ').nth(1), Some("1"));
    assert_eq!(lines(text, "FILL_SOLID")[1].split(' ').nth(1), Some("3"));
    assert_eq!(lines(text, "STROKE")[0].split(' ').nth(1), Some("2"));
}

const TRIM: &str = r#",{"type":"TrimPath","id":6,"parentId":4,"start":0.25,"end":0.75}"#;

#[test]
fn trim_and_dash_are_emitted_as_geometry() {
    let text = &frames(&stroked_line(TRIM), &[0.0])[0];
    assert_eq!(
        path_cmds(text),
        [
            "DEFINE_PATH 1 M 0.000 0.000 L 100.000 0.000",
            "DEFINE_PATH 2 M 25.000 0.000 L 75.000 0.000"
        ]
    );
    assert_eq!(lines(text, "STROKE")[0].split(' ').nth(1), Some("2"));
    let dashed = format!(
        r#"{TRIM},{{"type":"Dash","id":7,"parentId":4}},
        {{"type":"DashSegment","id":8,"parentId":7,"length":10}},
        {{"type":"DashSegment","id":9,"parentId":7,"length":5}}"#
    );
    let text = &frames(&stroked_line(&dashed), &[0.0])[0];
    assert!(
        path_cmds(text)[1].starts_with(
            "DEFINE_PATH 2 M 25.000 0.000 L 35.000 0.000 M 40.000 0.000 L 50.000 0.000 M"
        ),
        "{text}"
    );
}

#[test]
fn trim_to_empty_frees_then_redefines() {
    let effects = format!(
        r#",{{"type":"TrimPath","id":6,"parentId":4}}{}"#,
        keyed(6, "end", &[(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)])
    );
    let f = frames(&stroked_line(&effects), &[0.0, 0.5, 0.5]);
    assert!(
        f[0].contains("\nDEFINE_PATH 2 M 0.000 0.000 L 100.000 0.000\n"),
        "{}",
        f[0]
    );
    assert_eq!(lines(&f[0], "STROKE").len(), 1);
    assert!(lines(&f[0], "STROKE")[0].starts_with("STROKE 2 "));
    assert_eq!(path_cmds(&f[1]), ["FREE_PATH 2"], "{}", f[1]);
    assert!(lines(&f[1], "STROKE").is_empty(), "{}", f[1]);
    assert_eq!(
        path_cmds(&f[2]),
        ["DEFINE_PATH 2 M 0.000 0.000 L 100.000 0.000"]
    );
    assert!(lines(&f[2], "STROKE")[0].starts_with("STROKE 2 "));
}

#[test]
fn vertex_morph_updates_points_path() {
    let json = stroked_line(&keyed(11, "x", &[(0.0, 0.0), (1.0, 100.0)]));
    let f = frames(&json, &[0.0, 0.5]);
    assert_eq!(
        path_cmds(&f[0]),
        ["DEFINE_PATH 1 M 0.000 0.000 L 0.000 0.000"]
    );
    assert_eq!(
        path_cmds(&f[1]),
        ["UPDATE_PATH 1 M 0.000 0.000 L 50.000 0.000"]
    );
}

#[test]
fn non_animatable_property_is_ignored() {
    let base = |extra: &str| {
        doc(&format!(
            r#"{BOARD},
            {{"type":"Shape","id":2,"parentId":1}},
            {{"type":"Polygon","id":3,"parentId":2,"width":40,"height":40,"points":5}},
            {{"type":"Fill","id":4,"parentId":2}}{extra}"#
        ))
    };
    let animated = base(&keyed(3, "points", &[(0.0, 3.0), (1.0, 8.0)]));
    let dts = [0.0, 0.5, 0.5];
    assert_eq!(frames(&animated, &dts), frames(&base(""), &dts));
}

#[test]
fn overflowing_vertex_handle_gives_an_empty_path() {
    // 3e38 + 3e38 overflows f32: the path would carry an infinite control point.
    let json = doc(&format!(
        r##"{BOARD},
        {{"type":"Shape","id":2,"parentId":1}},
        {{"type":"PointsPath","id":3,"parentId":2}},
        {{"type":"Vertex","id":4,"parentId":3,"x":3e38,"y":0,"vertexKind":"cubic","outX":3e38}},
        {{"type":"Vertex","id":5,"parentId":3,"x":0,"y":10}},
        {{"type":"Fill","id":6,"parentId":2}},
        {{"type":"SolidColor","id":7,"parentId":6,"color":"#FF000000"}}"##
    ));
    let f = &frames(&json, &[0.0])[0];
    assert!(path_cmds(f).is_empty(), "{f}");
    assert!(lines(f, "FILL_SOLID").is_empty(), "{f}");
}

/// Generated points one artboard may hold per pose (`MAX_POINTS_PER_ARTBOARD`).
const POINT_BUDGET: usize = 2_000_000;

/// Shape 2: a 1024-corner polygon of `radius` (~4 points per corner when rounded,
/// 1 when sharp) copied by 600 Strokes whose dash is too dense to apply; then a
/// static copy of the rounded polygon in Shape 3000 (path 602).
fn budget_doc(extra: &str) -> String {
    let mut objects = format!(
        r##"{BOARD},
        {{"type":"Shape","id":2,"parentId":1}},
        {{"type":"Polygon","id":3,"parentId":2,"width":20000,"height":20000,"points":1024,"cornerRadius":5}}"##
    );
    for i in 0..600u32 {
        let s = 100 + 4 * i;
        objects += &format!(
            r##",{{"type":"Stroke","id":{s},"parentId":2}},
            {{"type":"SolidColor","id":{},"parentId":{s},"color":"#FF000000"}},
            {{"type":"Dash","id":{},"parentId":{s}}},
            {{"type":"DashSegment","id":{},"parentId":{},"length":0.001}}"##,
            s + 1,
            s + 2,
            s + 3,
            s + 2
        );
    }
    objects += r##",{"type":"Shape","id":3000,"parentId":1},
        {"type":"Polygon","id":3001,"parentId":3000,"width":20000,"height":20000,"points":1024,"cornerRadius":5}"##;
    doc(&(objects + extra))
}

/// Decoded draws of one instance, advanced by each `dt` before drawing.
fn decoded(json: &str, dts: &[f32]) -> Vec<Vec<Command>> {
    let file = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let mut inst = Instance::new(file, None, None).unwrap();
    dts.iter()
        .map(|&dt| {
            inst.advance(dt);
            let mut enc = Encoder::new();
            inst.draw(VIEW, &mut enc);
            decode(enc.as_bytes()).unwrap()
        })
        .collect()
}

/// `(id, point count)` of every DEFINE_PATH / UPDATE_PATH, and the FREE_PATH ids.
fn path_ops(cmds: &[Command]) -> (Vec<(u32, usize)>, Vec<u32>) {
    let mut set = Vec::new();
    let mut freed = Vec::new();
    for c in cmds {
        match c {
            Command::DefinePath { id, path } | Command::UpdatePath { id, path } => {
                set.push((*id, path.points.len()));
            }
            Command::FreePath { id } => freed.push(*id),
            _ => {}
        }
    }
    (set, freed)
}

#[test]
fn point_budget_empties_paths_past_it_in_id_order() {
    let cmds = &decoded(&budget_doc(""), &[0.0])[0];
    let (defined, _) = path_ops(cmds);
    let total: usize = defined.iter().map(|d| d.1).sum();
    assert!(total <= POINT_BUDGET, "{total}");
    // ~2.5 M points without the budget: paths fit in id order until it runs out.
    let ids: Vec<u32> = defined.iter().map(|d| d.0).collect();
    let n = ids.len() as u32;
    assert!(n > 400 && n < 600, "{n}");
    assert_eq!(ids, (1..=n).collect::<Vec<_>>());
    let stroked = cmds
        .iter()
        .filter(|c| matches!(c, Command::Stroke { .. }))
        .count();
    assert_eq!(stroked as u32, n - 1); // path 1 is the unpainted base
}

#[test]
fn point_budget_is_reapplied_per_pose() {
    // cornerRadius 0 → 5 → 0: sharp corners fit (~0.6 M points), rounded ones do not.
    let json = budget_doc(&keyed(
        3,
        "cornerRadius",
        &[(0.0, 0.0), (0.5, 5.0), (1.0, 0.0)],
    ));
    let f = decoded(&json, &[0.0, 0.5, 0.5]);
    let (set0, freed0) = path_ops(&f[0]);
    assert_eq!((set0.len(), freed0.len()), (602, 0));
    let (set1, freed1) = path_ops(&f[1]);
    let total: usize = set1.iter().map(|d| d.1).sum();
    assert!(total <= POINT_BUDGET, "{total}");
    let n = set1.len() as u32;
    assert!(n > 400 && n < 600, "{n}");
    assert_eq!(set1.last().map(|d| d.0), Some(n)); // UPDATEs of paths 1..=n
    assert_eq!(freed1, (n + 1..=602).collect::<Vec<_>>()); // 602 is static
    let (set2, freed2) = path_ops(&f[2]);
    assert!(freed2.is_empty());
    assert_eq!(set2.len(), 602); // n UPDATEs back to sharp, the freed ones DEFINEd again
}

#[test]
fn animated_layer_effect_scales_to_viewport_and_clamps_sigma() {
    let objects = format!(
        r##"{BOARD},
        {{"type":"Group","id":2,"parentId":1,"scaleX":2,"effectMode":"glow","effectRadius":4,"effectColor":"#8000FFCC"}},
        {{"type":"Shape","id":3,"parentId":2}},
        {{"type":"Rect","id":4,"parentId":3,"width":12,"height":12}},
        {{"type":"Fill","id":5,"parentId":3}},
        {{"type":"SolidColor","id":6,"parentId":5,"color":"#FFFFFFFF"}}{}"##,
        keyed(2, "effectRadius", &[(0.0, 4.0), (1.0, 100.0)])
    );
    let json = doc(&objects).replace("\"minor\":0", "\"minor\":5");
    let f = frames(&json, &[0.0, 1.0]);
    assert_eq!(
        lines(&f[0], "EFFECT_BEGIN"),
        ["EFFECT_BEGIN 1.000 normal glow 8.000 #8000FFCC"]
    );
    assert_eq!(
        lines(&f[1], "EFFECT_BEGIN"),
        ["EFFECT_BEGIN 1.000 normal glow 32.000 #8000FFCC"]
    );
}
