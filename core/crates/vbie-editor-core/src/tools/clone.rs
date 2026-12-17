//! Budgeted `clone_subtree` agent tool with typed and by-name property overrides.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::{Command, EditError, Editor, Key, NewObject, clip};

use super::{ToolResult, args};

pub const MAX_CLONE_COUNT: usize = 32;
pub const MAX_CLONE_NODES: usize = 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CloneOverride {
    name: Option<String>,
    x: Option<f32>,
    y: Option<f32>,
    scale_x: Option<f32>,
    scale_y: Option<f32>,
    rotation: Option<f32>,
    opacity: Option<f32>,
    text: Option<String>,
    fill_color: Option<String>,
    stroke_color: Option<String>,
    effect_color: Option<String>,
    by_name: Option<BTreeMap<String, BTreeMap<String, Json>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CloneSubtreeArg {
    source_id: u32,
    parent_id: Option<u32>,
    count: usize,
    #[serde(default)]
    overrides: Vec<CloneOverride>,
}

fn count_objects(obj: &NewObject) -> usize {
    1 + obj.children.iter().map(count_objects).sum::<usize>()
}

fn type_is(obj: &NewObject, expected: &str) -> bool {
    matches!(&obj.type_name, Key::Name(name) if name == expected)
}

fn strip_ids_and_remap(obj: &mut NewObject, next_id: &mut u32) -> Result<u32, EditError> {
    let id = *next_id;
    *next_id = id
        .checked_add(1)
        .ok_or_else(|| EditError::BadCommand("exhausted object ID space".into()))?;
    obj.id = Some(id);
    obj.parent_id = None;
    for child in &mut obj.children {
        strip_ids_and_remap(child, next_id)?;
    }
    Ok(id)
}

fn set_first_text_run(obj: &mut NewObject, text: &str) -> bool {
    if type_is(obj, "TextRun") {
        obj.props.insert("text".into(), json!(text));
        return true;
    }
    for child in &mut obj.children {
        if set_first_text_run(child, text) {
            return true;
        }
    }
    false
}

fn set_first_paint_color(obj: &mut NewObject, paint_type: &str, color: &str) -> bool {
    if type_is(obj, paint_type) {
        for child in &mut obj.children {
            if type_is(child, "SolidColor") {
                child.props.insert("color".into(), json!(color));
                return true;
            }
        }
    }
    for child in &mut obj.children {
        if set_first_paint_color(child, paint_type, color) {
            return true;
        }
    }
    false
}

fn set_effect_colors(obj: &mut NewObject, color: &str) -> usize {
    let mut hits = 0;
    let has_effect = obj
        .props
        .get("effectMode")
        .and_then(Json::as_str)
        .is_some_and(|m| m != "none");
    if has_effect {
        obj.props.insert("effectColor".into(), json!(color));
        hits += 1;
    }
    for child in &mut obj.children {
        hits += set_effect_colors(child, color);
    }
    hits
}

fn apply_by_name(obj: &mut NewObject, by_name: &BTreeMap<String, BTreeMap<String, Json>>) {
    if let Some(name) = obj.props.get("name").and_then(Json::as_str)
        && let Some(updates) = by_name.get(name)
    {
        for (key, value) in updates {
            if key == "text"
                && type_is(obj, "Text")
                && let Some(s) = value.as_str()
            {
                set_first_text_run(obj, s);
            } else {
                obj.props.insert(key.clone(), value.clone());
            }
        }
    }
    for child in &mut obj.children {
        apply_by_name(child, by_name);
    }
}

fn apply_override(root: &mut NewObject, ov: &CloneOverride) {
    if let Some(name) = &ov.name {
        root.props.insert("name".into(), json!(name));
    }
    if let Some(x) = ov.x {
        root.props.insert("x".into(), json!(x));
    }
    if let Some(y) = ov.y {
        root.props.insert("y".into(), json!(y));
    }
    if let Some(sx) = ov.scale_x {
        root.props.insert("scaleX".into(), json!(sx));
    }
    if let Some(sy) = ov.scale_y {
        root.props.insert("scaleY".into(), json!(sy));
    }
    if let Some(rot) = ov.rotation {
        root.props.insert("rotation".into(), json!(rot));
    }
    if let Some(op) = ov.opacity {
        root.props.insert("opacity".into(), json!(op));
    }
    if let Some(text) = &ov.text {
        set_first_text_run(root, text);
    }
    if let Some(color) = &ov.fill_color {
        set_first_paint_color(root, "Fill", color);
    }
    if let Some(color) = &ov.stroke_color {
        set_first_paint_color(root, "Stroke", color);
    }
    if let Some(color) = &ov.effect_color
        && set_effect_colors(root, color) == 0
    {
        root.props.insert("effectColor".into(), json!(color));
    }
    if let Some(by_name) = &ov.by_name {
        apply_by_name(root, by_name);
    }
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: CloneSubtreeArg = args(value)?;
    if input.count == 0 {
        return Err(EditError::BadCommand(
            "clone_subtree count must be between 1 and 32".into(),
        ));
    }
    if input.count > MAX_CLONE_COUNT {
        return Err(EditError::BadQuery(format!(
            "clone_subtree count exceeds {MAX_CLONE_COUNT}"
        )));
    }
    if input.overrides.len() > input.count {
        return Err(EditError::BadCommand(
            "clone_subtree overrides length cannot exceed count".into(),
        ));
    }
    let source = editor
        .doc
        .get(input.source_id)
        .ok_or(EditError::UnknownId(input.source_id))?;
    let target_parent = input
        .parent_id
        .or_else(|| source.parent_id())
        .ok_or_else(|| EditError::BadCommand("clone_subtree target parent is required".into()))?;
    let mut copied = clip::copy(&editor.doc, &[], &[input.source_id], false)?;
    let Some(template) = copied.pop() else {
        return Err(EditError::UnknownId(input.source_id));
    };
    let subtree_nodes = count_objects(&template);
    let total_nodes = input
        .count
        .checked_mul(subtree_nodes)
        .ok_or_else(|| EditError::BadCommand("clone_subtree exceeds 1024 node budget".into()))?;
    if total_nodes > MAX_CLONE_NODES {
        return Err(EditError::BadCommand(format!(
            "clone_subtree would create {total_nodes} objects, exceeding the {MAX_CLONE_NODES} node budget"
        )));
    }

    let mut next_id = editor.doc.next_id();
    let mut cmds = Vec::with_capacity(input.count);
    let mut roots = Vec::with_capacity(input.count);
    for i in 0..input.count {
        let mut clone = template.clone();
        let root_id = strip_ids_and_remap(&mut clone, &mut next_id)?;
        clone.parent_id = Some(target_parent);
        if let Some(ov) = input.overrides.get(i) {
            apply_override(&mut clone, ov);
        }
        roots.push(root_id);
        cmds.push(Command::Create {
            object: clone,
            index: None,
        });
    }
    editor.apply(&cmds)?;
    Ok(ToolResult::Json(json!({
        "roots": roots,
        "createdCount": total_nodes,
        "nextFreeId": editor.doc.next_id(),
    })))
}
