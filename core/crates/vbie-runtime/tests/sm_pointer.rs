//! Pointer listeners, hit testing through the fit, the pointer queue and reset
//! (plan Calls 8–9).

mod common;

use std::sync::Arc;

use common::{file, sm, sm_entry, x};
use vbie_draw::Encoder;
use vbie_runtime::{File, Fit, Instance, MAX_POINTER_EVENTS, PointerKind, Viewport};

use PointerKind::{Down, Leave, Move, Up};

const EVENT_A: &str = r#"{"type":"Event","id":200,"name":"a"}"#;

fn view(width: f32, height: f32, fit: Fit) -> Viewport {
    Viewport { width, height, fit }
}

fn draw(i: &mut Instance, v: Viewport) {
    i.draw(v, &mut Encoder::new());
}

/// `sm_entry(0, extra)` (Box stays at x 50), drawn at 200×200 Contain.
fn drawn(extra: &str) -> Instance {
    let mut i = sm_entry(0, extra);
    draw(&mut i, view(200.0, 200.0, Fit::Contain));
    i
}

/// Listener `id` on `target` for `event`, with the action objects `actions`.
fn listener(id: u32, target: u32, event: &str, actions: &[String]) -> String {
    let mut s = format!(
        r#"{{"type":"Listener","id":{id},"parentId":100,"targetId":{target},"pointerEvent":"{event}"}}"#
    );
    for a in actions {
        s += ",\n";
        s += a;
    }
    s
}

fn set_go(id: u32, parent: u32, change: &str) -> String {
    format!(
        r#"{{"type":"ListenerBoolChange","id":{id},"parentId":{parent},"inputId":101,"boolChange":"{change}"}}"#
    )
}

fn names(i: &mut Instance) -> Vec<String> {
    i.drain_events()
        .into_iter()
        .map(|e| e.name.to_string())
        .collect()
}

fn go(i: &Instance) -> Option<bool> {
    i.get_bool("go")
}

const NONE: [&str; 0] = [];

#[test]
fn pointer_needs_a_drawn_view() {
    let mut i = sm_entry(0, "");
    assert!(!i.pointer(Move, 100.0, 100.0));
    draw(&mut i, view(200.0, 200.0, Fit::Contain));
    assert!(i.pointer(Move, 100.0, 100.0));
    assert!(!i.pointer(Move, f32::NAN, 0.0));
    assert!(!i.pointer(Move, 0.0, f32::INFINITY));
    // A failed fit keeps the last good view.
    draw(&mut i, view(0.0, 200.0, Fit::Contain));
    assert!(i.pointer(Down, 100.0, 100.0));
    // So does a fit whose matrix cannot be inverted (scale 1e-40).
    draw(&mut i, view(1e-38, 1e-38, Fit::Contain));
    assert!(i.pointer(Up, 100.0, 100.0));
    let mut plain = Instance::new(file(""), None, None).unwrap();
    draw(&mut plain, view(200.0, 200.0, Fit::Contain));
    assert!(!plain.pointer(Move, 100.0, 100.0));
    assert_eq!(PointerKind::from_u32(3), Some(Leave));
    assert_eq!(PointerKind::from_u32(4), None);
}

fn enter_exit() -> String {
    [
        listener(300, 2, "enter", &[set_go(301, 300, "setTrue")]),
        listener(302, 2, "exit", &[set_go(303, 302, "setFalse")]),
    ]
    .join(",\n")
}

