//! Symbolic `$ref` resolution and structured batch diagnostics for `apply_commands`.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value as Json, json};
use vbie_format::Value;
use vbie_schema::{Kind, prop_by_name, prop_def, props, type_def};

use crate::{Command, EditDocument, EditError, Editor};

use super::ToolResult;

const MAX_BATCH_COMMANDS: usize = 256;

const ID_FIELDS: &[&str] = &[
    "id",
    "parentId",
    "animationId",
    "stateMachineId",
    "layerId",
    "fromId",
    "toId",
    "transitionId",
    "inputId",
    "listenerId",
    "targetId",
    "eventId",
    "fontId",
    "pathId",
    "vertexId",
    "boneId",
];

const ID_ARRAY_FIELDS: &[&str] = &["ids", "boneIds"];

fn is_valid_ref(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2
        && bytes.len() <= 64
        && bytes[0] == b'$'
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
}

fn alloc_id(
    next_id: &mut u32,
    reserved: &mut HashSet<u32>,
    doc: &EditDocument,
) -> Result<u32, EditError> {
    let mut candidate = (*next_id).max(doc.next_id()).max(1);
    while reserved.contains(&candidate) || doc.get(candidate).is_some() {
        candidate = candidate
            .checked_add(1)
            .ok_or_else(|| EditError::BadCommand("exhausted object ID space".into()))?;
    }
    reserved.insert(candidate);
    *next_id = candidate.saturating_add(1);
    Ok(candidate)
}

fn collect_explicit_ids_in_object(obj: &Json, out: &mut HashSet<u32>) {
    let Some(map) = obj.as_object() else {
        return;
    };
    if let Some(id) = map
        .get("id")
        .and_then(Json::as_u64)
        .and_then(|v| u32::try_from(v).ok())
    {
        out.insert(id);
    }
    if let Some(children) = map.get("children").and_then(Json::as_array) {
        for child in children {
            collect_explicit_ids_in_object(child, out);
        }
    }
}

fn collect_explicit_ids_in_cmds(cmds: &[Json], out: &mut HashSet<u32>) {
    for cmd in cmds {
        let Some(map) = cmd.as_object() else {
            continue;
        };
        if let Some(object) = map.get("object") {
            collect_explicit_ids_in_object(object, out);
        }
        if let Some(objects) = map.get("objects").and_then(Json::as_array) {
            for object in objects {
                collect_explicit_ids_in_object(object, out);
            }
        }
        if let Some(nested) = map.get("commands").and_then(Json::as_array) {
            collect_explicit_ids_in_cmds(nested, out);
        }
    }
}

fn define_ref(
    name: &str,
    id: u32,
    refs: &mut HashMap<String, u32>,
    defined: &mut BTreeMap<String, u32>,
) -> Result<(), EditError> {
    if !is_valid_ref(name) {
        return Err(EditError::BadCommand(format!(
            "invalid symbolic ref {name:?}: expected $ followed by 1..63 [A-Za-z0-9_-]"
        )));
    }
    if refs.contains_key(name) {
        return Err(EditError::BadCommand(format!(
            "duplicate symbolic ref {name:?} in the same batch"
        )));
    }
    refs.insert(name.to_owned(), id);
    defined.insert(name.to_owned(), id);
    Ok(())
}

fn resolve_ref_value(val: &mut Json, refs: &HashMap<String, u32>) -> Result<(), EditError> {
    if let Some(s) = val.as_str()
        && s.starts_with('$')
    {
        let id = refs.get(s).copied().ok_or_else(|| {
            EditError::BadCommand(format!(
                "unknown symbolic ref {s:?}: define it in an earlier command or object"
            ))
        })?;
        *val = json!(id);
    }
    Ok(())
}

/// Only a property that points at an object takes a ref: a text may start with a "$", as a price does.
fn holds_id(key: &str) -> bool {
    prop_by_name(key).is_some_and(|p| p.kind == Kind::Id)
}

