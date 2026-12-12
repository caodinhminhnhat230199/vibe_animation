//! State machine mixing: cross-fade transitions, interruptible, state speed
//! and BlendState1D (plan Call 6).

mod common;

use common::{color, sm, sm_entry, x};
use vbie_runtime::Instance;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// Advances by `dt` and returns the posed x.
fn step(i: &mut Instance, dt: f32) -> f32 {
    i.advance(dt);
    x(i)
}

/// "from → to (`go`)": transition `id` with properties `props`
/// (`"duration":0.5`) and a BoolCondition `id + 1` on `go` with `op`.
fn go(id: u32, from: u32, to: u32, op: &str, props: &str) -> String {
    format!(
        r#"{{"type":"StateTransition","id":{id},"parentId":{from},"targetId":{to},{props}}},
{{"type":"BoolCondition","id":{},"parentId":{id},"inputId":101,"op":"{op}"}}"#,
        id + 1
    )
}

#[test]
fn transition_mix_is_linear_by_default() {
    let mut i = sm(&go(121, 114, 115, "equal", r#""duration":0.5"#));
    assert!(i.set_bool("go", true));
    assert!(near(step(&mut i, 0.25), 50.0));
    assert_eq!(color(&i), 0xFF80_0080);
    assert!(near(step(&mut i, 0.25), 90.0));
    assert_eq!(color(&i), 0xFF00_00FF);
    assert!(near(step(&mut i, 0.25), 90.0));
}

#[test]
fn mix_uses_the_transition_interpolator() {
    let mut i = sm(&format!(
        "{},\n{}",
        r#"{"type":"HoldInterpolator","id":140}"#,
        go(121, 114, 115, "equal", r#""duration":0.5,"interp":140"#)
    ));
    assert!(i.set_bool("go", true));
    assert!(near(step(&mut i, 0.25), 10.0));
    assert!(near(step(&mut i, 0.25), 90.0));
}

#[test]
fn non_interruptible_mix_blocks_transitions() {
    for interruptible in [false, true] {
        let mut i = sm(&format!(
            "{},\n{}",
            go(
                121,
                114,
                115,
                "equal",
                &format!(r#""duration":0.5,"interruptible":{interruptible}"#)
            ),
            go(123, 115, 116, "notEqual", r#""duration":0"#)
        ));
        assert!(i.set_bool("go", true));
        assert!(near(step(&mut i, 0.25), 50.0));
        assert!(i.set_bool("go", false));
        if interruptible {
            assert!(near(step(&mut i, 0.1), 10.0));
            continue;
        }
        assert!(near(step(&mut i, 0.1), 66.0));
        assert!(near(step(&mut i, 0.15), 90.0));
        assert!(near(step(&mut i, 0.1), 10.0));
    }
}

#[test]
fn state_speed_scales_playback() {
    for (speed, want) in [(2.0, 50.0), (0.0, 0.0), (-1.0, 0.0)] {
        let mut i = sm_entry(
            160,
            &format!(
                r#"{{"type":"AnimationState","id":160,"parentId":110,"animationId":30,"speed":{speed}}}"#
            ),
        );
        assert!(near(step(&mut i, 0.25), want), "speed {speed}");
    }
}

/// BlendState1D 150 on input `input` with BlendAnimations 151 (Left, 0) and
/// 152 (Right, 1); `reversed` lists 152 first.
fn blend(input: u32, reversed: bool) -> String {
    let a = r#"{"type":"BlendAnimation","id":151,"parentId":150,"animationId":10,"value":0}"#;
    let b = r#"{"type":"BlendAnimation","id":152,"parentId":150,"animationId":20,"value":1}"#;
    let (first, second) = if reversed { (b, a) } else { (a, b) };
    format!(
        r#"{{"type":"BlendState1D","id":150,"parentId":110,"inputId":{input}}},
{first},
{second}"#
    )
}

#[test]
fn blend_1d_weights_by_input() {
    for reversed in [false, true] {
        let mut i = sm_entry(150, &blend(102, reversed));
        assert!(i.set_number("level", 0.25));
        assert!(near(step(&mut i, 0.1), 30.0));
        assert_eq!(color(&i), 0xFFBF_0040);
        for (level, want) in [(-1.0, 10.0), (2.0, 90.0), (1.0, 90.0)] {
            assert!(i.set_number("level", level));
            assert!(near(step(&mut i, 0.1), want), "level {level}");
        }
    }
    let mut i = sm_entry(150, &blend(101, false));
    assert!(near(step(&mut i, 0.1), 10.0));
}

#[test]
fn mixing_into_a_blend_state() {
    let mut i = sm(&format!(
        "{},\n{}",
        blend(102, false),
        go(121, 114, 150, "equal", r#""duration":0.5"#)
    ));
    assert!(i.set_number("level", 1.0));
    assert!(i.set_bool("go", true));
    assert!(near(step(&mut i, 0.25), 50.0));
}

#[test]
fn paths_keyed_by_any_animation_regenerate() {
    // Animation 40 `Grow` (not the first) keys Rect 3's width to 80.
    let mut i = sm_entry(
        160,
        r#"{"type":"Animation","id":40,"name":"Grow","duration":1},
{"type":"KeyedProperty","id":41,"parentId":40,"objectId":3,"property":"width"},
{"type":"Keyframe","id":42,"parentId":41,"time":0,"value":80},
{"type":"AnimationState","id":160,"parentId":110,"animationId":40}"#,
    );
    i.advance(0.1);
    let nodes = i.nodes();
    let path = nodes
        .iter()
        .find(|n| n.id == 2)
        .and_then(|n| n.geometry.as_ref());
    let right = path.map(|p| p.points.iter().fold(f32::MIN, |m, p| m.max(p[0])));
    assert_eq!(right, Some(40.0));
}
