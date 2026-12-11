//! Edit commands: JSON syntax, and `resolve`, which validates one command against the
//! document and turns names into registry keys and values into typed `Value`s.

use crate::keyframe::Interpolation;
use crate::value::parse_value;
use crate::{EditDocument, EditError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vbie_format::{Object, Property, Value};
use vbie_schema::{PropDef, TypeDef, prop_by_name, prop_def, props, type_by_name, type_def};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    Create {
        object: NewObject,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    Delete {
        id: u32,
    },
    Set {
        id: u32,
        key: Key,
        value: serde_json::Value,
    },
    Unset {
        id: u32,
        key: Key,
    },
    Move {
        id: u32,
        #[serde(rename = "parentId", default)]
        parent_id: Option<u32>,
        #[serde(default)]
        index: Option<usize>,
    },
    /// `W' = M·W` in artboard space for each id; expands to `set`s (see `transform.rs`).
    /// An object whose parent is not posed (not in the preview's `nodes()`, e.g. on another
    /// artboard) or has a singular world matrix is left unchanged; no parent = identity.
    Transform {
        ids: Vec<u32>,
        matrix: [f32; 6],
    },
    /// A Shape with centered geometry and a default Fill (Call 4); see `compound.rs`.
    AddShape {
        #[serde(rename = "parentId")]
        parent_id: u32,
        kind: ShapeKind,
        rect: [f32; 4],
        #[serde(default)]
        index: Option<usize>,
    },
    /// A Shape with one PointsPath and a default Stroke (Call 5); see `compound.rs`.
    AddPath {
        #[serde(rename = "parentId")]
        parent_id: u32,
        vertices: Vec<VertexIn>,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Reparents keeping world transforms (Call 7); see `place.rs`.
    Place {
        ids: Vec<u32>,
        #[serde(rename = "parentId")]
        parent_id: u32,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Wraps the nodes in a new Group at the topmost one's slot (Call 8); see `structure.rs`.
    Group {
        ids: Vec<u32>,
    },
    /// Lifts each Group's nodes into its parent and deletes it (Call 8).
    Ungroup {
        ids: Vec<u32>,
    },
    /// Copies each subtree right above its original (Call 9).
    Duplicate {
        ids: Vec<u32>,
    },
    /// Creates a clip's objects with fresh ids (Call 9); see `clip.rs`.
    Paste {
        #[serde(rename = "parentId")]
        parent_id: u32,
        objects: Vec<NewObject>,
        #[serde(default)]
        index: Option<usize>,
        /// The clip's `source`: outside references bind only when it is the editor's
        /// non-empty clip source (`Editor::set_clip_source`).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        source: String,
    },
    /// Resizes the displayed `bounds` obb (Call 10); see `size.rs`.
    SetSize {
        ids: Vec<u32>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
    },
    /// A parentless Animation, named `Animation N` by default (P2c Call 6); see `keyframe.rs`.
    AddAnimation {
        #[serde(default)]
        name: Option<String>,
        duration: f32,
        #[serde(rename = "loop", default)]
        loop_mode: Option<String>,
        #[serde(default)]
        speed: Option<f32>,
    },
    /// The Animation, its keys and the interpolators only they use.
    DeleteAnimation {
        id: u32,
    },
    /// Keys `key` of `id` at `time`, creating the KeyedProperty or keyframe as needed.
    SetKeyframe {
        #[serde(rename = "animationId")]
        animation_id: u32,
        id: u32,
        key: Key,
        time: f32,
        value: serde_json::Value,
    },
    /// The keyframes, their unshared interpolators and emptied KeyedProperties.
    DeleteKeyframe {
        ids: Vec<u32>,
    },
    /// Shifts each keyframe by `delta` s, clamped to the animation; see `keyframe_edit.rs`.
    MoveKeyframe {
        ids: Vec<u32>,
        delta: f32,
    },
    /// Sets how the segment starting at each keyframe eases.
    SetInterpolation {
        ids: Vec<u32>,
        interpolation: Interpolation,
    },
    /// Applies `commands` at `time` of the animation: animatable sets and the floats of
    /// `transform`/`setSize` become keyframes (P2c Call 7); see `keyed.rs`.
    Keyed {
        #[serde(rename = "animationId")]
        animation_id: u32,
        time: f32,
        commands: Vec<Command>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    Rect,
    Ellipse,
    Polygon,
    Star,
}

/// A path vertex in the parent's space; handles are relative to the anchor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VertexIn {
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub in_x: f32,
    #[serde(default)]
    pub in_y: f32,
    #[serde(default)]
    pub out_x: f32,
    #[serde(default)]
    pub out_y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewObject {
    #[serde(rename = "type")]
    pub type_name: Key,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<u32>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub props: serde_json::Map<String, serde_json::Value>,
    /// Created right after this object, under it (Call 2); see `compound.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<NewObject>,
}

/// A registry name or number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Key {
    Number(u16),
    Name(String),
}

/// Parses a JSON array of commands.
pub fn parse_commands(json: &str) -> Result<Vec<Command>, EditError> {
    serde_json::from_str(json).map_err(|e| EditError::BadCommand(e.to_string()))
}

/// A command checked against the document, in registry terms.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Resolved {
    /// `object` carries its id and parentId properties first.
    Create {
        object: Object,
        index: Option<usize>,
    },
    Delete {
        id: u32,
    },
    /// `Set` = `Some`, `Unset` = `None`.
    Put {
        id: u32,
        key: u16,
        value: Option<Value>,
    },
    Move {
        id: u32,
        parent: Option<u32>,
        index: Option<usize>,
    },
}

pub(crate) fn resolve(doc: &EditDocument, cmd: &Command) -> Result<Resolved, EditError> {
    match cmd {
        Command::Create { object, index } => {
            let td = type_of(&object.type_name)?;
            let id = object.id.unwrap_or_else(|| doc.next_id());
            let mut properties = vec![Property {
                key: props::ID,
                value: Value::Id(id),
            }];
            for (name, json) in &object.props {
                let def =
                    prop_by_name(name).ok_or_else(|| EditError::UnknownProperty(name.clone()))?;
                check_writable(td, def)?;
                properties.push(Property {
                    key: def.key,
                    value: parse_value(def, json)?,
                });
            }
            check_parent(doc, td, object.parent_id)?;
            if doc.get(id).is_some() {
                return Err(EditError::DuplicateId(id));
            }
            if let Some(parent) = object.parent_id {
                properties.insert(
                    1,
                    Property {
                        key: props::PARENT_ID,
                        value: Value::Id(parent),
                    },
                );
            }
            Ok(Resolved::Create {
                object: Object {
                    type_key: td.key,
                    properties,
                },
                index: *index,
            })
        }
        Command::Delete { id } => {
            existing(doc, *id)?;
            Ok(Resolved::Delete { id: *id })
        }
        Command::Set { id, key, value } => {
            let (td, def) = target(doc, *id, key)?;
            check_writable(td, def)?;
            Ok(Resolved::Put {
                id: *id,
                key: def.key,
                value: Some(parse_value(def, value)?),
            })
        }
        Command::Unset { id, key } => {
            let (td, def) = target(doc, *id, key)?;
            check_writable(td, def)?;
            if def.required {
                return Err(EditError::RequiredKey(def.name));
            }
            Ok(Resolved::Put {
                id: *id,
                key: def.key,
                value: None,
            })
        }
        Command::Move {
            id,
            parent_id,
            index,
        } => {
            let td = type_for(existing(doc, *id)?)?;
            check_parent(doc, td, *parent_id)?;
            if is_in_subtree(doc, *id, *parent_id) {
                return Err(EditError::Cycle { id: *id });
            }
            Ok(Resolved::Move {
                id: *id,
                parent: *parent_id,
                index: *index,
            })
        }
        // Expanded by `Editor::apply`, which owns the preview they need.
        Command::Transform { .. }
        | Command::AddShape { .. }
        | Command::AddPath { .. }
        | Command::Place { .. }
        | Command::Group { .. }
        | Command::Ungroup { .. }
        | Command::Duplicate { .. }
        | Command::Paste { .. }
        | Command::SetSize { .. }
        | Command::AddAnimation { .. }
        | Command::DeleteAnimation { .. }
        | Command::SetKeyframe { .. }
        | Command::DeleteKeyframe { .. }
        | Command::MoveKeyframe { .. }
        | Command::SetInterpolation { .. }
        | Command::Keyed { .. } => Err(EditError::BadCommand("compound command".into())),
    }
}

pub(crate) fn existing(doc: &EditDocument, id: u32) -> Result<&Object, EditError> {
    doc.get(id).ok_or(EditError::UnknownId(id))
}

fn type_for(o: &Object) -> Result<&'static TypeDef, EditError> {
    type_def(o.type_key).ok_or_else(|| EditError::UnknownType(o.type_key.to_string()))
}

fn type_of(key: &Key) -> Result<&'static TypeDef, EditError> {
    match key {
        Key::Number(n) => type_def(*n).ok_or_else(|| EditError::UnknownType(n.to_string())),
        Key::Name(s) => type_by_name(s).ok_or_else(|| EditError::UnknownType(s.clone())),
    }
}