fn resolve_new_object(
    obj: &mut Json,
    refs: &mut HashMap<String, u32>,
    defined: &mut BTreeMap<String, u32>,
    next_id: &mut u32,
    reserved: &mut HashSet<u32>,
    doc: &EditDocument,
) -> Result<(), EditError> {
    let Some(map) = obj.as_object_mut() else {
        return Ok(());
    };
    let explicit_ref = match map.remove("ref") {
        Some(Json::String(s)) => Some(s),
        Some(_) => {
            return Err(EditError::BadCommand(
                "object \"ref\" must be a symbolic string like \"$node\"".into(),
            ));
        }
        None => None,
    };
    let id_ref = match map.get("id") {
        Some(Json::String(s)) if s.starts_with('$') => Some(s.clone()),
        _ => None,
    };
    if let (Some(a), Some(b)) = (&explicit_ref, &id_ref)
        && a != b
    {
        return Err(EditError::BadCommand(format!(
            "object specifies conflicting refs {a:?} and {b:?}"
        )));
    }
    let sym = explicit_ref.or(id_ref);
    let assigned = match map.get("id").and_then(Json::as_u64) {
        Some(existing) => u32::try_from(existing)
            .map_err(|_| EditError::BadCommand("object id out of u32 range".into()))?,
        None => {
            let id = alloc_id(next_id, reserved, doc)?;
            map.insert("id".into(), json!(id));
            id
        }
    };
    if let Some(ref_name) = sym {
        define_ref(&ref_name, assigned, refs, defined)?;
    }
    if let Some(parent) = map.get_mut("parentId") {
        resolve_ref_value(parent, refs)?;
    }
    if let Some(props_map) = map.get_mut("props").and_then(Json::as_object_mut) {
        for (_, value) in props_map.iter_mut().filter(|(key, _)| holds_id(key)) {
            resolve_ref_value(value, refs)?;
        }
    }
    if let Some(children) = map.get_mut("children").and_then(Json::as_array_mut) {
        for child in children {
            resolve_new_object(child, refs, defined, next_id, reserved, doc)?;
        }
    }
    Ok(())
}

fn resolve_command_json(
    cmd: &mut Json,
    refs: &mut HashMap<String, u32>,
    defined: &mut BTreeMap<String, u32>,
    next_id: &mut u32,
    reserved: &mut HashSet<u32>,
    doc: &EditDocument,
    allow_top_ref: bool,
) -> Result<Option<String>, EditError> {
    let Some(map) = cmd.as_object_mut() else {
        return Ok(None);
    };
    let top_ref = match map.remove("ref") {
        Some(Json::String(s)) => {
            if !allow_top_ref {
                return Err(EditError::BadCommand(
                    "\"ref\" is not supported on nested keyed commands".into(),
                ));
            }
            if !is_valid_ref(&s) {
                return Err(EditError::BadCommand(format!(
                    "invalid symbolic ref {s:?}: expected $ followed by 1..63 [A-Za-z0-9_-]"
                )));
            }
            if refs.contains_key(&s) {
                return Err(EditError::BadCommand(format!(
                    "duplicate symbolic ref {s:?} in the same batch"
                )));
            }
            Some(s)
        }
        Some(_) => {
            return Err(EditError::BadCommand(
                "command \"ref\" must be a symbolic string like \"$anim\"".into(),
            ));
        }
        None => None,
    };

    for field in ID_FIELDS {
        if let Some(val) = map.get_mut(*field) {
            resolve_ref_value(val, refs)?;
        }
    }
    let holds = map.get("key").is_some_and(|key| match key {
        Json::String(name) => holds_id(name),
        key => key
            .as_u64()
            .and_then(|key| prop_def(u16::try_from(key).ok()?))
            .is_some_and(|p| p.kind == Kind::Id),
    });
    if holds && let Some(val) = map.get_mut("value") {
        resolve_ref_value(val, refs)?;
    }
    for field in ID_ARRAY_FIELDS {
        if let Some(arr) = map.get_mut(*field).and_then(Json::as_array_mut) {
            for item in arr {
                resolve_ref_value(item, refs)?;
            }
        }
    }
    if let Some(actions) = map.get_mut("actions").and_then(Json::as_array_mut) {
        for action in actions {
            if let Some(amap) = action.as_object_mut() {
                for field in ["inputId", "eventId"] {
                    if let Some(val) = amap.get_mut(field) {
                        resolve_ref_value(val, refs)?;
                    }
                }
            }
        }
    }
    if let Some(action) = map.get_mut("action").and_then(Json::as_object_mut) {
        for field in ["inputId", "eventId"] {
            if let Some(val) = action.get_mut(field) {
                resolve_ref_value(val, refs)?;
            }
        }
    }
    if let Some(weights) = map.get_mut("weights").and_then(Json::as_array_mut) {
        for weight in weights {
            if let Some(wmap) = weight.as_object_mut()
                && let Some(val) = wmap.get_mut("boneId")
            {
                resolve_ref_value(val, refs)?;
            }
        }
    }
    if let Some(obj) = map.get_mut("object") {
        resolve_new_object(obj, refs, defined, next_id, reserved, doc)?;
    }
    if let Some(objects) = map.get_mut("objects").and_then(Json::as_array_mut) {
        for obj in objects {
            resolve_new_object(obj, refs, defined, next_id, reserved, doc)?;
        }
    }
    if let Some(nested) = map.get_mut("commands").and_then(Json::as_array_mut) {
        for child in nested {
            resolve_command_json(child, refs, defined, next_id, reserved, doc, false)?;
        }
    }
    Ok(top_ref)
}

