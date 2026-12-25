//! The `stateMachines` and `events` queries: every StateMachine (with inputs,
//! layers, states, transitions, conditions and listeners) and root Events in file order.

use crate::EditDocument;
use crate::artboard::{animation_boards, here};
use crate::keyframe::interpolation_of;
use crate::query::value_json;
use serde_json::{Value as Json, json};
use std::collections::HashMap;
use vbie_format::Object;
use vbie_schema::{props, types};

pub(crate) fn state_machines(doc: &EditDocument) -> Json {
    let objects = &doc.document().objects;
    let kids = kids_by_parent(doc);
    let boards = animation_boards(doc);
    let list = objects
        .iter()
        .filter(|o| {
            o.type_key == types::STATE_MACHINE
                && here(doc, board_of_machine(doc, o.id(), &kids, &boards))
        })
        .map(|sm| machine_json(doc, sm, &kids));
    Json::Array(list.collect())
}

/// Every object with a parent, by parent id, in file order.
pub(crate) fn kids_by_parent(doc: &EditDocument) -> HashMap<u32, Vec<&Object>> {
    let mut kids: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in &doc.document().objects {
        if let Some(p) = o.parent_id() {
            kids.entry(p).or_default().push(o);
        }
    }
    kids
}

/// The artboard of the first animation the machine's states play (ADR-0007); `None` when they play none.
pub(crate) fn board_of_machine(
    doc: &EditDocument,
    id: u32,
    kids: &HashMap<u32, Vec<&Object>>,
    boards: &HashMap<u32, u32>,
) -> Option<u32> {
    let mut found: Option<(usize, u32)> = None;
    let mut stack = vec![id];
    while let Some(at) = stack.pop() {
        for o in kids_of(kids, at) {
            stack.push(o.id());
            let Some(board) = o
                .reference(props::ANIMATION_ID)
                .and_then(|a| boards.get(&a).copied())
            else {
                continue;
            };
            let at = doc.position(o.id()).unwrap_or(usize::MAX);
            if found.is_none_or(|(first, _)| at < first) {
                found = Some((at, board));
            }
        }
    }
    found.map(|(_, board)| board)
}

pub(crate) fn events(doc: &EditDocument) -> Json {
    let list = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::EVENT)
        .map(|e| {
            json!({
                "id": e.id(),
                "name": value_json(e, props::NAME),
                "payload": value_json(e, props::PAYLOAD),
            })
        });
    Json::Array(list.collect())
}

fn kids_of<'a>(kids: &'a HashMap<u32, Vec<&'a Object>>, id: u32) -> &'a [&'a Object] {
    kids.get(&id).map_or(&[], Vec::as_slice)
}

fn float_json(o: &Object, key: u16) -> Json {
    let v = value_json(o, key);
    if v.is_null() { json!(0) } else { v }
}

fn machine_json(doc: &EditDocument, sm: &Object, kids: &HashMap<u32, Vec<&Object>>) -> Json {
    let sm_kids = kids_of(kids, sm.id());
    let inputs: Vec<Json> = sm_kids.iter().filter_map(|o| input_json(o)).collect();
    let layers: Vec<Json> = sm_kids
        .iter()
        .filter(|o| o.type_key == types::STATE_MACHINE_LAYER)
        .map(|l| layer_json(doc, l, kids))
        .collect();
    let listeners: Vec<Json> = sm_kids
        .iter()
        .filter(|o| o.type_key == types::LISTENER)
        .map(|l| listener_json(l, kids_of(kids, l.id())))
        .collect();
    json!({
        "id": sm.id(),
        "name": value_json(sm, props::NAME),
        "inputs": inputs,
        "layers": layers,
        "listeners": listeners,
    })
}

fn input_json(o: &Object) -> Option<Json> {
    Some(match o.type_key {
        types::BOOL_INPUT => json!({
            "id": o.id(),
            "type": "bool",
            "name": value_json(o, props::NAME),
            "value": value_json(o, props::BOOL_VALUE),
        }),
        types::NUMBER_INPUT => json!({
            "id": o.id(),
            "type": "number",
            "name": value_json(o, props::NAME),
            "value": float_json(o, props::VALUE),
        }),
        types::TRIGGER_INPUT => json!({
            "id": o.id(),
            "type": "trigger",
            "name": value_json(o, props::NAME),
        }),
        _ => return None,
    })
}

fn is_state(o: &Object) -> bool {
    matches!(
        o.type_key,
        types::ENTRY_STATE
            | types::ANY_STATE
            | types::EXIT_STATE
            | types::ANIMATION_STATE
            | types::BLEND_STATE1D
    )
}

fn layer_json(doc: &EditDocument, layer: &Object, kids: &HashMap<u32, Vec<&Object>>) -> Json {
    let state_objs: Vec<&Object> = kids_of(kids, layer.id())
        .iter()
        .copied()
        .filter(|o| is_state(o))
        .collect();
    let states: Vec<Json> = state_objs
        .iter()
        .enumerate()
        .map(|(i, s)| state_json(s, i, kids_of(kids, s.id())))
        .collect();
    let mut raw_transitions: Vec<(u32, &Object)> = Vec::new();
    for s in state_objs
        .iter()
        .filter(|s| s.type_key != types::EXIT_STATE)
    {
        for &t in kids_of(kids, s.id()) {
            if t.type_key == types::STATE_TRANSITION {
                raw_transitions.push((s.id(), t));
            }
        }
    }
    raw_transitions.sort_by_key(|(_, t)| doc.position(t.id()).unwrap_or(usize::MAX));
    let transitions: Vec<Json> = raw_transitions
        .into_iter()
        .map(|(from_id, t)| transition_json(doc, from_id, t, kids_of(kids, t.id())))
        .collect();
    json!({
        "id": layer.id(),
        "name": value_json(layer, props::NAME),
        "states": states,
        "transitions": transitions,
    })
}

