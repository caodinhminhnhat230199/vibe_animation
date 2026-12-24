//! The `animations` query: the active artboard's Animations (and those without keys) in file order with its KeyedProperties and
//! their keyframes, sorted by time (P2c Contracts `AnimationInfo`).

use crate::EditDocument;
use crate::artboard::{board_of_animation, here};
use crate::doc::float_or_default as float;
use crate::keyframe::{interpolation_of, is_event_key, is_keyframe};
use crate::query::{is_node, value_json};
use serde_json::{Value as Json, json};
use std::collections::HashMap;
use vbie_format::{Object, Value};
use vbie_schema::{prop_def, props, type_def, types};

pub(crate) fn animations(doc: &EditDocument) -> Json {
    let objects = &doc.document().objects;
    let mut kids: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in objects {
        if let Some(p) = o.parent_id() {
            kids.entry(p).or_default().push(o);
        }
    }
    let kids_of = |id: u32| kids.get(&id).map_or(&[][..], Vec::as_slice);
    let list = objects
        .iter()
        .filter(|o| o.type_key == types::ANIMATION && here(doc, board_of_animation(doc, o.id())))
        .map(|a| {
            let keyed = kids_of(a.id()).iter();
            let keyed = keyed.filter(|o| o.type_key == types::KEYED_PROPERTY);
            let properties: Vec<Json> = keyed
                .map(|kp| property(doc, kp, kids_of(kp.id())))
                .collect();
            let mut ev_keys: Vec<&Object> = kids_of(a.id())
                .iter()
                .copied()
                .filter(|o| is_event_key(o))
                .collect();
            ev_keys.sort_by(|x, y| float(x, props::TIME).total_cmp(&float(y, props::TIME)));
            let events: Vec<Json> = ev_keys
                .into_iter()
                .map(|ek| {
                    json!({
                        "id": ek.id(),
                        "eventId": ek.reference(props::EVENT_ID),
                        "time": value_json(ek, props::TIME),
                    })
                })
                .collect();
            json!({
                "id": a.id(),
                "name": value_json(a, props::NAME),
                "duration": value_json(a, props::DURATION),
                "loop": value_json(a, props::LOOP),
                "speed": value_json(a, props::SPEED),
                "properties": properties,
                "events": events,
            })
        });
    Json::Array(list.collect())
}

fn property(doc: &EditDocument, kp: &Object, kids: &[&Object]) -> Json {
    let target = kp.reference(props::OBJECT_ID).and_then(|t| doc.get(t));
    let node = target.and_then(|o| {
        std::iter::once(o)
            .chain(doc.ancestors(o.id()))
            .find(|o| is_node(o))
    });
    let key = match kp.get(props::PROPERTY) {
        Some(Value::Uint(p)) => u16::try_from(*p).ok().and_then(prop_def),
        _ => None,
    };
    let mut frames: Vec<&Object> = kids.iter().copied().filter(|o| is_keyframe(o)).collect();
    frames.sort_by(|a, b| float(a, props::TIME).total_cmp(&float(b, props::TIME))); // stable
    let keyframes: Vec<Json> = frames
        .into_iter()
        .map(|k| {
            let value = match k.type_key {
                types::KEYFRAME_COLOR => props::COLOR_VALUE,
                _ => props::VALUE,
            };
            // Through text, as `to_json` does, so f32s read as written (0.42, not 0.41999…).
            let interp = serde_json::to_string(&interpolation_of(doc, k)).ok();
            let interp: Json = interp
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            json!({"id": k.id(), "time": value_json(k, props::TIME), "value": value_json(k, value),
                "interpolation": interp})
        })
        .collect();
    json!({
        "id": kp.id(),
        "objectId": kp.reference(props::OBJECT_ID),
        "nodeId": node.map(Object::id),
        "objectType": target.and_then(|o| type_def(o.type_key)).map_or("", |t| t.name),
        "key": key.map_or("", |d| d.name),
        "keyframes": keyframes,
    })
}
