//! A keyed property naming a property this runtime does not know draws the same
//! in both encodings: JSON drops it (and its keyframes), binary ignores the slot.

#![allow(clippy::unwrap_used)] // helpers below are not #[test] fns

use std::path::PathBuf;
use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_format::{Object, Property, Value, read_json, write_binary};
use vbie_runtime::{File, Fit, Instance, Viewport};
use vbie_schema::{props, types};

fn dumps(bytes: &[u8]) -> Vec<String> {
    let file = Arc::new(File::from_bytes(bytes).unwrap());
    let view = Viewport {
        width: 200.0,
        height: 200.0,
        fit: Fit::Contain,
    };
    [0.0_f32, 0.25, 0.5, 1.0]
        .iter()
        .map(|&t| {
            let mut inst = Instance::new(file.clone(), None, None).unwrap();
            inst.advance(t);
            let mut enc = Encoder::new();
            inst.draw(view, &mut enc);
            debug_dump(&decode(enc.as_bytes()).unwrap())
        })
        .collect()
}

#[test]
fn unknown_keyed_property_draws_the_same_in_json_and_binary() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures");
    let json = std::fs::read_to_string(fixtures.join("bounce.vbie.json")).unwrap();
    let golden = dumps(json.as_bytes());

    let extra = r#"},
    { "type": "KeyedProperty", "id": 100, "parentId": 6, "objectId": 2, "property": "futureProp" },
    { "type": "Keyframe", "id": 101, "parentId": 100, "time": 0, "value": 5 }
  ]
}
"#;
    let future_json = json.replacen("}\n  ]\n}\n", extra, 1);
    assert_ne!(future_json, json);
    let (d, r) = read_json(future_json.as_bytes()).unwrap();
    assert_eq!(r.dropped_objects, 2);
    assert_eq!(dumps(future_json.as_bytes()), golden);

    let mut doc = read_json(json.as_bytes()).unwrap().0;
    assert_eq!(d, doc);
    let o = |type_key, ps: &[(u16, Value)]| Object {
        type_key,
        properties: ps
            .iter()
            .map(|(key, value)| Property {
                key: *key,
                value: value.clone(),
            })
            .collect(),
    };
    doc.objects.push(o(
        types::KEYED_PROPERTY,
        &[
            (props::ID, Value::Id(100)),
            (props::PARENT_ID, Value::Id(6)),
            (props::OBJECT_ID, Value::Id(2)),
            (props::PROPERTY, Value::Uint(99)),
        ],
    ));
    doc.objects.push(o(
        types::KEYFRAME,
        &[
            (props::ID, Value::Id(101)),
            (props::PARENT_ID, Value::Id(100)),
            (props::TIME, Value::Float(0.0)),
            (props::VALUE, Value::Float(5.0)),
        ],
    ));
    assert_eq!(dumps(&write_binary(&doc)), golden);
}

fn button_json() -> String {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures");
    std::fs::read_to_string(fixtures.join("button.vbie.json")).unwrap()
}

#[test]
fn interaction_objects_do_not_change_the_first_animation() {
    let json = button_json();
    let mut doc = read_json(json.as_bytes()).unwrap().0;
    let before = doc.objects.len();
    doc.objects.retain(|o| !(400..=499).contains(&o.type_key));
    assert!(doc.objects.len() < before);
    let stripped = vbie_format::write_json(&doc);
    assert!(!stripped.contains("StateMachine") && !stripped.contains("EventKey"));
    assert_eq!(dumps(stripped.as_bytes()), dumps(json.as_bytes()));
}

#[test]
fn button_header_keeps_min_runtime_1_0() {
    let doc = read_json(button_json().as_bytes()).unwrap().0;
    let bin = write_binary(&doc);
    assert_eq!(bin[4..12], [1, 0, 1, 0, 1, 0, 0, 0]); // version 1.1, minRuntime 1.0
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures");
    assert_eq!(std::fs::read(fixtures.join("button.vbie")).unwrap(), bin);
}
