//! Shared agent tool execution. Each operation delegates to the validated Editor API.

mod edit;
mod schema;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value as Json, json};
use std::collections::HashSet;

use crate::{EditError, Editor, Query};

pub use schema::tool_definitions;

/// Limits the memory that parsing a tool argument can duplicate. Hosts also cap raw request bytes.
pub const MAX_TOOL_ARG_BYTES: usize = 1024 * 1024;
const MAX_TOOL_ARG_DEPTH: usize = 64;
const MAX_TOOL_ARRAY_ITEMS: usize = 1024;

/// A tool returns structured JSON or PNG bytes; hosts choose their own wire encoding.
#[derive(Debug, PartialEq)]
pub enum ToolResult {
    Json(Json),
    Png(Vec<u8>),
}

fn args<T: DeserializeOwned>(value: &Json) -> Result<T, EditError> {
    serde_json::from_value(value.clone()).map_err(|error| EditError::BadQuery(error.to_string()))
}

fn bounded(value: &Json, depth: usize, remaining: &mut usize) -> Result<(), EditError> {
    if depth > MAX_TOOL_ARG_DEPTH {
        return Err(EditError::BadQuery("tool arguments are too deep".into()));
    }
    // Each Value and map entry has allocation overhead beyond its serialized bytes.
    let charge = 32usize.saturating_add(match value {
        Json::String(s) => s.len(),
        _ => 0,
    });
    *remaining = remaining
        .checked_sub(charge)
        .ok_or_else(|| EditError::BadQuery("tool arguments exceed 1 MiB".into()))?;
    match value {
        Json::Array(items) => {
            if items.len() > MAX_TOOL_ARRAY_ITEMS {
                return Err(EditError::BadQuery("tool array exceeds 1024 items".into()));
            }
            for item in items {
                bounded(item, depth + 1, remaining)?;
            }
        }
        Json::Object(entries) => {
            for (key, item) in entries {
                *remaining = remaining
                    .checked_sub(key.len().saturating_add(32))
                    .ok_or_else(|| EditError::BadQuery("tool arguments exceed 1 MiB".into()))?;
                bounded(item, depth + 1, remaining)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn query(editor: &mut Editor, name: &str, value: &Json) -> Result<ToolResult, EditError> {
    let mut object = value
        .as_object()
        .cloned()
        .ok_or_else(|| EditError::BadQuery("tool arguments must be an object".into()))?;
    if object.contains_key("query") {
        return Err(EditError::BadQuery("query is not a tool argument".into()));
    }
    object.insert("query".into(), json!(name));
    let parsed: Query = args(&Json::Object(object))?;
    editor.query(&parsed).map(ToolResult::Json)
}

fn empty(value: &Json) -> Result<(), EditError> {
    if value.as_object().is_some_and(serde_json::Map::is_empty) {
        Ok(())
    } else {
        Err(EditError::BadQuery(
            "tool expects an empty argument object".into(),
        ))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArg {
    id: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameArgs {
    animation: Option<u32>,
    #[serde(default)]
    time: f32,
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StripArgs {
    animation: Option<u32>,
    #[serde(default)]
    from: f32,
    #[serde(default)]
    to: f32,
    count: u32,
    width: u32,
    height: u32,
}

/// Executes one named tool against an Editor. `selection` is supplied by the host UI/MCP session.
pub fn call_tool(
    editor: &mut Editor,
    name: &str,
    value: &Json,
    selection: &[u32],
) -> Result<ToolResult, EditError> {
    let mut remaining = MAX_TOOL_ARG_BYTES;
    bounded(value, 0, &mut remaining)?;
    match name {
        "get_document_summary" => query(editor, "summary", value),
        "get_selection" => {
            empty(value)?;
            if selection.len() > 1024 {
                return Err(EditError::BadQuery("selection exceeds 1024 IDs".into()));
            }
            let valid: HashSet<u32> = editor
                .document()
                .objects
                .iter()
                .map(|object| object.id())
                .collect();
            let selected: Vec<u32> = selection
                .iter()
                .copied()
                .filter(|id| valid.contains(id))
                .collect();
            Ok(ToolResult::Json(json!({"ids": selected})))
        }
        "query_nodes" => query(editor, "queryNodes", value),
        "get_animation" => {
            let id = args::<IdArg>(value)?.id;
            let ToolResult::Json(list) = query(editor, "animations", &json!({}))? else {
                return Err(EditError::BadQuery("animations query was not JSON".into()));
            };
            let item = list
                .as_array()
                .and_then(|items| items.iter().find(|item| item["id"] == id));
            item.cloned()
                .map(ToolResult::Json)
                .ok_or(EditError::NotAnimation(id))
        }
        "get_state_machines" => query(editor, "stateMachines", value),
        "get_rig" => query(editor, "rig", value),
        "render_frame" => {
            let input: FrameArgs = args(value)?;
            editor
                .render_frame(input.animation, input.time, input.width, input.height)
                .map(ToolResult::Png)
        }
        "render_strip" => {
            let input: StripArgs = args(value)?;
            editor
                .render_strip(
                    input.animation,
                    input.from,
                    input.to,
                    input.count,
                    input.width,
                    input.height,
                )
                .map(ToolResult::Png)
        }
        "apply_commands"
        | "create_shape"
        | "set_property"
        | "add_keyframes"
        | "set_interpolation"
        | "create_state_machine"
        | "add_transition" => edit::call(editor, name, value),
        "validate" => query(editor, "validate", value),
        "perf_report" => query(editor, "perfReport", value),
        _ => Err(EditError::BadQuery(format!("unknown tool {name}"))),
    }
}