fn state_json(s: &Object, index: usize, children: &[&Object]) -> Json {
    let x = if s.get(props::X).is_some() {
        value_json(s, props::X)
    } else {
        json!(80usize.saturating_add(160 * (index % 4)))
    };
    let y = if s.get(props::Y).is_some() {
        value_json(s, props::Y)
    } else {
        json!(60usize.saturating_add(100usize.saturating_mul(index / 4)))
    };
    match s.type_key {
        types::ENTRY_STATE => json!({ "id": s.id(), "kind": "entry", "x": x, "y": y }),
        types::ANY_STATE => json!({ "id": s.id(), "kind": "any", "x": x, "y": y }),
        types::EXIT_STATE => json!({ "id": s.id(), "kind": "exit", "x": x, "y": y }),
        types::ANIMATION_STATE => json!({
            "id": s.id(),
            "kind": "animation",
            "x": x,
            "y": y,
            "animationId": s.reference(props::ANIMATION_ID),
            "speed": value_json(s, props::SPEED),
            "events": state_events(children),
        }),
        types::BLEND_STATE1D => json!({
            "id": s.id(),
            "kind": "blend1D",
            "x": x,
            "y": y,
            "inputId": s.reference(props::INPUT_ID),
            "blend": blend_anims(children),
            "events": state_events(children),
        }),
        _ => Json::Null,
    }
}

fn state_events(children: &[&Object]) -> Vec<Json> {
    children
        .iter()
        .filter(|o| o.type_key == types::STATE_EVENT)
        .map(|se| {
            json!({
                "id": se.id(),
                "eventId": se.reference(props::EVENT_ID),
                "when": value_json(se, props::WHEN),
            })
        })
        .collect()
}

fn blend_anims(children: &[&Object]) -> Vec<Json> {
    children
        .iter()
        .filter(|o| o.type_key == types::BLEND_ANIMATION)
        .map(|b| {
            json!({
                "id": b.id(),
                "animationId": b.reference(props::ANIMATION_ID),
                "value": float_json(b, props::VALUE),
            })
        })
        .collect()
}

fn transition_json(doc: &EditDocument, from_id: u32, t: &Object, children: &[&Object]) -> Json {
    // Through text, as `animations` does, so f32s read as written.
    let interp: Json = serde_json::to_string(&interpolation_of(doc, t))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let conditions: Vec<Json> = children.iter().filter_map(|c| condition_json(c)).collect();
    json!({
        "id": t.id(),
        "from": from_id,
        "to": t.reference(props::TARGET_ID),
        "duration": float_json(t, props::DURATION),
        "exitTime": value_json(t, props::EXIT_TIME),
        "interruptible": value_json(t, props::INTERRUPTIBLE),
        "interpolation": interp,
        "conditions": conditions,
    })
}

fn condition_json(c: &Object) -> Option<Json> {
    Some(match c.type_key {
        types::BOOL_CONDITION => json!({
            "id": c.id(),
            "type": "bool",
            "inputId": c.reference(props::INPUT_ID),
            "op": value_json(c, props::OP),
        }),
        types::NUMBER_CONDITION => json!({
            "id": c.id(),
            "type": "number",
            "inputId": c.reference(props::INPUT_ID),
            "op": value_json(c, props::OP),
            "value": float_json(c, props::VALUE),
        }),
        types::TRIGGER_CONDITION => json!({
            "id": c.id(),
            "type": "trigger",
            "inputId": c.reference(props::INPUT_ID),
        }),
        _ => return None,
    })
}

fn listener_json(l: &Object, children: &[&Object]) -> Json {
    let actions: Vec<Json> = children.iter().filter_map(|a| action_json(a)).collect();
    json!({
        "id": l.id(),
        "targetId": l.reference(props::TARGET_ID),
        "pointerEvent": value_json(l, props::POINTER_EVENT),
        "actions": actions,
    })
}

fn action_json(a: &Object) -> Option<Json> {
    Some(match a.type_key {
        types::LISTENER_BOOL_CHANGE => json!({
            "id": a.id(),
            "type": "setBool",
            "inputId": a.reference(props::INPUT_ID),
            "change": value_json(a, props::BOOL_CHANGE),
        }),
        types::LISTENER_NUMBER_CHANGE => json!({
            "id": a.id(),
            "type": "setNumber",
            "inputId": a.reference(props::INPUT_ID),
            "value": float_json(a, props::VALUE),
        }),
        types::LISTENER_TRIGGER_CHANGE => json!({
            "id": a.id(),
            "type": "fireTrigger",
            "inputId": a.reference(props::INPUT_ID),
        }),
        types::LISTENER_FIRE_EVENT => json!({
            "id": a.id(),
            "type": "fireEvent",
            "eventId": a.reference(props::EVENT_ID),
        }),
        _ => return None,
    })
}
