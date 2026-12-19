//! `build_interaction`: a toggle, hover or press state machine in one undoable step: a bool input,
//! pointer listeners on the target, interruptible transitions both ways, and an optional loop layer.

use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::{EditError, Editor};

use super::{ToolResult, args, refs};

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Toggle,
    Hover,
    Press,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InteractionArgs {
    kind: Kind,
    target_id: u32,
    on_animation_id: u32,
    off_animation_id: u32,
    /// The pose at load; without it the machine starts by playing `offAnimationId`.
    rest_animation_id: Option<u32>,
    /// Plays on a second layer while the input is true (twinkle, glow pulse).
    loop_animation_id: Option<u32>,
    name: Option<String>,
    input_name: Option<String>,
    transition_duration: Option<f32>,
}

fn apply(editor: &mut Editor, commands: Json) -> Result<Json, EditError> {
    match refs::apply_commands_with_refs(editor, &json!({ "commands": commands }))? {
        ToolResult::Json(value) => Ok(value),
        ToolResult::Png(_) => Err(EditError::BadQuery("unexpected image".into())),
    }
}

fn reference(out: &Json, name: &str) -> Result<u32, EditError> {
    out["refs"][name]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
        .ok_or_else(|| EditError::BadQuery(format!("missing {name}")))
}

/// The Entry state of `layer`, which every StateMachineLayer is created with.
fn entry_state(editor: &Editor, machine: u32, layer: u32) -> Result<u32, EditError> {
    let machines = crate::sm_query::state_machines(&editor.doc);
    let entry = machines
        .as_array()
        .and_then(|list| list.iter().find(|m| m["id"] == machine))
        .and_then(|m| {
            m["layers"]
                .as_array()?
                .iter()
                .find(|l| l["id"] == layer)
                .cloned()
        })
        .and_then(|l| {
            l["states"]
                .as_array()?
                .iter()
                .find(|s| s["kind"] == "entry")
                .cloned()
        })
        .and_then(|s| s["id"].as_u64())
        .and_then(|id| u32::try_from(id).ok());
    entry.ok_or_else(|| EditError::BadQuery(format!("layer {layer} has no entry state")))
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: InteractionArgs = args(value)?;
    let duration = input.transition_duration.unwrap_or(0.08);
    if !duration.is_finite() || !(0.0..=2.0).contains(&duration) {
        return Err(EditError::BadQuery(
            "transitionDuration must be within 0..=2 seconds".into(),
        ));
    }
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = build(editor, &input, duration);
    match (needs_tx, &result) {
        (true, Ok(_)) => editor.commit()?,
        (true, Err(_)) => {
            let _ = editor.rollback();
        }
        (false, _) => {}
    }
    result.map(ToolResult::Json)
}

fn build(editor: &mut Editor, input: &InteractionArgs, duration: f32) -> Result<Json, EditError> {
    let default_input = match input.kind {
        Kind::Toggle => "on",
        Kind::Hover => "hover",
        Kind::Press => "pressed",
    };
    let mut setup = vec![
        json!({"op": "addStateMachine", "ref": "$sm", "name": input.name.as_deref().unwrap_or("Interaction")}),
        json!({"op": "addInput", "ref": "$on", "stateMachineId": "$sm", "kind": "bool",
            "name": input.input_name.as_deref().unwrap_or(default_input)}),
    ];
    if input.loop_animation_id.is_some() {
        setup
            .push(json!({"op": "addLayer", "ref": "$fx", "stateMachineId": "$sm", "name": "Loop"}));
        // An animation state needs an animation: the loop layer idles on an empty one.
        setup.push(
            json!({"op": "addAnimation", "ref": "$idleAnim", "name": "Loop idle", "duration": 0.1}),
        );
    }
    let made = apply(editor, Json::Array(setup))?;
    let machine = reference(&made, "$sm")?;
    let on = reference(&made, "$on")?;
    let main = crate::sm_query::state_machines(&editor.doc)
        .as_array()
        .and_then(|list| list.iter().find(|m| m["id"] == machine))
        .and_then(|m| m["layers"][0]["id"].as_u64())
        .and_then(|id| u32::try_from(id).ok())
        .ok_or_else(|| EditError::BadQuery("state machine has no layer".into()))?;
    let entry = entry_state(editor, machine, main)?;

    let when = |transition: &str, value: bool| {
        json!({"op": "addCondition", "transitionId": transition, "inputId": on,
            "operator": if value { "equal" } else { "notEqual" }})
    };
    let edge = |name: &str, from: &str, to: &str| json!({"op": "addTransition", "ref": name, "fromId": from, "toId": to, "duration": duration, "interruptible": true});
    let mut cmds = vec![
        json!({"op": "addState", "ref": "$off", "layerId": main, "kind": "animation", "x": 0, "y": 160, "animationId": input.off_animation_id}),
        json!({"op": "addState", "ref": "$onState", "layerId": main, "kind": "animation", "x": 240, "y": 160, "animationId": input.on_animation_id}),
        edge("$toOn", "$off", "$onState"),
        when("$toOn", true),
        edge("$toOff", "$onState", "$off"),
        when("$toOff", false),
    ];
    match input.rest_animation_id {
        Some(rest) => cmds.extend([
            json!({"op": "addState", "ref": "$rest", "layerId": main, "kind": "animation", "x": 0, "y": 0, "animationId": rest}),
            json!({"op": "addTransition", "fromId": entry, "toId": "$rest"}),
            edge("$restToOn", "$rest", "$onState"),
            when("$restToOn", true),
        ]),
        None => cmds.push(json!({"op": "addTransition", "fromId": entry, "toId": "$off"})),
    }
    let listeners: &[(&str, &str)] = match input.kind {
        Kind::Toggle => &[("down", "toggle")],
        Kind::Hover => &[("enter", "setTrue"), ("exit", "setFalse")],
        Kind::Press => &[
            ("down", "setTrue"),
            ("up", "setFalse"),
            ("exit", "setFalse"),
        ],
    };
    for (event, change) in listeners {
        cmds.push(json!({"op": "addListener", "stateMachineId": machine, "targetId": input.target_id, "pointerEvent": event,
            "actions": [{"type": "setBool", "inputId": on, "change": change}]}));
    }
    let mut loop_layer = None;
    if let Some(looped) = input.loop_animation_id {
        let fx = reference(&made, "$fx")?;
        let fx_entry = entry_state(editor, machine, fx)?;
        let idle = reference(&made, "$idleAnim")?;
        loop_layer = Some(fx);
        cmds.extend([
            json!({"op": "addState", "ref": "$idle", "layerId": fx, "kind": "animation", "x": 0, "y": 160, "animationId": idle}),
            json!({"op": "addState", "ref": "$loop", "layerId": fx, "kind": "animation", "x": 240, "y": 160, "animationId": looped}),
            json!({"op": "addTransition", "fromId": fx_entry, "toId": "$idle"}),
            edge("$loopOn", "$idle", "$loop"),
            when("$loopOn", true),
            edge("$loopOff", "$loop", "$idle"),
            when("$loopOff", false),
        ]);
    }
    let built = apply(editor, Json::Array(cmds))?;
    let state = |name: &str| reference(&built, name).ok();
    Ok(json!({
        "stateMachineId": machine,
        "inputId": on,
        "layers": {"main": main, "loop": loop_layer},
        "states": {"off": state("$off"), "on": state("$onState"), "rest": state("$rest"), "loop": state("$loop")},
    }))
}
