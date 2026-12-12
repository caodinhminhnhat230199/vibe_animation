//! Shared state machine test scene (plan Contracts, "Rust test helper").

#![allow(dead_code, clippy::unwrap_used)] // each test file uses a subset

use std::sync::Arc;

use vbie_runtime::animation::KeyValue;
use vbie_runtime::{File, Instance};
use vbie_schema::props;

/// Artboard 1 with Shape 2 (x 50, color #FF000000) and three animations:
/// 10 `Left` (x 10, red), 20 `Right` (x 90, blue), 30 `Sweep` (loop, x 0 → 100).
pub const SCENE: &str = r##"{"type":"Artboard","id":1,"name":"Main","width":100,"height":100},
{"type":"Shape","id":2,"parentId":1,"name":"Box","x":50,"y":50},
{"type":"Rect","id":3,"parentId":2,"width":40,"height":40},
{"type":"Fill","id":4,"parentId":2},
{"type":"SolidColor","id":5,"parentId":4,"color":"#FF000000"},
{"type":"Animation","id":10,"name":"Left","duration":1,"loop":"oneShot"},
{"type":"KeyedProperty","id":11,"parentId":10,"objectId":2,"property":"x"},
{"type":"Keyframe","id":12,"parentId":11,"time":0,"value":10},
{"type":"KeyedProperty","id":13,"parentId":10,"objectId":5,"property":"color"},
{"type":"KeyframeColor","id":14,"parentId":13,"time":0,"colorValue":"#FFFF0000"},
{"type":"Animation","id":20,"name":"Right","duration":1},
{"type":"KeyedProperty","id":21,"parentId":20,"objectId":2,"property":"x"},
{"type":"Keyframe","id":22,"parentId":21,"time":0,"value":90},
{"type":"KeyedProperty","id":23,"parentId":20,"objectId":5,"property":"color"},
{"type":"KeyframeColor","id":24,"parentId":23,"time":0,"colorValue":"#FF0000FF"},
{"type":"Animation","id":30,"name":"Sweep","duration":1,"loop":"loop"},
{"type":"KeyedProperty","id":31,"parentId":30,"objectId":2,"property":"x"},
{"type":"Keyframe","id":32,"parentId":31,"time":0,"value":0},
{"type":"Keyframe","id":33,"parentId":31,"time":1,"value":100}"##;

/// State machine 100 `SM`: inputs `go`, `level`, `fire`; layer 110 with
/// Entry 111, Any 112, Exit 113 and AnimationStates 114 (Left), 115 (Right),
/// 116 (Sweep).
pub const BASIC: &str = r##"{"type":"StateMachine","id":100,"name":"SM"},
{"type":"BoolInput","id":101,"parentId":100,"name":"go"},
{"type":"NumberInput","id":102,"parentId":100,"name":"level","value":0},
{"type":"TriggerInput","id":103,"parentId":100,"name":"fire"},
{"type":"StateMachineLayer","id":110,"parentId":100,"name":"L1"},
{"type":"EntryState","id":111,"parentId":110},
{"type":"AnyState","id":112,"parentId":110},
{"type":"ExitState","id":113,"parentId":110},
{"type":"AnimationState","id":114,"parentId":110,"animationId":10},
{"type":"AnimationState","id":115,"parentId":110,"animationId":20},
{"type":"AnimationState","id":116,"parentId":110,"animationId":30}"##;

/// The file JSON: SCENE followed by `objects` (JSON object lines joined by
/// ",\n"; may be empty).
pub fn json(objects: &str) -> String {
    let sep = if objects.is_empty() { "" } else { ",\n" };
    format!(
        r#"{{"format":"vbie","version":{{"major":1,"minor":1}},"objects":[{SCENE}{sep}{objects}]}}"#
    )
}

pub fn file(objects: &str) -> Arc<File> {
    Arc::new(File::from_json(json(objects).as_bytes()).unwrap())
}

/// BASIC plus the Entry transition 120 to `target` (0 = none) and `extra`,
/// as state machine `SM`.
pub fn sm_entry(target: u32, extra: &str) -> Instance {
    let mut objects = BASIC.to_owned();
    if target != 0 {
        objects += &format!(
            ",\n{{\"type\":\"StateTransition\",\"id\":120,\"parentId\":111,\"targetId\":{target},\"duration\":0}}"
        );
    }
    if !extra.is_empty() {
        objects += ",\n";
        objects += extra;
    }
    Instance::new(file(&objects), None, Some("SM")).unwrap()
}

/// `sm_entry(114, extra)`: Entry goes to `Left`.
pub fn sm(extra: &str) -> Instance {
    sm_entry(114, extra)
}

/// Posed x of Shape 2.
pub fn x(i: &Instance) -> f32 {
    match i.value(2, props::X) {
        Some(KeyValue::Float(v)) => v,
        other => panic!("not a float: {other:?}"),
    }
}

/// Posed color of SolidColor 5.
pub fn color(i: &Instance) -> u32 {
    match i.value(5, props::COLOR) {
        Some(KeyValue::Color(v)) => v,
        other => panic!("not a color: {other:?}"),
    }
}
