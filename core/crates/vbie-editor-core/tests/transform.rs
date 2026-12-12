#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use serde_json::Value;
use vbie_editor_core::{Command, EditError, Editor, parse_commands, parse_query};
use vbie_format::write_json;

const FIX: &str = "../../../fixtures";

fn open(name: &str) -> Editor {
    let path = format!("{}/{FIX}/{name}.vbie.json", env!("CARGO_MANIFEST_DIR"));
    Editor::open(&std::fs::read(path).unwrap()).unwrap()
}

fn transform(e: &mut Editor, ids: &str, m: &str) -> Result<Vec<u32>, EditError> {
    let json = format!(r#"[{{"op":"transform","ids":{ids},"matrix":{m}}}]"#);
    e.apply(&parse_commands(&json).unwrap())
}

fn q(e: &mut Editor, json: &str) -> Value {
    e.query(&parse_query(json).unwrap()).unwrap()
}

/// The value of property `key` of `id` (stored or default).
fn prop(e: &mut Editor, id: u32, key: &str) -> f64 {
    let p = q(e, &format!(r#"{{"query":"props","ids":[{id}]}}"#));
    p[key]["value"].as_f64().unwrap()
}

fn aabb(e: &mut Editor, id: u32) -> Vec<f64> {
    let b = q(e, &format!(r#"{{"query":"bounds","ids":[{id}]}}"#));
    b["aabb"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

#[track_caller]
fn near(got: f64, want: f64) {
    assert!((got - want).abs() < 1e-4, "got {got}, want {want}");
}

#[track_caller]
fn near_all(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len());
    got.iter().zip(want).for_each(|(g, w)| near(*g, *w));
}

#[test]
fn translate_sets_x_y_only() {
    let mut e = open("bounce");
    let before = e.document().clone();
    transform(&mut e, "[2]", "[1,0,0,1,10,-5]").unwrap();
    near(prop(&mut e, 2, "x"), 110.0);
    near(prop(&mut e, 2, "y"), 35.0);
    let text = write_json(e.document());
    assert!(!text.contains("\"scaleX\"") && !text.contains("\"rotation\": "));
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
    assert!(!e.can_undo());
}

#[test]
fn nested_translate_moves_in_artboard_space() {
    let mut e = open("groups");
    let b = aabb(&mut e, 4);
    transform(&mut e, "[4]", "[1,0,0,1,10,0]").unwrap();
    near_all(&aabb(&mut e, 4), &[b[0] + 10.0, b[1], b[2], b[3]]);
}

#[test]
fn rotate_about_center() {
    let mut e = open("bounce");
    transform(&mut e, "[2]", "[0,1,-1,0,140,-60]").unwrap();
    near(prop(&mut e, 2, "rotation"), std::f64::consts::FRAC_PI_2);
    near(prop(&mut e, 2, "x"), 100.0);
    near(prop(&mut e, 2, "y"), 40.0);
}

#[test]
fn scale_about_corner() {
    let mut e = open("bounce");
    transform(&mut e, "[2]", "[2,0,0,2,-50,-15]").unwrap();
    near(prop(&mut e, 2, "scaleX"), 2.0);
    near(prop(&mut e, 2, "scaleY"), 2.0);
    near(prop(&mut e, 2, "x"), 150.0);
    near(prop(&mut e, 2, "y"), 65.0);
    near_all(&aabb(&mut e, 2), &[50.0, 15.0, 200.0, 100.0]);
}

#[test]
fn origin_is_kept() {
    let mut e = open("groups");
    transform(&mut e, "[2]", "[1,0,0,1,10,0]").unwrap();
    near(prop(&mut e, 2, "x"), 110.0);
    near(prop(&mut e, 2, "originX"), 20.0);
}

#[test]
fn rotation_unwraps_to_the_nearest_turn() {
    let mut e = open("bounce");
    e.apply(&parse_commands(r#"[{"op":"set","id":2,"key":"rotation","value":6.2}]"#).unwrap())
        .unwrap();
    // Rotate 0.2 rad about the box center (100, 40).
    let (s, c) = 0.2_f64.sin_cos();
    let m = format!(
        "[{c},{s},{},{c},{},{}]",
        -s,
        100.0 - c * 100.0 + s * 40.0,
        40.0 - s * 100.0 - c * 40.0
    );
    transform(&mut e, "[2]", &m).unwrap();
    near(prop(&mut e, 2, "rotation"), 6.4);
}

#[test]
fn flip_keeps_rotation_and_negates_scale() {
    let mut e = open("bounce");
    transform(&mut e, "[2]", "[-1,0,0,1,200,0]").unwrap();
    near(prop(&mut e, 2, "rotation"), 0.0);
    near(prop(&mut e, 2, "scaleX"), -1.0);
    near(prop(&mut e, 2, "scaleY"), 1.0);
    near(prop(&mut e, 2, "x"), 100.0);
}

#[test]
fn scale_through_zero_recovers() {
    let mut e = open("bounce");
    let before = e.document().clone();
    e.begin().unwrap();
    transform(&mut e, "[2]", "[0,0,0,1,50,0]").unwrap();
    near(prop(&mut e, 2, "scaleX"), 0.0);
    near(prop(&mut e, 2, "rotation"), 0.0);
    e.rollback().unwrap();
    e.begin().unwrap();
    transform(&mut e, "[2]", "[-0.5,0,0,1,75,0]").unwrap();
    near_all(&aabb(&mut e, 2), &[0.0, 15.0, 50.0, 50.0]);
    e.commit().unwrap();
    assert_eq!(e.undo(), Ok(true));
    assert_eq!(e.document(), &before);
    assert!(!e.can_undo());
}

#[test]
fn selection_is_normalized_and_checked() {
    let mut e = open("groups");
    let before = e.document().clone();
    transform(&mut e, "[2, 3]", "[1,0,0,1,10,0]").unwrap();
    let changed: Vec<u32> = e
        .document()
        .objects
        .iter()
        .zip(&before.objects)
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.id())
        .collect();
    assert_eq!(changed, [2]);

    let err = transform(&mut e, "[5]", "[1,0,0,1,10,0]").unwrap_err();
    assert_eq!(err, EditError::NotTransformable(5));
    assert_eq!(
        (err.code(), err.to_string().as_str()),
        ("notTransformable", "object 5 has no transform")
    );

    let nan = Command::Transform {
        ids: vec![2],
        matrix: [f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    assert_eq!(e.apply(&[nan]).unwrap_err().code(), "nonFinite");

    let mut fresh = open("groups");
    transform(&mut fresh, "[2]", "[1,0,0,1,0,0]").unwrap();
    assert!(!fresh.can_undo());
}

#[test]
fn nested_rotate_about_center_swaps_the_box() {
    // 4 sits under the rotated Inner group, so this runs L' = P⁻¹·M·P·L.
    let mut e = open("groups");
    let b = aabb(&mut e, 4);
    let (cx, cy) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    // 90° about (cx, cy): [0, 1, -1, 0, cx + cy, cy - cx].
    transform(
        &mut e,
        "[4]",
        &format!("[0,1,-1,0,{},{}]", cx + cy, cy - cx),
    )
    .unwrap();
    let a = aabb(&mut e, 4);
    assert!((a[0] + a[2] / 2.0 - cx).abs() < 1e-3, "{a:?} vs {b:?}");
    assert!((a[1] + a[3] / 2.0 - cy).abs() < 1e-3, "{a:?} vs {b:?}");
    assert!(
        (a[2] - b[3]).abs() < 1e-3 && (a[3] - b[2]).abs() < 1e-3,
        "{a:?} vs {b:?}"
    );
    // The square's aabb is square, so also check the local rotation: 0 + 90°.
    near(prop(&mut e, 4, "rotation"), std::f64::consts::FRAC_PI_2);
}

/// `[cos, sin, -sin, cos, 0, 0]`: a turn by `deg` about the artboard origin.
fn turn(deg: f64) -> String {
    let (s, c) = deg.to_radians().sin_cos();
    format!("[{c},{s},{},{c},0,0]", -s)
}

#[test]
fn a_half_turn_rotates_instead_of_mirroring() {
    let mut e = open("bounce");
    transform(&mut e, "[2]", &turn(180.0)).unwrap();
    near(prop(&mut e, 2, "rotation").abs(), std::f64::consts::PI);
    near(prop(&mut e, 2, "scaleX"), 1.0);
    near(prop(&mut e, 2, "scaleY"), 1.0);
}

#[test]
fn a_rotate_past_a_half_turn_keeps_the_scale_signs() {
    // One step of 190° (a rotate drag rebuilds from its start): rotation 190° - 360°.
    let mut e = open("bounce");
    transform(&mut e, "[2]", &turn(190.0)).unwrap();
    near(prop(&mut e, 2, "rotation"), (-170.0_f64).to_radians());
    near(prop(&mut e, 2, "scaleX"), 1.0);
    near(prop(&mut e, 2, "scaleY"), 1.0);
    // A mirrored object stays mirrored the same way.
    let mut e = open("bounce");
    e.apply(&parse_commands(r#"[{"op":"set","id":2,"key":"scaleX","value":-1}]"#).unwrap())
        .unwrap();
    transform(&mut e, "[2]", &turn(190.0)).unwrap();
    near(prop(&mut e, 2, "scaleX"), -1.0);
    near(prop(&mut e, 2, "scaleY"), 1.0);
}

#[test]
fn a_set_rotation_keeps_whole_turns() {
    let mut e = open("bounce");
    let tau = std::f64::consts::TAU;
    e.apply(
        &parse_commands(&format!(
            r#"[{{"op":"set","id":2,"key":"rotation","value":{tau}}}]"#
        ))
        .unwrap(),
    )
    .unwrap();
    near(prop(&mut e, 2, "rotation"), tau);
    near(prop(&mut e, 2, "scaleX"), 1.0);
}
