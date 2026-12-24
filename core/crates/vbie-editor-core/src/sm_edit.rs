//! Structure compound commands for state machines, layers, states, inputs,
//! listeners and events.

use crate::command::{InputKind, ListenerAction, NewObject, StateKind};
use crate::compound::{Expansion, flatten, next_name, node};
use crate::keyframe::{animation, create, finite};
use crate::query::{active_artboard, is_node};
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use vbie_format::Object;
use vbie_schema::types;

/// The StateMachine at or above `id`.
pub(crate) fn machine_of(doc: &EditDocument, id: u32) -> Option<u32> {
    std::iter::once(doc.get(id)?)
        .chain(doc.ancestors(id))
        .find(|o| o.type_key == types::STATE_MACHINE)
        .map(Object::id)
}

fn state_machine(doc: &EditDocument, id: u32) -> Result<&Object, EditError> {
    let o = existing(doc, id)?;
    if o.type_key == types::STATE_MACHINE {
        Ok(o)
    } else {
        Err(EditError::NotStateMachine(id))
    }
}

fn check_input(
    doc: &EditDocument,
    sm_id: u32,
    input_id: u32,
    expected_type: u16,
    label: &str,
) -> Result<(), EditError> {
    let valid = doc
        .get(input_id)
        .is_some_and(|o| o.type_key == expected_type && machine_of(doc, input_id) == Some(sm_id));
    if valid {
        Ok(())
    } else {
        Err(EditError::BadCommand(format!(
            "input {input_id} is not a {label} input of this state machine"
        )))
    }
}

fn default_states() -> Vec<NewObject> {
    vec![
        node("EntryState", json!({ "x": 80, "y": 60 }), Vec::new()),
        node("AnyState", json!({ "x": 80, "y": 160 }), Vec::new()),
        node("ExitState", json!({ "x": 560, "y": 60 }), Vec::new()),
    ]
}

pub(crate) fn add_state_machine(
    doc: &EditDocument,
    name: Option<&str>,
) -> Result<Expansion, EditError> {
    let sm_name = name.map_or_else(|| next_name(doc, "State Machine"), str::to_owned);
    let layer_name = next_name(doc, "Layer");
    let layer = node(
        "StateMachineLayer",
        json!({ "name": layer_name }),
        default_states(),
    );
    let sm = node("StateMachine", json!({ "name": sm_name }), vec![layer]);
    flatten(doc, &sm, None)
}

pub(crate) fn add_layer(
    doc: &EditDocument,
    sm_id: u32,
    name: Option<&str>,
) -> Result<Expansion, EditError> {
    state_machine(doc, sm_id)?;
    let layer_name = name.map_or_else(|| next_name(doc, "Layer"), str::to_owned);
    let mut layer = node(
        "StateMachineLayer",
        json!({ "name": layer_name }),
        default_states(),
    );
    layer.parent_id = Some(sm_id);
    flatten(doc, &layer, None)
}

fn kind_name(kind: StateKind) -> &'static str {
    match kind {
        StateKind::Entry => "entry",
        StateKind::Any => "any",
        StateKind::Exit => "exit",
        StateKind::Animation => "animation",
        StateKind::Blend1D => "blend1D",
    }
}

pub(crate) fn add_state(
    doc: &EditDocument,
    layer_id: u32,
    kind: StateKind,
    x: f32,
    y: f32,
    animation_id: Option<u32>,
    input_id: Option<u32>,
) -> Result<Expansion, EditError> {
    let layer = existing(doc, layer_id)?;
    if layer.type_key != types::STATE_MACHINE_LAYER {
        return Err(EditError::BadCommand(format!(
            "object {layer_id} is not a state machine layer"
        )));
    }
    let sm_id = machine_of(doc, layer_id).ok_or_else(|| {
        EditError::BadCommand(format!("object {layer_id} is not in a state machine"))
    })?;
    let mut p = Map::new();
    p.insert("x".into(), finite("x", x)?);
    p.insert("y".into(), finite("y", y)?);

    let k_str = kind_name(kind);
    if kind != StateKind::Animation && animation_id.is_some() {
        return Err(EditError::BadCommand(format!(
            "animationId does not apply to {k_str} states"
        )));
    }
    if kind == StateKind::Animation && animation_id.is_none() {
        return Err(EditError::BadCommand(
            "animationId is required for animation states".into(),
        ));
    }
    if kind != StateKind::Blend1D && input_id.is_some() {
        return Err(EditError::BadCommand(format!(
            "inputId does not apply to {k_str} states"
        )));
    }
    if kind == StateKind::Blend1D && input_id.is_none() {
        return Err(EditError::BadCommand(
            "inputId is required for blend1D states".into(),
        ));
    }

    let (type_name, fixed_type) = match kind {
        StateKind::Entry => ("EntryState", Some(types::ENTRY_STATE)),
        StateKind::Any => ("AnyState", Some(types::ANY_STATE)),
        StateKind::Exit => ("ExitState", Some(types::EXIT_STATE)),
        StateKind::Animation => ("AnimationState", None),
        StateKind::Blend1D => ("BlendState1D", None),
    };
    if let Some(ft) = fixed_type {
        let has = doc
            .children(Some(layer_id))
            .into_iter()
            .any(|c| doc.get(c).is_some_and(|o| o.type_key == ft));
        if has {
            return Err(EditError::BadCommand(format!(
                "the layer already has an {k_str} state"
            )));
        }
    }
    if let Some(anim_id) = animation_id {
        animation(doc, anim_id)?;
        p.insert("animationId".into(), json!(anim_id));
    }
    if let Some(inp_id) = input_id {
        check_input(doc, sm_id, inp_id, types::NUMBER_INPUT, "number")?;
        p.insert("inputId".into(), json!(inp_id));
    }
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create(type_name, id, Some(layer_id), Json::Object(p))],
        roots: vec![id],
    })
}