#[test]
fn enter_and_exit_set_inputs() {
    let mut i = drawn(&enter_exit());
    i.pointer(Move, 100.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
    i.pointer(Move, 20.0, 20.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(false));
}

#[test]
fn enter_fires_once_while_inside() {
    let mut i = drawn(&listener(300, 2, "enter", &[set_go(301, 300, "toggle")]));
    i.pointer(Move, 100.0, 100.0);
    i.advance(0.0);
    i.pointer(Move, 110.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
}

#[test]
fn down_up_and_actions() {
    let mut i = drawn(
        &[
            EVENT_A.to_owned(),
            listener(
                304,
                2,
                "down",
                &[
                    r#"{"type":"ListenerTriggerChange","id":305,"parentId":304,"inputId":103}"#.into(),
                    r#"{"type":"ListenerFireEvent","id":306,"parentId":304,"eventId":200}"#.into(),
                ],
            ),
            listener(
                307,
                2,
                "up",
                &[r#"{"type":"ListenerNumberChange","id":308,"parentId":307,"inputId":102,"value":7}"#.into()],
            ),
            r#"{"type":"StateTransition","id":309,"parentId":112,"targetId":116,"duration":0},
{"type":"TriggerCondition","id":310,"parentId":309,"inputId":103}"#
                .into(),
        ]
        .join(",\n"),
    );
    i.pointer(Down, 100.0, 100.0);
    i.pointer(Up, 100.0, 100.0);
    i.advance(0.25);
    assert_eq!(x(&i), 25.0);
    assert_eq!(names(&mut i), ["a"]);
    assert_eq!(i.get_number("level"), Some(7.0));
    i.pointer(Down, 20.0, 20.0);
    i.advance(0.0);
    assert_eq!(names(&mut i), NONE);
}

#[test]
fn leave_exits_every_listener() {
    let mut i = drawn(&enter_exit());
    i.pointer(Move, 100.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
    i.pointer(Leave, 0.0, 0.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(false));
}

#[test]
fn fit_is_inverted() {
    let enter = listener(300, 2, "enter", &[set_go(301, 300, "setTrue")]);
    let mut i = sm_entry(0, &enter);
    draw(&mut i, view(400.0, 200.0, Fit::Contain));
    i.pointer(Move, 100.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(false));
    i.pointer(Move, 200.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
    let mut i = sm_entry(0, &enter);
    draw(&mut i, view(200.0, 100.0, Fit::Fill));
    i.pointer(Move, 100.0, 50.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
}

#[test]
fn layout_fit_hits_items_past_the_authored_artboard_edge() {
    let enter = listener(300, 2, "enter", &[set_go(301, 300, "setTrue")]);
    let layout = r#"{"type":"LayoutContainer","id":40,"parentId":1,"direction":"row","justifyContent":"end"}"#;
    let mut i = sm_entry(0, &format!("{layout},{enter}"));
    draw(&mut i, view(200.0, 100.0, Fit::Layout));

    i.pointer(Move, 180.0, 20.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
}

#[test]
fn group_targets_hit_through_descendants() {
    let mut i = drawn(
        &[
            r#"{"type":"Group","id":40,"parentId":1},
{"type":"Shape","id":41,"parentId":40,"x":20,"y":20},
{"type":"Rect","id":42,"parentId":41,"width":10,"height":10},
{"type":"Fill","id":43,"parentId":41}"#
                .to_owned(),
            listener(300, 40, "enter", &[set_go(301, 300, "setTrue")]),
        ]
        .join(",\n"),
    );
    i.pointer(Move, 40.0, 40.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
}

#[test]
fn stroke_counts_for_hits() {
    let mut i = drawn(
        &[
            r#"{"type":"Shape","id":50,"parentId":1,"x":50,"y":50},
{"type":"Rect","id":51,"parentId":50,"width":40,"height":40},
{"type":"Stroke","id":52,"parentId":50,"thickness":10}"#
                .to_owned(),
            listener(300, 50, "enter", &[set_go(301, 300, "setTrue")]),
        ]
        .join(",\n"),
    );
    i.pointer(Move, 100.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(false));
    i.pointer(Move, 144.0, 100.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
}

#[test]
fn pointer_queue_is_bounded_and_moves_coalesce() {
    let mut i = drawn(&enter_exit());
    assert!((0..100).all(|_| i.pointer(Move, 100.0, 100.0)));
    let kinds = (0..40).map(|n| if n % 2 == 0 { Down } else { Up });
    let accepted = kinds.filter(|&k| i.pointer(k, 100.0, 100.0)).count();
    assert_eq!(accepted, MAX_POINTER_EVENTS - 1);
    assert!(!i.pointer(Down, 100.0, 100.0));
    i.advance(0.0);
    assert!(i.pointer(Down, 100.0, 100.0));
}

#[test]
fn reset_restores_the_initial_state() {
    let mut i = sm(&[
        EVENT_A,
        r#"{"type":"StateTransition","id":121,"parentId":114,"targetId":115,"duration":0},
{"type":"BoolCondition","id":122,"parentId":121,"inputId":101},
{"type":"StateEvent","id":123,"parentId":114,"eventId":200,"when":"enter"}"#,
    ]
    .join(",\n"));
    i.set_bool("go", true);
    i.advance(0.1);
    assert_eq!(x(&i), 90.0);
    i.drain_events();
    i.reset();
    assert_eq!(x(&i), 10.0);
    assert_eq!(go(&i), Some(false));
    assert_eq!(names(&mut i), ["a"]);

    // Without a state machine: back to the first animation's start.
    let sweep = r#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[
{"type":"Artboard","id":1,"name":"Main","width":100,"height":100},
{"type":"Shape","id":2,"parentId":1,"x":50,"y":50},
{"type":"Animation","id":30,"name":"Sweep","duration":1,"loop":"loop"},
{"type":"KeyedProperty","id":31,"parentId":30,"objectId":2,"property":"x"},
{"type":"Keyframe","id":32,"parentId":31,"time":0,"value":0},
{"type":"Keyframe","id":33,"parentId":31,"time":1,"value":100}]}"#;
    let f = Arc::new(File::from_json(sweep.as_bytes()).unwrap());
    let mut i = Instance::new(f, None, None).unwrap();
    i.advance(0.5);
    assert_eq!(x(&i), 50.0);
    i.reset();
    assert_eq!(x(&i), 0.0);
}

#[test]
fn listener_on_a_state_is_inert() {
    let mut i = drawn(&listener(300, 114, "enter", &[set_go(301, 300, "setTrue")]));
    for (px, py) in [(100.0, 100.0), (0.0, 0.0), (199.0, 1.0)] {
        i.pointer(Move, px, py);
        assert!(!i.advance(0.0));
        assert_eq!(go(&i), Some(false));
    }
}

#[test]
fn image_targets_hit_their_rect() {
    // Image 60 at (20, 20), 10×10: artboard rect 15..25, view 30..50 at 200×200.
    let mut i = drawn(
        &[
            r#"{"type":"ImageAsset","id":61,"bytes":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAAAAAA","mime":"png"},
{"type":"Image","id":60,"parentId":1,"assetId":61,"x":20,"y":20,"width":10,"height":10}"#
                .to_owned(),
            enter_exit().replace("\"targetId\":2", "\"targetId\":60"),
        ]
        .join(",\n"),
    );
    i.pointer(Move, 49.0, 40.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(true));
    i.pointer(Move, 51.0, 40.0);
    i.advance(0.0);
    assert_eq!(go(&i), Some(false));
}

#[test]
fn hits_use_the_blended_pose_of_a_mix() {
    // Left (x 10) → Right (x 90) over 1 s: at 0.5 the box spans x 30..70, which
    // neither end pose covers at artboard x 50, and the Left pose covers x 25.
    let mut i = sm(&[
        EVENT_A.to_owned(),
        r#"{"type":"StateTransition","id":121,"parentId":114,"targetId":115,"duration":1},
{"type":"BoolCondition","id":122,"parentId":121,"inputId":101}"#
            .to_owned(),
        listener(
            300,
            2,
            "enter",
            &[r#"{"type":"ListenerFireEvent","id":301,"parentId":300,"eventId":200}"#.into()],
        ),
    ]
    .join(",\n"));
    draw(&mut i, view(200.0, 200.0, Fit::Contain));
    i.set_bool("go", true);
    i.advance(0.5);
    assert_eq!(x(&i), 50.0);
    i.pointer(Move, 50.0, 100.0);
    i.advance(0.0);
    assert_eq!(names(&mut i), NONE);
    i.pointer(Move, 100.0, 100.0);
    i.advance(0.0);
    assert_eq!(names(&mut i), ["a"]);
}
