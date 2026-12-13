//! Events: EventKeys, StateEvents, their order and the drain (plan Call 7).

mod common;

use std::sync::Arc;

use common::{file, sm, sm_entry};
use vbie_runtime::{
    Event, File, Instance, MAX_EVENT_NAME, MAX_EVENT_PAYLOAD, MAX_EVENTS, events_json,
};

/// Event 200 `a` (payload ""), Event 201 `b` (payload `p"q`).
const EVENTS: &str = r#"{"type":"Event","id":200,"name":"a","payload":""},
{"type":"Event","id":201,"name":"b","payload":"p\"q"}"#;

/// EventKey `id` on animation `anim` at `time` firing event `event`.
fn key(id: u32, anim: u32, time: f32, event: u32) -> String {
    format!(r#"{{"type":"EventKey","id":{id},"parentId":{anim},"time":{time},"eventId":{event}}}"#)
}

/// StateEvent `id` on state `state` firing `event` on `when`.
fn state_event(id: u32, state: u32, event: u32, when: &str) -> String {
    format!(
        r#"{{"type":"StateEvent","id":{id},"parentId":{state},"eventId":{event},"when":"{when}"}}"#
    )
}

/// "from → to (`go`)": transition `id` (duration `duration`) with a
/// BoolCondition `id + 1` on `go`.
fn go(id: u32, from: u32, to: u32, duration: f32) -> String {
    format!(
        r#"{{"type":"StateTransition","id":{id},"parentId":{from},"targetId":{to},"duration":{duration}}},
{{"type":"BoolCondition","id":{},"parentId":{id},"inputId":101}}"#,
        id + 1
    )
}

fn objects(parts: &[&str]) -> String {
    parts.join(",\n")
}

/// Drains the instance and returns the event names.
fn names(i: &mut Instance) -> Vec<String> {
    i.drain_events()
        .into_iter()
        .map(|e| e.name.to_string())
        .collect()
}

#[test]
fn event_keys_fire_on_a_state_machine() {
    let mut i = sm_entry(
        116,
        &objects(&[EVENTS, &key(202, 30, 0.25, 200), &key(203, 30, 0.75, 201)]),
    );
    assert_eq!(names(&mut i), [] as [&str; 0]);
    i.advance(0.5);
    assert_eq!(names(&mut i), ["a"]);
    i.advance(0.5);
    assert_eq!(
        i.drain_events(),
        [Event {
            name: "b".into(),
            payload: "p\"q".into()
        }]
    );
    i.advance(0.5);
    assert_eq!(names(&mut i), ["a"]);
    i.advance(1.5);
    assert_eq!(names(&mut i), ["b", "a"]);
    // Huge or broken dt: each key once (from 0 now), then nothing.
    i.advance(1e9);
    assert_eq!(names(&mut i), ["a", "b"]);
    i.advance(f32::NAN);
    i.advance(-1.0);
    assert_eq!(names(&mut i), [] as [&str; 0]);
}

#[test]
fn state_events_fire_on_enter_and_exit() {
    let mut i = sm(&objects(&[
        EVENTS,
        &state_event(205, 114, 200, "enter"),
        &state_event(206, 114, 201, "exit"),
        &go(207, 114, 115, 0.0),
    ]));
    assert_eq!(names(&mut i), ["a"]);
    assert!(i.set_bool("go", true));
    i.advance(0.1);
    assert_eq!(names(&mut i), ["b"]);
}

#[test]
fn transition_events_come_before_event_keys() {
    let mut i = sm(&objects(&[
        EVENTS,
        &go(207, 114, 116, 0.0),
        &state_event(209, 116, 201, "enter"),
        &key(210, 30, 0.0, 200),
    ]));
    assert!(i.set_bool("go", true));
    i.advance(0.1);
    assert_eq!(names(&mut i), ["b", "a"]);
}

#[test]
fn mix_sources_fire_no_events() {
    let mut i = sm_entry(
        116,
        &objects(&[EVENTS, &go(207, 116, 114, 1.0), &key(210, 30, 0.75, 201)]),
    );
    i.advance(0.5);
    assert!(i.set_bool("go", true));
    i.advance(0.5);
    assert_eq!(names(&mut i), [] as [&str; 0]);
}

#[test]
fn mix_targets_fire_while_their_source_runs() {
    // Left → Sweep fades for 1 s; Sweep's key fires, Left's does not.
    let mut i = sm(&objects(&[
        EVENTS,
        &go(207, 114, 116, 1.0),
        &key(210, 30, 0.25, 200),
        &key(211, 10, 0.5, 201),
    ]));
    assert!(i.set_bool("go", true));
    i.advance(0.6);
    assert_eq!(names(&mut i), ["a"]);
}

#[test]
fn first_animation_fires_without_a_state_machine() {
    let f = file(&objects(&[EVENTS, &key(202, 10, 0.5, 200)]));
    let mut i = Instance::new(f, None, None).unwrap();
    i.advance(0.6);
    assert_eq!(names(&mut i), ["a"]);
    i.advance(0.6);
    assert_eq!(names(&mut i), [] as [&str; 0]);
}

#[test]
fn a_seek_restarts_the_first_animation() {
    let f = file(&objects(&[
        EVENTS,
        &key(202, 10, 0.5, 200),
        &key(203, 10, 0.0, 201),
    ]));
    let mut i = Instance::new(f, None, None).unwrap();
    i.advance(0.6);
    assert_eq!(names(&mut i), ["b", "a"]);
    i.advance(0.6);
    assert_eq!(names(&mut i), [] as [&str; 0]);
    // The key at 0 fires again on the first move after a seek, not before.
    assert!(i.seek(Some(0), 0.0));
    i.advance(0.0);
    assert_eq!(names(&mut i), [] as [&str; 0]);
    i.advance(0.6);
    assert_eq!(names(&mut i), ["b", "a"]);
}

#[test]
fn negative_speed_fires_nothing() {
    let json = common::json(&objects(&[EVENTS, &key(202, 10, 0.0, 200)])).replace(
        r#""name":"Left","duration":1"#,
        r#""name":"Left","duration":1,"speed":-1"#,
    );
    let mut i = Instance::new(
        Arc::new(File::from_json(json.as_bytes()).unwrap()),
        None,
        None,
    )
    .unwrap();
    i.advance(0.5);
    assert_eq!(names(&mut i), [] as [&str; 0]);
}

#[test]
fn events_are_capped() {
    let mut objs = vec![
        r#"{"type":"Artboard","id":1,"name":"Main","width":100,"height":100}"#.to_owned(),
        r#"{"type":"Animation","id":10,"name":"Many","duration":1,"loop":"loop"}"#.to_owned(),
    ];
    for i in 0..100 {
        objs.push(format!(
            r#"{{"type":"Event","id":{},"name":"k{i}"}}"#,
            1000 + i
        ));
        objs.push(key(2000 + i, 10, i as f32 / 100.0, 1000 + i));
    }
    let json = format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":1}},"objects":[{}]}}"#,
        objs.join(",\n")
    );
    let f = Arc::new(File::from_json(json.as_bytes()).unwrap());
    let mut i = Instance::new(f, None, None).unwrap();
    i.advance(0.995);
    let got = names(&mut i);
    assert_eq!(got.len(), MAX_EVENTS);
    let want: Vec<String> = (0..64).map(|k| format!("k{k}")).collect();
    assert_eq!(got, want);
    assert_eq!(names(&mut i), [] as [&str; 0]);
}