pub(crate) fn add_input(
    doc: &EditDocument,
    sm_id: u32,
    kind: InputKind,
    name: Option<&str>,
    value: Option<&Json>,
) -> Result<Expansion, EditError> {
    state_machine(doc, sm_id)?;
    let base = match kind {
        InputKind::Bool => "Bool",
        InputKind::Number => "Number",
        InputKind::Trigger => "Trigger",
    };
    let input_name = name.map_or_else(|| next_name(doc, base), str::to_owned);
    let mut p = Map::new();
    p.insert("name".into(), json!(input_name));
    let type_name = match kind {
        InputKind::Bool => {
            if let Some(v) = value {
                let b = v.as_bool().ok_or(EditError::WrongKind {
                    key: "value",
                    expected: "boolean",
                })?;
                p.insert("boolValue".into(), json!(b));
            }
            "BoolInput"
        }
        InputKind::Number => {
            if let Some(v) = value {
                let n = v.as_f64().ok_or(EditError::WrongKind {
                    key: "value",
                    expected: "number",
                })? as f32;
                p.insert("value".into(), finite("value", n)?);
            } else {
                p.insert("value".into(), json!(0));
            }
            "NumberInput"
        }
        InputKind::Trigger => {
            if value.is_some() {
                return Err(EditError::BadCommand(
                    "a trigger input takes no value".into(),
                ));
            }
            "TriggerInput"
        }
    };
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create(type_name, id, Some(sm_id), Json::Object(p))],
        roots: vec![id],
    })
}

fn action_node(
    doc: &EditDocument,
    sm_id: u32,
    action: &ListenerAction,
) -> Result<NewObject, EditError> {
    Ok(match action {
        ListenerAction::SetBool { input_id, change } => {
            check_input(doc, sm_id, *input_id, types::BOOL_INPUT, "bool")?;
            let mut p = Map::new();
            p.insert("inputId".into(), json!(input_id));
            if let Some(c) = change {
                p.insert("boolChange".into(), json!(c));
            }
            node("ListenerBoolChange", Json::Object(p), Vec::new())
        }
        ListenerAction::SetNumber { input_id, value } => {
            check_input(doc, sm_id, *input_id, types::NUMBER_INPUT, "number")?;
            let mut p = Map::new();
            p.insert("inputId".into(), json!(input_id));
            p.insert("value".into(), finite("value", *value)?);
            node("ListenerNumberChange", Json::Object(p), Vec::new())
        }
        ListenerAction::FireTrigger { input_id } => {
            check_input(doc, sm_id, *input_id, types::TRIGGER_INPUT, "trigger")?;
            node(
                "ListenerTriggerChange",
                json!({ "inputId": input_id }),
                Vec::new(),
            )
        }
        ListenerAction::FireEvent { event_id } => {
            if !doc
                .get(*event_id)
                .is_some_and(|o| o.type_key == types::EVENT)
            {
                return Err(EditError::BadCommand(format!(
                    "object {event_id} is not an event"
                )));
            }
            node(
                "ListenerFireEvent",
                json!({ "eventId": event_id }),
                Vec::new(),
            )
        }
    })
}

pub(crate) fn add_listener(
    doc: &EditDocument,
    sm_id: u32,
    target_id: u32,
    pointer_event: Option<&str>,
    actions: &[ListenerAction],
) -> Result<Expansion, EditError> {
    state_machine(doc, sm_id)?;
    let target = existing(doc, target_id)?;
    let board = active_artboard(doc).map(Object::id);
    if !is_node(target) || !doc.ancestors(target_id).any(|a| Some(a.id()) == board) {
        return Err(EditError::BadCommand(format!(
            "object {target_id} is not a Shape, Group, Image or Text of the active artboard"
        )));
    }
    let children: Vec<NewObject> = actions
        .iter()
        .map(|a| action_node(doc, sm_id, a))
        .collect::<Result<_, _>>()?;
    let mut p = Map::new();
    p.insert("targetId".into(), json!(target_id));
    if let Some(pe) = pointer_event {
        p.insert("pointerEvent".into(), json!(pe));
    }
    let mut listener = node("Listener", Json::Object(p), children);
    listener.parent_id = Some(sm_id);
    flatten(doc, &listener, None)
}

pub(crate) fn add_listener_action(
    doc: &EditDocument,
    listener_id: u32,
    action: &ListenerAction,
) -> Result<Expansion, EditError> {
    let l = existing(doc, listener_id)?;
    if l.type_key != types::LISTENER {
        return Err(EditError::BadCommand(format!(
            "object {listener_id} is not a listener"
        )));
    }
    let sm_id = machine_of(doc, listener_id).ok_or_else(|| {
        EditError::BadCommand(format!("object {listener_id} is not in a state machine"))
    })?;
    let mut n = action_node(doc, sm_id, action)?;
    n.parent_id = Some(listener_id);
    flatten(doc, &n, None)
}

pub(crate) fn add_event(
    doc: &EditDocument,
    name: Option<&str>,
    payload: Option<&str>,
) -> Result<Expansion, EditError> {
    let event_name = name.map_or_else(|| next_name(doc, "Event"), str::to_owned);
    let mut p = Map::new();
    p.insert("name".into(), json!(event_name));
    if let Some(pl) = payload {
        p.insert("payload".into(), json!(pl));
    }
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create("Event", id, None, Json::Object(p))],
        roots: vec![id],
    })
}
