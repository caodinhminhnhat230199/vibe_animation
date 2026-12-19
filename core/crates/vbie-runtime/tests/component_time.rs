//! Format 1.9: a ComponentInstance's timeScale and timeOffset set its own playback clock.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use vbie_runtime::{File, Instance};

/// Main holds `slow` (timeScale 0.5) and `late` (timeOffset 0.4) of Blink, whose machine plays a
/// 1 s animation with a `tick` event key at 0.5 s.
fn file() -> Arc<File> {
    let json = r##"{
  "format": "vbie", "version": { "major": 1, "minor": 9 }, "minRuntime": { "major": 1, "minor": 9 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "Main", "width": 200, "height": 100 },
    { "type": "ComponentInstance", "id": 10, "parentId": 1, "name": "slow", "artboardId": 100, "stateMachineName": "Blink", "timeScale": 0.5 },
    { "type": "ComponentInstance", "id": 11, "parentId": 1, "name": "late", "artboardId": 100, "stateMachineName": "Blink", "timeOffset": 0.4 },
    { "type": "Artboard", "id": 100, "name": "Blink", "width": 50, "height": 50 },
    { "type": "Shape", "id": 101, "parentId": 100, "name": "Dot", "x": 25, "y": 25 },
    { "type": "Event", "id": 300, "name": "tick" },
    { "type": "Animation", "id": 310, "name": "Pulse", "duration": 1 },
    { "type": "KeyedProperty", "id": 312, "parentId": 310, "objectId": 101, "property": "x" },
    { "type": "Keyframe", "id": 313, "parentId": 312, "time": 0, "value": 0 },
    { "type": "Keyframe", "id": 314, "parentId": 312, "time": 1, "value": 50 },
    { "type": "EventKey", "id": 315, "parentId": 310, "time": 0.5, "eventId": 300 },
    { "type": "StateMachine", "id": 320, "name": "Blink" },
    { "type": "StateMachineLayer", "id": 330, "parentId": 320, "name": "Base" },
    { "type": "EntryState", "id": 331, "parentId": 330 },
    { "type": "AnimationState", "id": 332, "parentId": 330, "animationId": 310 },
    { "type": "StateTransition", "id": 334, "parentId": 331, "targetId": 332, "duration": 0 }
  ]
}"##;
    Arc::new(File::from_json(json.as_bytes()).unwrap())
}

fn ticks(inst: &mut Instance, dt: f32) -> usize {
    inst.advance(dt);
    inst.drain_events()
        .iter()
        .filter(|e| &*e.name == "tick")
        .count()
}

#[test]
fn time_scale_slows_and_time_offset_advances_a_component_clock() {
    let mut inst = Instance::new(file(), Some("Main"), None).unwrap();
    // late starts at 0.4 s: its tick (0.5 s) comes after 0.15 s; slow reaches 0.5 s only after 1 s.
    assert_eq!(ticks(&mut inst, 0.15), 1, "late ticks");
    assert_eq!(ticks(&mut inst, 0.6), 0, "slow is at 0.375 s");
    assert_eq!(ticks(&mut inst, 0.3), 1, "slow ticks at 0.5 s");

    // A reset gives late its head start again.
    inst.reset();
    assert_eq!(ticks(&mut inst, 0.15), 1, "late ticks again after reset");
}