/// The JSON of BASIC with Entry → Sweep and `extra`, Sweep's loop mode set
/// to `mode`.
fn sweep_as(mode: &str, extra: &str) -> String {
    let objs = format!(
        "{},\n{},\n{extra}",
        common::BASIC,
        r#"{"type":"StateTransition","id":120,"parentId":111,"targetId":116,"duration":0}"#
    );
    common::json(&objs).replace(
        r#""name":"Sweep","duration":1,"loop":"loop""#,
        &format!(r#""name":"Sweep","duration":1,"loop":"{mode}""#),
    )
}

#[test]
fn an_exact_cycle_step_does_not_refire_the_start_key() {
    for (mode, dt) in [("loop", 1.0), ("pingPong", 2.0)] {
        let json = sweep_as(mode, &objects(&[EVENTS, &key(210, 30, 0.0, 200)]));
        let f = Arc::new(File::from_json(json.as_bytes()).unwrap());
        let mut i = Instance::new(f.clone(), None, Some("SM")).unwrap();
        i.advance(dt);
        assert_eq!(names(&mut i), ["a"], "{mode}");
        i.advance(0.5);
        assert_eq!(names(&mut i), [] as [&str; 0], "{mode}");
        // Without a state machine, Sweep (index 2) after a seek.
        let mut i = Instance::new(f, None, None).unwrap();
        assert!(i.seek(Some(2), 0.0));
        i.advance(dt);
        assert_eq!(names(&mut i), ["a"], "{mode}");
        i.advance(0.5);
        assert_eq!(names(&mut i), [] as [&str; 0], "{mode}");
    }
}

#[test]
fn a_one_shot_seek_to_its_end_fires_at_most_once() {
    let f = file(&objects(&[EVENTS, &key(202, 10, 1.0, 200)]));
    let mut i = Instance::new(f, None, None).unwrap();
    assert!(i.seek(Some(0), 1.0));
    i.advance(0.1);
    i.advance(0.1);
    assert!(i.drain_events().len() <= 1);
}

#[test]
fn state_machine_events_are_capped() {
    let keys: Vec<String> = (0..100)
        .map(|k| key(300 + k, 30, k as f32 / 100.0, 200))
        .collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut i = sm_entry(116, &objects(&[&[EVENTS][..], &keys].concat()));
    i.advance(0.995);
    i.advance(0.5);
    assert_eq!(i.drain_events().len(), MAX_EVENTS);
    i.advance(0.1);
    assert_eq!(names(&mut i), ["a"; 10]);
}

#[test]
fn event_strings_over_the_cap_are_dropped_and_the_drain_stays_bounded() {
    // On the plain first animation: 64 keys at t = 0 for each of a 2 MiB
    // payload, a name one byte over the cap, and a payload exactly at the cap
    // (U+0001: 6 bytes each in JSON). Only the last is built.
    let big = "a".repeat(2 << 20);
    let name = "n".repeat(MAX_EVENT_NAME + 1);
    let at_cap = "\\u0001".repeat(MAX_EVENT_PAYLOAD);
    let mut parts = vec![
        format!(r#"{{"type":"Event","id":200,"name":"big","payload":"{big}"}}"#),
        format!(r#"{{"type":"Event","id":201,"name":"{name}","payload":""}}"#),
        format!(r#"{{"type":"Event","id":202,"name":"cap","payload":"{at_cap}"}}"#),
    ];
    for (k, e) in (0..192).zip([200, 201, 202].into_iter().cycle()) {
        parts.push(key(300 + k, 10, 0.0, e));
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let f = file(&objects(&parts));
    assert_eq!(f.rejected_events(), 2);
    let mut i = Instance::new(f, None, None).unwrap();
    i.advance(0.016);
    let events = i.drain_events();
    assert_eq!(events.len(), MAX_EVENTS);
    assert!(events.iter().all(|e| &*e.name == "cap"));
    assert_eq!(events[0].payload.len(), MAX_EVENT_PAYLOAD);
    // Queueing shares the strings instead of copying them.
    assert!(Arc::ptr_eq(&events[0].payload, &events[63].payload));
    let json = events_json(&events).len();
    assert!(
        json <= MAX_EVENTS * (6 * (MAX_EVENT_NAME + MAX_EVENT_PAYLOAD) + 32),
        "{json}"
    );
}
