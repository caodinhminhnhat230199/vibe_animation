//! Shared agent tool execution. Each operation delegates to the validated Editor API.

mod arrange;
mod brush;
mod clone;
mod draw;
mod edit;
mod flipbook;
mod follow;
mod interaction;
mod layout;
mod mesh;
mod morph;
mod motion;
mod motion_char;
mod motion_fx;
mod particles;
mod pixels;
mod quality;
mod quality_metrics;
mod reference;
mod refs;
mod repeat;
mod schema;
mod sm_render;
mod surface;
mod verify_motion;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value as Json, json};
use std::collections::HashSet;

use crate::{EditDocument, EditError, Editor, Interpolation, Key, Query};

pub(super) const DEFAULT_TOOL_INTERPOLATION: Interpolation = Interpolation::Cubic {
    x1: 0.42,
    y1: 0.0,
    x2: 0.58,
    y2: 1.0,
};

pub(super) fn keyframe_exists(
    doc: &EditDocument,
    animation_id: u32,
    object_id: u32,
    key: &Key,
    time: f32,
) -> bool {
    let Ok(def) = crate::resolve::prop_of(key) else {
        return false;
    };
    if !time.is_finite() {
        return false;
    }
    doc.children(Some(animation_id)).into_iter().any(|kp_id| {
        doc.get(kp_id).is_some_and(|kp| {
            kp.type_key == vbie_schema::types::KEYED_PROPERTY
                && kp.reference(vbie_schema::props::OBJECT_ID) == Some(object_id)
                && kp.get(vbie_schema::props::PROPERTY)
                    == Some(&vbie_format::Value::Uint(def.key.into()))
                && doc.children(Some(kp_id)).into_iter().any(|kf_id| {
                    doc.get(kf_id).is_some_and(|kf| {
                        crate::keyframe::is_keyframe(kf)
                            && crate::keyframe::same_time(
                                crate::doc::float_or_default(kf, vbie_schema::props::TIME),
                                time,
                            )
                    })
                })
        })
    })
}

/// Runs `edit` as one undo step; inside an open transaction it joins that one.
fn atomic<T>(
    editor: &mut Editor,
    edit: impl FnOnce(&mut Editor) -> Result<T, EditError>,
) -> Result<T, EditError> {
    if editor.in_transaction() {
        return edit(editor);
    }
    editor.begin()?;
    match edit(editor) {
        Ok(out) => editor.commit().map(|()| out),
        Err(e) => {
            let _ = editor.rollback();
            Err(e)
        }
    }
}

/// Applies `commands` as one batch: all of them or none, also inside an open transaction. Returns the created ids.
fn apply_all(editor: &mut Editor, commands: Vec<Json>) -> Result<Vec<u32>, EditError> {
    let commands: Vec<crate::Command> = serde_json::from_value(Json::Array(commands))
        .map_err(|e| EditError::BadCommand(e.to_string()))?;
    editor.apply(&commands)
}

pub use reference::{call_reference_tool, is_reference_tool};
pub use schema::tool_definitions;

/// Limits the memory that parsing a tool argument can duplicate. Hosts also cap raw request bytes.
pub const MAX_TOOL_ARG_BYTES: usize = 1024 * 1024;
const MAX_TOOL_ARG_DEPTH: usize = 64;
const MAX_TOOL_ARRAY_ITEMS: usize = 1024;
const MAX_TOOL_SVG_BYTES: usize = 64 * 1024;
const MAX_TOOL_SVG_ELEMENTS: u32 = 1024;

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
    to: Option<f32>,
    count: u32,
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SvgArgs {
    svg: String,
    name: String,
    #[serde(default)]
    at: [f32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FigmaArgs {
    json: String,
    name: String,
    #[serde(default)]
    at: [f32; 2],
}

fn import_figma(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: FigmaArgs = args(value)?;
    let (id, report) = editor.apply_figma(&input.json, &input.name, input.at)?;
    Ok(ToolResult::Json(json!({"id": id, "report": report})))
}

fn import_svg(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: SvgArgs = args(value)?;
    if input.svg.len() > MAX_TOOL_SVG_BYTES {
        return Err(EditError::BadSvg("agent SVG exceeds 64 KiB".into()));
    }
    let xml = usvg::roxmltree::Document::parse_with_options(
        &input.svg,
        usvg::roxmltree::ParsingOptions {
            nodes_limit: MAX_TOOL_SVG_ELEMENTS,
            ..Default::default()
        },
    )
    .map_err(|error| EditError::BadSvg(error.to_string()))?;
    // The model can produce explicit paths; references can expand before the importer counts them.
    if xml
        .descendants()
        .any(|node| node.has_tag_name(("http://www.w3.org/2000/svg", "use")))
    {
        return Err(EditError::BadSvg(
            "agent SVG cannot contain <use>; write the shapes explicitly".into(),
        ));
    }
    let (id, report) = editor.apply_svg(&input.svg, &input.name, input.at)?;
    Ok(ToolResult::Json(json!({"id": id, "report": report})))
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
            let end = input
                .animation
                .and_then(|id| editor.doc.get(id))
                .filter(|o| o.type_key == vbie_schema::types::ANIMATION)
                .map(|o| crate::doc::float_or_default(o, vbie_schema::props::DURATION));
            editor
                .render_strip(
                    input.animation,
                    input.from,
                    input.to.or(end).unwrap_or(input.from),
                    input.count,
                    input.width,
                    input.height,
                )
                .map(ToolResult::Png)
        }
        "import_svg" => import_svg(editor, value),
        "import_figma" => import_figma(editor, value),
        "clone_subtree" => clone::call(editor, value),
        "measure_text" => layout::measure_text(editor, value),
        "get_visual_bounds" => layout::get_visual_bounds(editor, value),
        "layout_nodes" => layout::layout_nodes(editor, value),
        "render_state_machine" => sm_render::call(editor, value),
        "verify_motion" => verify_motion::call(editor, value),
        "build_interaction" => interaction::call(editor, value),
        "morph_path" => morph::call(editor, value),
        "repeat_node" => repeat::call(editor, value),
        "particle_burst" => particles::call(editor, value),
        "follow_through" => follow::call(editor, value),
        "motion_blur" => surface::motion_blur(editor, value),
        "sheen" => surface::sheen(editor, value),
        "animate_preset" => motion::call(editor, value),
        "apply_commands"
        | "create_shape"
        | "set_property"
        | "add_keyframes"
        | "set_interpolation"
        | "create_state_machine"
        | "add_transition" => edit::call(editor, name, value),
        "validate" => query(editor, "validate", value),
        "perf_report" => query(editor, "perfReport", value),
        "quality_report" => quality::call(editor, value, None),
        "mesh_image_part" => mesh::call(editor, value),
        "draw_pixels" => pixels::call(editor, value),
        "brush_stroke" => brush::call(editor, value),
        "place_icon" => draw::place_icon(editor, value),
        "draw_line" => draw::draw_line(editor, value),
        "arrange_nodes" => arrange::arrange_nodes(editor, value),
        "copy_style" => arrange::copy_style(editor, value),
        _ => Err(EditError::BadQuery(format!("unknown tool {name}"))),
    }
}
