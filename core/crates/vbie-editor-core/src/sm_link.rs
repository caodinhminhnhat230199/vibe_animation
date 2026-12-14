//! Link and event-key compound commands: `addTransition`, `addCondition`, `addEventKey`.

use crate::command::Command;
use crate::compound::Expansion;
use crate::doc::float_or_default as float;
use crate::keyframe::{animation, check_time, create, finite, is_event_key, same_time};
use crate::resolve::existing;
use crate::sm_edit::machine_of;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use vbie_schema::{props, types};

fn can_start_transition(type_key: u16) -> bool {
    matches!(
        type_key,
        types::ENTRY_STATE | types::ANY_STATE | types::ANIMATION_STATE | types::BLEND_STATE1D
    )
}

fn can_end_transition(type_key: u16) -> bool {
    matches!(
        type_key,
        types::ANIMATION_STATE | types::BLEND_STATE1D | types::EXIT_STATE
    )
}

pub(crate) fn add_transition(
    doc: &EditDocument,
    from_id: u32,
    to_id: u32,
    duration: Option<f32>,
    exit_time: Option<f32>,
    interruptible: Option<bool>,
) -> Result<Expansion, EditError> {
    let from = existing(doc, from_id)?;
    if !can_start_transition(from.type_key) {
        return Err(EditError::BadCommand(format!(
            "object {from_id} cannot start a transition"
        )));
    }
    let to = existing(doc, to_id)?;
    if !can_end_transition(to.type_key)
        || from.parent_id().is_none()
        || to.parent_id() != from.parent_id()
    {
        return Err(EditError::BadCommand(
            "a transition must end at an animation, blend or exit state of the same layer".into(),
        ));
    }
    let dur = duration.unwrap_or(0.0);
    finite("duration", dur)?;
    if dur < 0.0 {
        return Err(EditError::BadCommand(
            "duration must not be negative".into(),
        ));
    }
    let mut p = Map::new();
    p.insert("targetId".into(), json!(to_id));
    p.insert("duration".into(), json!(dur));
    if let Some(et) = exit_time {
        finite("exitTime", et)?;
        if et < 0.0 {
            return Err(EditError::BadCommand(
                "exitTime must not be negative".into(),
            ));
        }
        p.insert("exitTime".into(), json!(et));
    }
    if let Some(int) = interruptible {
        p.insert("interruptible".into(), json!(int));
    }
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create(
            "StateTransition",
            id,
            Some(from_id),
            Json::Object(p),
        )],
        roots: vec![id],
    })
}

pub(crate) fn add_condition(
    doc: &EditDocument,
    transition_id: u32,
    input_id: u32,
    operator: Option<&str>,
    value: Option<f32>,
) -> Result<Expansion, EditError> {
    let tr = existing(doc, transition_id)?;
    if tr.type_key != types::STATE_TRANSITION {
        return Err(EditError::BadCommand(format!(
            "object {transition_id} is not a transition"
        )));
    }
    let sm_id = machine_of(doc, transition_id);
    let inp = existing(doc, input_id)?;
    let is_input = matches!(
        inp.type_key,
        types::BOOL_INPUT | types::NUMBER_INPUT | types::TRIGGER_INPUT
    );
    if !is_input || sm_id.is_none() || machine_of(doc, input_id) != sm_id {
        return Err(EditError::BadCommand(format!(
            "input {input_id} is not an input of this state machine"
        )));
    }
    let mut p = Map::new();
    p.insert("inputId".into(), json!(input_id));
    let type_name = match inp.type_key {
        types::TRIGGER_INPUT => {
            if operator.is_some() || value.is_some() {
                return Err(EditError::BadCommand(
                    "a trigger condition takes no operator or value".into(),
                ));
            }
            "TriggerCondition"
        }
        types::BOOL_INPUT => {
            if value.is_some() {
                return Err(EditError::BadCommand(
                    "a bool condition takes no value".into(),
                ));
            }
            if let Some(op) = operator {
                p.insert("op".into(), json!(op));
            }
            "BoolCondition"
        }
        _ => {
            if let Some(op) = operator {
                p.insert("op".into(), json!(op));
            }
            p.insert("value".into(), finite("value", value.unwrap_or(0.0))?);
            "NumberCondition"
        }
    };
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create(type_name, id, Some(transition_id), Json::Object(p))],
        roots: vec![id],
    })
}

pub(crate) fn add_event_key(
    doc: &EditDocument,
    animation_id: u32,
    event_id: u32,
    time: f32,
) -> Result<Expansion, EditError> {
    let duration = float(animation(doc, animation_id)?, props::DURATION);
    let ev = existing(doc, event_id)?;
    if ev.type_key != types::EVENT {
        return Err(EditError::BadCommand(format!(
            "object {event_id} is not an event"
        )));
    }
    let time = check_time(duration, time)?;
    let existing_key = doc.children(Some(animation_id)).into_iter().find(|&c| {
        doc.get(c).is_some_and(|o| {
            is_event_key(o)
                && o.reference(props::EVENT_ID) == Some(event_id)
                && same_time(float(o, props::TIME), time)
        })
    });
    if let Some(ek) = existing_key {
        return Ok(Expansion {
            cmds: Vec::<Command>::new(),
            roots: vec![ek],
        });
    }
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create(
            "EventKey",
            id,
            Some(animation_id),
            json!({ "eventId": event_id, "time": time }),
        )],
        roots: vec![id],
    })
}
