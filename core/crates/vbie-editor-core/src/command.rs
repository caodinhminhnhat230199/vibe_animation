//! Edit commands: their JSON syntax (`Command`) and `parse_commands`; `resolve.rs`
//! validates them against the document.

use crate::EditError;
use crate::keyframe::Interpolation;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
