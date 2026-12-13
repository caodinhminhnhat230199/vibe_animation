//! State machine engine: layers, transitions, conditions, exit time and
//! triggers (plan Call 3).

mod common;

use common::{color, sm, sm_entry, x};
use vbie_runtime::Instance;

/// StateTransition `id` from `parent` to `target`, duration 0, plus `extra`
/// properties (`,"exitTime":0.5`).
fn tr(id: u32, parent: u32, target: u32, extra: &str) -> String {
    format!(
        r#"{{"type":"StateTransition","id":{id},"parentId":{parent},"targetId":{target},"duration":0{extra}}}"#
    )
}

/// BoolCondition `id` on `go` under transition `parent`.
fn on_go(id: u32, parent: u32, op: &str) -> String {
    format!(r#"{{"type":"BoolCondition","id":{id},"parentId":{parent},"inputId":101,"op":"{op}"}}"#)
}

/// "from → to (`go`)": transition `id` with BoolCondition `id + 1`.
fn go(id: u32, from: u32, to: u32, op: &str) -> String {
    format!("{},\n{}", tr(id, from, to, ""), on_go(id + 1, id, op))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// Advances by `dt` and returns the posed x.
fn step(i: &mut Instance, dt: f32) -> f32 {
    i.advance(dt);
    x(i)
}

#[test]
fn entry_enters_the_first_state_at_new() {
    let i = sm("");
    assert!(near(x(&i), 10.0));
    assert_eq!(color(&i), 0xFFFF_0000);
}

#[test]
fn bool_condition_switches_states() {
    let mut i = sm(&format!(
        "{},\n{}",
        go(121, 114, 115, "equal"),
        go(123, 115, 114, "notEqual")
    ));
    assert!(near(step(&mut i, 0.1), 10.0));
    assert!(i.set_bool("go", true));
    assert!(near(step(&mut i, 0.1), 90.0));
    assert!(i.set_bool("go", false));
    assert!(near(step(&mut i, 0.1), 10.0));
}

#[test]
fn number_conditions_compare_with_each_op() {
    let rows = [
        ("equal", 0.5, true),
        ("equal", 0.4, false),
        ("notEqual", 0.4, true),
        ("less", 0.4, true),
        ("less", 0.5, false),
        ("lessOrEqual", 0.5, true),
        ("greater", 0.6, true),
        ("greater", 0.5, false),
        ("greaterOrEqual", 0.5, true),
    ];
    for (op, level, fires) in rows {
        let mut i = sm(&format!(
            r#"{},
{{"type":"NumberCondition","id":122,"parentId":121,"inputId":102,"op":"{op}","value":0.5}}"#,
            tr(121, 114, 115, "")
        ));
        assert!(i.set_number("level", level));
        let want = if fires { 90.0 } else { 10.0 };
        assert!(near(step(&mut i, 0.1), want), "{op} {level}");
    }
}

#[test]
fn bool_condition_other_ops_compare_with_one() {
    for (op, go_value, fires) in [
        ("greaterOrEqual", true, true),
        ("greaterOrEqual", false, false),
        ("less", true, false),
        ("less", false, true),
    ] {
        let mut i = sm(&go(121, 114, 115, op));
        i.set_bool("go", go_value);
        let want = if fires { 90.0 } else { 10.0 };
        assert!(near(step(&mut i, 0.1), want), "{op} {go_value}");
    }
}

#[test]
fn triggers_last_one_advance() {
    let fire = |id: u32, parent: u32| {
        format!(r#"{{"type":"TriggerCondition","id":{id},"parentId":{parent},"inputId":103}}"#)
    };
    let mut i = sm(&format!("{},\n{}", tr(121, 112, 116, ""), fire(122, 121)));
    assert!(i.fire_trigger("fire"));
    assert!(near(step(&mut i, 0.25), 25.0));

    let mut i = sm(&format!(
        "{},\n{},\n{}",
        tr(121, 114, 115, ""),
        fire(122, 121),
        on_go(123, 121, "equal")
    ));
    assert!(i.fire_trigger("fire"));
    assert!(near(step(&mut i, 0.1), 10.0));
    assert!(i.set_bool("go", true));
    assert!(near(step(&mut i, 0.1), 10.0));
}

#[test]
fn any_state_transitions_win_and_skip_self() {
    let mut i = sm(&format!(
        "{},\n{}",
        go(121, 112, 116, "equal"),
        go(123, 114, 115, "equal")
    ));
    i.set_bool("go", true);
    assert!(near(step(&mut i, 0.25), 25.0));
    assert!(near(step(&mut i, 0.25), 50.0));
    assert!(near(step(&mut i, 0.25), 75.0));
}

#[test]
fn one_transition_per_layer_per_advance() {
    let mut i = sm(&format!(
        "{},\n{}",
        tr(121, 114, 115, ""),
        tr(122, 115, 114, "")
    ));
    for want in [90.0, 10.0, 90.0] {
        assert!(near(step(&mut i, 0.1), want));
    }
}

#[test]
fn exit_time_gates_transitions() {
    let mut i = sm_entry(116, &tr(121, 116, 114, r#","exitTime":0.5"#));
    for want in [25.0, 50.0, 10.0] {
        assert!(near(step(&mut i, 0.25), want));
    }

    let mut i = sm_entry(116, &tr(121, 116, 114, r#","exitTime":1.5"#));
    for _ in 0..6 {
        i.advance(0.25);
    }
    assert!(near(x(&i), 50.0));
    assert!(near(step(&mut i, 0.25), 10.0));
}

#[test]
fn exit_state_stops_the_layer() {
    let mut i = sm(&go(121, 114, 113, "equal"));
    i.set_bool("go", true);
    assert!(!i.advance(0.1));
    assert!(near(x(&i), 10.0));
    i.set_bool("go", false);
    assert!(!i.advance(0.1));

    // Any → 115 (`go` notEqual) fires from Entry at new (`go` is false);
    // with `go`, 115 → Sweep → Exit. Once `go` is false again, Any → 115
    // would pose x 90, but the layer is at Exit.
    let mut i = sm_entry(
        0,
        &format!(
            "{},\n{},\n{}",
            go(121, 112, 115, "notEqual"),
            go(123, 115, 116, "equal"),
            go(125, 116, 113, "equal")
        ),
    );
    assert!(near(x(&i), 90.0));
    i.set_bool("go", true);
    assert!(near(step(&mut i, 0.1), 10.0));
    assert!(!i.advance(0.1));
    i.set_bool("go", false);
    assert!(!i.advance(0.1));
    assert!(near(x(&i), 10.0));
}

#[test]
fn layers_apply_in_file_order() {
    let i = sm(&format!(
        r#"{{"type":"StateMachineLayer","id":130,"parentId":100,"name":"L2"}},
{{"type":"EntryState","id":131,"parentId":130}},
{{"type":"AnimationState","id":132,"parentId":130,"animationId":20}},
{}"#,
        tr(133, 131, 132, "")
    ));
    assert!(near(x(&i), 90.0));
    assert_eq!(color(&i), 0xFF00_00FF);
}

#[test]
fn advance_reports_changes() {
    assert!(!sm("").advance(0.1));

    let mut i = sm(&format!(
        "{},\n{}",
        go(121, 114, 115, "equal"),
        go(123, 115, 114, "notEqual")
    ));
    i.set_bool("go", true);
    assert!(i.advance(0.1));
    i.set_bool("go", false);
    assert!(i.advance(f32::NAN));
    assert!(near(x(&i), 10.0));
    assert!(!i.advance(-1.0));
}

#[test]
fn cyclic_and_invalid_graphs_stay_bounded() {
    // Unconditional cycle plus Any → 114.
    let mut i = sm(&format!(
        "{},\n{},\n{},\n{}",
        tr(121, 114, 115, ""),
        tr(122, 115, 116, ""),
        tr(123, 116, 114, ""),
        tr(124, 112, 114, "")
    ));
    // 114 → 115, then Any → 114, and so on: one transition per advance.
    for n in 0..1000 {
        let want = if n % 2 == 0 { 90.0 } else { 10.0 };
        assert!(near(step(&mut i, 0.016), want), "advance {n}");
    }

    // A condition on an input of another machine.
    let mut i = sm(&format!(
        r#"{{"type":"StateMachine","id":140,"name":"Other"}},
{{"type":"BoolInput","id":141,"parentId":140,"name":"go","boolValue":true}},
{},
{{"type":"BoolCondition","id":122,"parentId":121,"inputId":141}}"#,
        tr(121, 114, 115, "")
    ));
    assert!(near(step(&mut i, 0.1), 10.0));

    // A transition to a Shape.
    let mut i = sm(&tr(121, 114, 2, ""));
    assert!(near(step(&mut i, 0.1), 10.0));

    // A state playing artboard B's animation poses nothing.
    let mut i = sm(&format!(
        r#"{{"type":"Artboard","id":150,"name":"B","width":10,"height":10}},
{{"type":"Shape","id":151,"parentId":150}},
{{"type":"Animation","id":152,"name":"BX","duration":1}},
{{"type":"KeyedProperty","id":153,"parentId":152,"objectId":151,"property":"x"}},
{{"type":"Keyframe","id":154,"parentId":153,"time":0,"value":5}},
{{"type":"AnimationState","id":155,"parentId":110,"animationId":152}},
{},
{}"#,
        go(121, 114, 115, "equal"),
        tr(123, 115, 155, "")
    ));
    i.set_bool("go", true);
    assert!(near(step(&mut i, 0.1), 90.0));
    assert!(near(step(&mut i, 0.1), 90.0));
}

/// AnimationState `id` playing `animation` at `speed`.
fn state(id: u32, animation: u32, speed: f32) -> String {
    format!(
        r#"{{"type":"AnimationState","id":{id},"parentId":110,"animationId":{animation},"speed":{speed}}}"#
    )
}

#[test]
fn exit_time_is_met_without_a_playing_animation() {
    // From Entry.
    let i = sm_entry(0, &tr(121, 111, 114, r#","exitTime":0.5"#));
    assert!(near(x(&i), 10.0));

    // From an AnimationState whose speed product is not positive.
    for speed in [0.0, -1.0] {
        let mut i = sm_entry(
            160,
            &format!(
                "{},\n{}",
                state(160, 30, speed),
                tr(121, 160, 114, r#","exitTime":0.5"#)
            ),
        );
        assert!(near(x(&i), 0.0));
        assert!(near(step(&mut i, 0.1), 10.0), "speed {speed}");
    }
}

#[test]
fn exit_time_counts_scaled_seconds() {
    // Speed 2: 0.125 s steps are 0.25 of Sweep.
    let mut i = sm_entry(
        160,
        &format!(
            "{},\n{}",
            state(160, 30, 2.0),
            tr(121, 160, 114, r#","exitTime":0.5"#)
        ),
    );
    for want in [25.0, 50.0, 10.0] {
        assert!(near(step(&mut i, 0.125), want));
    }

    // Speed 0.5: 0.5 s steps are 0.25 of Sweep.
    let mut i = sm_entry(
        160,
        &format!(
            "{},\n{}",
            state(160, 30, 0.5),
            tr(121, 160, 114, r#","exitTime":0.5"#)
        ),
    );
    for want in [25.0, 50.0, 10.0] {
        assert!(near(step(&mut i, 0.5), want));
    }
}

#[test]
fn exit_time_on_ping_pong_is_unwrapped() {
    let mut i = sm_entry(
        160,
        &format!(
            r#"{{"type":"Animation","id":170,"name":"PP","duration":1,"loop":"pingPong"}},
{{"type":"KeyedProperty","id":171,"parentId":170,"objectId":2,"property":"x"}},
{{"type":"Keyframe","id":172,"parentId":171,"time":0,"value":0}},
{{"type":"Keyframe","id":173,"parentId":171,"time":1,"value":100}},
{},
{}"#,
            state(160, 170, 1.0),
            tr(121, 160, 114, r#","exitTime":1.5"#)
        ),
    );
    // Elapsed 0.5, 1.0, 1.5 (the playhead is back at 0.5), then the gate opens.
    for want in [50.0, 100.0, 50.0, 10.0] {
        assert!(near(step(&mut i, 0.5), want));
    }
}

#[test]
fn a_self_transition_restarts_the_state() {
    let mut i = sm_entry(116, &tr(121, 116, 116, ""));
    for _ in 0..3 {
        assert!(near(step(&mut i, 0.25), 25.0));
    }
}

#[test]
fn one_trigger_fires_in_every_layer() {
    // Layer 1: Left → Right (x 90, blue). Layer 2, posed last: Sweep → Up
    // (x only, 70). Both firing gives x 70 and blue.
    let fire = |id: u32, parent: u32| {
        format!(r#"{{"type":"TriggerCondition","id":{id},"parentId":{parent},"inputId":103}}"#)
    };
    let mut i = sm(&format!(
        r#"{},
{},
{{"type":"Animation","id":160,"name":"Up","duration":1}},
{{"type":"KeyedProperty","id":161,"parentId":160,"objectId":2,"property":"x"}},
{{"type":"Keyframe","id":162,"parentId":161,"time":0,"value":70}},
{{"type":"StateMachineLayer","id":130,"parentId":100,"name":"L2"}},
{{"type":"EntryState","id":131,"parentId":130}},
{{"type":"AnimationState","id":132,"parentId":130,"animationId":30}},
{{"type":"AnimationState","id":133,"parentId":130,"animationId":160}},
{},
{},
{}"#,
        tr(121, 114, 115, ""),
        fire(122, 121),
        tr(134, 131, 132, ""),
        tr(135, 132, 133, ""),
        fire(136, 135)
    ));
    assert!(i.fire_trigger("fire"));
    i.advance(0.1);
    assert!(near(x(&i), 70.0));
    assert_eq!(color(&i), 0xFF00_00FF);
}

#[test]
fn current_states_lists_the_state_of_each_layer() {
    // L1 enters Left (114), then goes to Exit (113); L2 has no EntryState.
    let mut i = sm(&format!(
        "{},\n{}",
        go(121, 114, 113, "equal"),
        r#"{"type":"StateMachineLayer","id":130,"parentId":100,"name":"L2"}"#
    ));
    assert_eq!(i.current_states(), [Some(114), None]);
    i.set_bool("go", true);
    i.advance(0.1);
    assert_eq!(i.current_states(), [Some(113), None]);
    i.reset();
    assert_eq!(i.current_states(), [Some(114), None]);
    let plain = Instance::new(common::file(""), None, None).unwrap();
    assert_eq!(plain.current_states(), []);
}

#[test]
fn seek_is_refused_on_a_state_machine() {
    let mut i = sm("");
    assert!(!i.seek(Some(1), 0.5));
    assert!(near(x(&i), 10.0));
}
