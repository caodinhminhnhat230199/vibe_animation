//! Agent edit tools: small argument adapters into one atomic Editor command batch.

use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::{Command, EditError, Editor, Interpolation, Key, NewObject, ShapeKind};

use super::{ToolResult, args};

const MAX_BATCH_COMMANDS: usize = 256;

fn charge(remaining: &mut usize) -> Result<(), EditError> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or_else(|| EditError::BadCommand("tool batch exceeds 256 commands".into()))?;
    Ok(())
}

fn count_objects(objects: &[NewObject], remaining: &mut usize) -> Result<(), EditError> {
    for object in objects {
        charge(remaining)?;
        count_objects(&object.children, remaining)?;
    }
    Ok(())
}

fn count_commands(commands: &[Command], remaining: &mut usize) -> Result<(), EditError> {
    for command in commands {
        charge(remaining)?;
        match command {
            Command::Keyed { commands, .. } => count_commands(commands, remaining)?,
            Command::Create { object, .. } => count_objects(&object.children, remaining)?,
            Command::Paste { objects, .. } => count_objects(objects, remaining)?,
            _ => {}
        }
    }
    Ok(())
}

fn apply(editor: &mut Editor, commands: &[Command]) -> Result<ToolResult, EditError> {
    let mut remaining = MAX_BATCH_COMMANDS;
    count_commands(commands, &mut remaining)?;
    let created = editor.apply(commands)?;
    Ok(ToolResult::Json(json!({ "created": created })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ShapeArg {
    parent_id: u32,
    kind: ShapeKind,
    rect: [f32; 4],
    index: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PropertyArg {
    id: u32,
    key: Key,
    value: Json,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct KeyframeArg {
    id: u32,
    key: Key,
    time: f32,
    value: Json,
    #[serde(default)]
    interpolation: Option<Interpolation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct KeyframesArg {
    animation_id: u32,
    keyframes: Vec<KeyframeArg>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InterpolationArg {
    ids: Vec<u32>,
    interpolation: Interpolation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MachineArg {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TransitionArg {
    from_id: u32,
    to_id: u32,
    duration: Option<f32>,
    exit_time: Option<f32>,
    interruptible: Option<bool>,
}

pub(super) fn call(editor: &mut Editor, name: &str, value: &Json) -> Result<ToolResult, EditError> {
    match name {
        "apply_commands" => super::refs::apply_commands_with_refs(editor, value),
        "create_shape" => {
            let a: ShapeArg = args(value)?;
            apply(
                editor,
                &[Command::AddShape {
                    parent_id: a.parent_id,
                    kind: a.kind,
                    rect: a.rect,
                    index: a.index,
                }],
            )
        }
        "set_property" => {
            let a: PropertyArg = args(value)?;
            apply(
                editor,
                &[Command::Set {
                    id: a.id,
                    key: a.key,
                    value: a.value,
                }],
            )
        }
        "add_keyframes" => {
            let a: KeyframesArg = args(value)?;
            if a.keyframes.len() > MAX_BATCH_COMMANDS {
                return Err(EditError::BadCommand(
                    "tool batch exceeds 256 commands".into(),
                ));
            }
            let commands: Vec<Command> = a
                .keyframes
                .into_iter()
                .map(|keyframe| {
                    let interpolation = keyframe.interpolation.or_else(|| {
                        (!super::keyframe_exists(
                            &editor.doc,
                            a.animation_id,
                            keyframe.id,
                            &keyframe.key,
                            keyframe.time,
                        ))
                        .then_some(super::DEFAULT_TOOL_INTERPOLATION)
                    });
                    Command::SetKeyframe {
                        animation_id: a.animation_id,
                        id: keyframe.id,
                        key: keyframe.key,
                        time: keyframe.time,
                        value: keyframe.value,
                        interpolation,
                    }
                })
                .collect();
            apply(editor, &commands)
        }
        "set_interpolation" => {
            let a: InterpolationArg = args(value)?;
            if a.ids.len() > MAX_BATCH_COMMANDS {
                return Err(EditError::BadCommand("tool batch exceeds 256 IDs".into()));
            }
            apply(
                editor,
                &[Command::SetInterpolation {
                    ids: a.ids,
                    interpolation: a.interpolation,
                }],
            )
        }
        "create_state_machine" => {
            let a: MachineArg = args(value)?;
            apply(editor, &[Command::AddStateMachine { name: a.name }])
        }
        "add_transition" => {
            let a: TransitionArg = args(value)?;
            apply(
                editor,
                &[Command::AddTransition {
                    from_id: a.from_id,
                    to_id: a.to_id,
                    duration: a.duration,
                    exit_time: a.exit_time,
                    interruptible: a.interruptible,
                }],
            )
        }
        _ => Err(EditError::BadQuery(format!("unknown tool {name}"))),
    }
}