fn count_raw_objects(obj: &Json, remaining: &mut usize) -> Result<(), EditError> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or_else(|| EditError::BadCommand("tool batch exceeds 256 commands".into()))?;
    if let Some(children) = obj.get("children").and_then(Json::as_array) {
        for child in children {
            count_raw_objects(child, remaining)?;
        }
    }
    Ok(())
}

fn count_raw_commands(cmds: &[Json], remaining: &mut usize) -> Result<(), EditError> {
    for cmd in cmds {
        *remaining = remaining
            .checked_sub(1)
            .ok_or_else(|| EditError::BadCommand("tool batch exceeds 256 commands".into()))?;
        if let Some(children) = cmd
            .get("object")
            .and_then(|o| o.get("children"))
            .and_then(Json::as_array)
        {
            for child in children {
                count_raw_objects(child, remaining)?;
            }
        }
        if let Some(objects) = cmd.get("objects").and_then(Json::as_array) {
            for obj in objects {
                count_raw_objects(obj, remaining)?;
            }
        }
        if let Some(nested) = cmd.get("commands").and_then(Json::as_array) {
            count_raw_commands(nested, remaining)?;
        }
    }
    Ok(())
}

fn op_name(raw: &Json) -> String {
    raw.get("op")
        .and_then(Json::as_str)
        .unwrap_or("unknown")
        .to_owned()
}

fn object_summary(doc: &EditDocument, id: u32) -> Option<String> {
    let obj = doc.get(id)?;
    let kind = type_def(obj.type_key).map_or("Object", |t| t.name);
    let name = obj
        .properties
        .iter()
        .find(|p| p.key == props::NAME)
        .and_then(|p| match &p.value {
            Value::String(s) if !s.is_empty() => Some(s.as_str()),
            _ => None,
        });
    Some(match name {
        Some(n) => format!("{kind} {n:?}"),
        None => kind.to_owned(),
    })
}