pub(crate) fn prop_of(key: &Key) -> Result<&'static PropDef, EditError> {
    match key {
        Key::Number(n) => prop_def(*n).ok_or_else(|| EditError::UnknownProperty(n.to_string())),
        Key::Name(s) => prop_by_name(s).ok_or_else(|| EditError::UnknownProperty(s.clone())),
    }
}

/// Checks the id, its type and the key, in that order.
fn target(
    doc: &EditDocument,
    id: u32,
    key: &Key,
) -> Result<(&'static TypeDef, &'static PropDef), EditError> {
    let td = type_for(existing(doc, id)?)?;
    Ok((td, prop_of(key)?))
}

fn check_writable(td: &TypeDef, def: &'static PropDef) -> Result<(), EditError> {
    if def.key == props::ID || def.key == props::PARENT_ID {
        return Err(EditError::ReadOnlyKey(def.name));
    }
    if !def.owned_by(td.key) {
        return Err(EditError::NotOwned {
            type_name: td.name,
            key: def.name,
        });
    }
    Ok(())
}

fn check_parent(doc: &EditDocument, td: &TypeDef, parent: Option<u32>) -> Result<(), EditError> {
    let wrong = || EditError::WrongParent {
        type_name: td.name,
        expected: td.parents_text,
    };
    match parent {
        Some(p) => {
            let po = existing(doc, p)?;
            if td.parents.is_empty() {
                Err(EditError::NoParentAllowed(td.name))
            } else if !td.parents.contains(&po.type_key) {
                Err(wrong())
            } else {
                Ok(())
            }
        }
        None if td.parents.is_empty() => Ok(()),
        None => Err(wrong()),
    }
}

/// True when `target` is `id` or one of its descendants.
fn is_in_subtree(doc: &EditDocument, id: u32, target: Option<u32>) -> bool {
    target.is_some_and(|t| t == id || doc.ancestors(t).any(|a| a.id() == id))
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