fn enrich_error(doc: &EditDocument, op_index: usize, op: String, err: EditError) -> EditError {
    let code = err.code();
    let next_free = doc.next_id();
    let detail = match &err {
        EditError::DuplicateId(id) => {
            let conflict = object_summary(doc, *id)
                .map(|s| format!("; conflicts with {s}"))
                .unwrap_or_default();
            format!(
                "{err}{conflict}; nextFreeId: {next_free}; use symbolic \"$ref\" IDs instead of hardcoded numbers"
            )
        }
        _ => format!("{err} (nextFreeId: {next_free})"),
    };
    EditError::BatchFailed {
        op_index,
        op,
        code,
        detail,
    }
}

fn default_tool_keyframe_easing(cmd: &mut Command, doc: &EditDocument) {
    match cmd {
        Command::SetKeyframe {
            animation_id,
            id,
            key,
            time,
            interpolation,
            ..
        } if interpolation.is_none()
            && !super::keyframe_exists(doc, *animation_id, *id, key, *time) =>
        {
            *interpolation = Some(super::DEFAULT_TOOL_INTERPOLATION);
        }
        Command::Keyed { commands, .. } => {
            for child in commands {
                default_tool_keyframe_easing(child, doc);
            }
        }
        _ => {}
    }
}

/// Parses and executes `apply_commands` with symbolic `$ref` resolution and structured error
/// diagnostics while preserving single-step atomic rollback.
pub(super) fn apply_commands_with_refs(
    editor: &mut Editor,
    value: &Json,
) -> Result<ToolResult, EditError> {
    let map = value
        .as_object()
        .ok_or_else(|| EditError::BadQuery("apply_commands expects an object".into()))?;
    if map.len() != 1 || !map.contains_key("commands") {
        return Err(EditError::BadQuery(
            "apply_commands expects only a \"commands\" field".into(),
        ));
    }
    let raw_cmds = map
        .get("commands")
        .and_then(Json::as_array)
        .ok_or_else(|| EditError::BadQuery("commands must be an array".into()))?;
    let mut remaining = MAX_BATCH_COMMANDS;
    count_raw_commands(raw_cmds, &mut remaining)?;

    struct BatchState {
        reserved: HashSet<u32>,
        next_id: u32,
        refs: HashMap<String, u32>,
        defined: BTreeMap<String, u32>,
        pending_top_ref: Option<String>,
    }

    let mut reserved = HashSet::new();
    collect_explicit_ids_in_cmds(raw_cmds, &mut reserved);
    let mut state = BatchState {
        reserved,
        next_id: editor.doc.next_id(),
        refs: HashMap::new(),
        defined: BTreeMap::new(),
        pending_top_ref: None,
    };

    let created = editor
        .apply_batch(
            raw_cmds.len(),
            &mut state,
            |s, i, doc| {
                let mut item = raw_cmds[i].clone();
                s.pending_top_ref = resolve_command_json(
                    &mut item,
                    &mut s.refs,
                    &mut s.defined,
                    &mut s.next_id,
                    &mut s.reserved,
                    doc,
                    true,
                )?;
                let mut cmd = serde_json::from_value::<Command>(item)
                    .map_err(|e| EditError::BadQuery(e.to_string()))?;
                default_tool_keyframe_easing(&mut cmd, doc);
                Ok(cmd)
            },
            |s, _i, step_created| {
                if let Some(ref_name) = s.pending_top_ref.take() {
                    let root = step_created.first().copied().ok_or_else(|| {
                        EditError::BadCommand(format!(
                            "command with ref {ref_name:?} did not create an object"
                        ))
                    })?;
                    define_ref(&ref_name, root, &mut s.refs, &mut s.defined)?;
                }
                Ok(())
            },
        )
        .map_err(|(op_idx, err)| {
            let op = raw_cmds
                .get(op_idx)
                .map_or_else(|| "unknown".into(), op_name);
            enrich_error(&editor.doc, op_idx, op, err)
        })?;

    let mut out = Map::new();
    out.insert("created".into(), json!(created));
    out.insert("nextFreeId".into(), json!(editor.doc.next_id()));
    if !state.defined.is_empty() {
        out.insert("refs".into(), json!(state.defined));
    }
    Ok(ToolResult::Json(Json::Object(out)))
}
