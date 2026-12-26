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
    /// Applies the affine `matrix` [a, b, c, d, e, f] to each object's world transform in
    /// artboard space (`W' = M·W`), by setting its local transform. An object not drawn
    /// on the active artboard, or with a singular world matrix, is left unchanged.
    // Expands to `set`s in transform.rs.
    Transform {
        ids: Vec<u32>,
        matrix: [f32; 6],
    },
    /// Creates a Shape filling `rect` [x, y, width, height] (parent space) with centered
    /// geometry of `kind` and a default Fill.
    // P2b Call 4; compound.rs.
    AddShape {
        #[serde(rename = "parentId")]
        parent_id: u32,
        kind: ShapeKind,
        rect: [f32; 4],
        #[serde(default)]
        index: Option<usize>,
    },
    /// Creates a Shape holding one path through `vertices` (parent space) and a default
    /// Stroke.
    // P2b Call 5; compound.rs.
    AddPath {
        #[serde(rename = "parentId")]
        parent_id: u32,
        vertices: Vec<VertexIn>,
        #[serde(default)]
        closed: bool,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Validates base64 OpenType/TrueType font bytes and creates a root FontAsset.
    AddFont {
        #[serde(default)]
        name: Option<String>,
        bytes: String,
    },
    /// Creates a Text node filling `rect` [x, y, width, height] (parent space) with one TextRun child.
    AddText {
        #[serde(rename = "parentId")]
        parent_id: u32,
        rect: [f32; 4],
        #[serde(default)]
        text: Option<String>,
        #[serde(rename = "fontId", default)]
        font_id: Option<u32>,
        #[serde(rename = "fontSize", default)]
        font_size: Option<f32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Creates a Bone under `parentId` (`Artboard`, `Group`, or `Bone`) with length and transform.
    AddBone {
        #[serde(rename = "parentId")]
        parent_id: u32,
        x: f32,
        y: f32,
        #[serde(rename = "boneLength", default)]
        bone_length: Option<f32>,
        #[serde(default)]
        rotation: Option<f32>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Binds a `PointsPath` (`pathId`) to 1..=64 Bones, recording bind matrices and distance weights.
    BindSkin {
        #[serde(rename = "pathId")]
        path_id: u32,
        #[serde(rename = "boneIds")]
        bone_ids: Vec<u32>,
    },
    /// Replaces the bone weights on a `Vertex` or `MeshVertex` (at most four entries).
    SetVertexWeights {
        #[serde(rename = "vertexId")]
        vertex_id: u32,
        weights: Vec<WeightIn>,
    },
    /// Adds a rig constraint onto a Bone or node (`Group`, `Bone`, `Shape`, `Image`, `Text`).
    AddConstraint {
        #[serde(rename = "parentId")]
        parent_id: u32,
        #[serde(rename = "targetId")]
        target_id: u32,
        kind: ConstraintKind,
        #[serde(default)]
        strength: Option<f32>,
    },
    /// Moves the nodes under `parentId`, keeping where they appear on the artboard. `index` counts only the layers
    /// that stay under the parent, bottom first; effects and layouts do not count.
    // P2b Call 7; place.rs.
    Place {
        ids: Vec<u32>,
        #[serde(rename = "parentId")]
        parent_id: u32,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Wraps the nodes in a new Group placed where the topmost of them was.
    // P2b Call 8; structure.rs.
    Group {
        ids: Vec<u32>,
    },
    /// Moves each Group's nodes into the Group's parent and deletes the Group.
    Ungroup {
        ids: Vec<u32>,
    },
    /// Copies each node with everything under it, placing the copy right above the original.
    Duplicate {
        ids: Vec<u32>,
        #[serde(default, rename = "preserveKeyframes")]
        preserve_keyframes: bool,
    },
    /// Creates the objects of a clip (the copy result) under `parentId`, with fresh ids.
    // P2b Call 9; clip.rs.
    Paste {
        #[serde(rename = "parentId")]
        parent_id: u32,
        objects: Vec<NewObject>,
        #[serde(default)]
        index: Option<usize>,
        /// The clip's `source`. References to objects outside the clip are kept only
        /// when it is this document's clip source.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        source: String,
        #[serde(default, rename = "preserveKeyframes")]
        preserve_keyframes: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        keyframes: Vec<CopiedTrack>,
    },
    /// Resizes the nodes' displayed bounding box to `width` and/or `height`.
    // P2b Call 10; size.rs.
    SetSize {
        ids: Vec<u32>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
    },
    /// Creates an Animation of `duration` seconds, named `Animation N` by default.
    // P2c Call 6; keyframe.rs.
    AddAnimation {
        #[serde(default)]
        name: Option<String>,
        duration: f32,
        #[serde(rename = "loop", default)]
        loop_mode: Option<String>,
        #[serde(default)]
        speed: Option<f32>,
    },
    /// Deletes the Animation, its keys and the interpolators only they use.
    DeleteAnimation {
        id: u32,
    },
    /// Keys property `key` of object `id` to `value` at `time` seconds, replacing a key
    /// already at that time.
    SetKeyframe {
        #[serde(rename = "animationId")]
        animation_id: u32,
        id: u32,
        key: Key,
        time: f32,
        value: serde_json::Value,
        /// How the segment starting at this keyframe eases; omitted keeps the current one.
        #[serde(default)]
        interpolation: Option<Interpolation>,
    },
    /// Deletes the keyframes, the interpolators only they use, and properties left without
    /// keys.
    DeleteKeyframe {
        ids: Vec<u32>,
    },
    /// Shifts each keyframe by `delta` seconds, clamped to the animation; a key landing on
    /// another key's time replaces it.
    // keyframe_edit.rs.
    MoveKeyframe {
        ids: Vec<u32>,
        delta: f32,
    },
    /// Scales each keyframe's time around `anchor` by `factor`, clamped to the animation;
    /// collisions follow move semantics.
    ScaleKeyframes {
        ids: Vec<u32>,
        anchor: f32,
        factor: f32,
    },
    /// Shifts every keyframe of the i-th object in `ids` within `animationId` by `i * delay`
    /// seconds (clamped to the animation), so one motion plays in sequence across objects.
    StaggerKeyframes {
        #[serde(rename = "animationId")]
        animation_id: u32,
        ids: Vec<u32>,
        delay: f32,
    },
    /// Pastes copied property keyframes into `animationId` starting at `time` seconds.
    PasteKeyframes {
        #[serde(rename = "animationId")]
        animation_id: u32,
        time: f32,
        keyframes: Vec<CopiedKeyframe>,
    },
    /// Sets how the segment starting at each keyframe eases.
    SetInterpolation {
        ids: Vec<u32>,
        interpolation: Interpolation,
    },
    /// Creates a StateMachine with one layer holding Entry, Any and Exit states.
    AddStateMachine {
        #[serde(default)]
        name: Option<String>,
    },
    /// Creates a StateMachineLayer holding Entry, Any and Exit states.
    AddLayer {
        #[serde(rename = "stateMachineId")]
        state_machine_id: u32,
        #[serde(default)]
        name: Option<String>,
    },
    /// Creates a state in a StateMachineLayer.
    AddState {
        #[serde(rename = "layerId")]
        layer_id: u32,
        kind: StateKind,
        x: f32,
        y: f32,
        #[serde(rename = "animationId", default)]
        animation_id: Option<u32>,
        #[serde(rename = "inputId", default)]
        input_id: Option<u32>,
    },
    /// Creates a bool, number or trigger input on a StateMachine.
    AddInput {
        #[serde(rename = "stateMachineId")]
        state_machine_id: u32,
        kind: InputKind,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        value: Option<serde_json::Value>,
    },
    /// Creates a pointer Listener with its actions on a StateMachine.
    AddListener {
        #[serde(rename = "stateMachineId")]
        state_machine_id: u32,
        #[serde(rename = "targetId")]
        target_id: u32,
        #[serde(rename = "pointerEvent", default)]
        pointer_event: Option<String>,
        #[serde(default)]
        actions: Vec<ListenerAction>,
    },
    /// Appends one action to an existing Listener.
    AddListenerAction {
        #[serde(rename = "listenerId")]
        listener_id: u32,
        action: ListenerAction,
    },
    /// Creates a root Event.
    AddEvent {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        payload: Option<String>,
    },
    /// Adds a StateTransition from `fromId` to `toId` in the same layer.
    AddTransition {
        #[serde(rename = "fromId")]
        from_id: u32,
        #[serde(rename = "toId")]
        to_id: u32,
        #[serde(default)]
        duration: Option<f32>,
        /// Fraction of the source animation's duration, not seconds: 1 leaves when the animation ends, 0.5 half-way, above 1 only counts passes of a loop. Omit or 0 for no wait.
        #[serde(rename = "exitTime", default)]
        exit_time: Option<f32>,
        #[serde(default)]
        interruptible: Option<bool>,
    },
    /// Adds a condition to a StateTransition using an input of the same StateMachine.
    AddCondition {
        #[serde(rename = "transitionId")]
        transition_id: u32,
        #[serde(rename = "inputId")]
        input_id: u32,
        #[serde(default)]
        operator: Option<String>,
        #[serde(default)]
        value: Option<f32>,
    },
    /// Keys an Event on an Animation at `time` seconds, reusing an existing key within 1e-4 s.
    AddEventKey {
        #[serde(rename = "animationId")]
        animation_id: u32,
        #[serde(rename = "eventId")]
        event_id: u32,
        time: f32,
    },
    /// Creates a new root Artboard of `width` × `height` with an optional name.
    AddArtboard {
        #[serde(default)]
        name: Option<String>,
        width: f32,
        height: f32,
    },
    /// Deletes the Artboard with its layers, animations and state machines, and the component
    /// instances that show it. The last artboard cannot be deleted.
    DeleteArtboard {
        id: u32,
    },
    /// Combines two or more Shapes with a 2D boolean operation into one PointsPath Shape.
    BooleanOp {
        ids: Vec<u32>,
        kind: BooleanKind,
    },
    /// Applies `commands` at `time` seconds of the animation: a `set` of an animatable
    /// property, and the values `transform` and `setSize` write, become keyframes; every
    /// other command applies as usual. `commands` cannot nest another `keyed`.
    // P2c Call 7; keyed.rs.
    Keyed {
        #[serde(rename = "animationId")]
        animation_id: u32,
        time: f32,
        commands: Vec<Command>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum BooleanKind {
    Union,
    Subtract,
    Intersect,
    Exclude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum StateKind {
    Entry,
    Any,
    Exit,
    Animation,
    #[serde(rename = "blend1D")]
    Blend1D,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum InputKind {
    Bool,
    Number,
    Trigger,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ListenerAction {
    SetBool {
        #[serde(rename = "inputId")]
        input_id: u32,
        #[serde(default)]
        change: Option<String>,
    },
    SetNumber {
        #[serde(rename = "inputId")]
        input_id: u32,
        value: f32,
    },
    FireTrigger {
        #[serde(rename = "inputId")]
        input_id: u32,
    },
    FireEvent {
        #[serde(rename = "eventId")]
        event_id: u32,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum DistanceMode {
    Limit,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ConstraintKind {
    Ik {
        #[serde(rename = "chainCount", default)]
        chain_count: Option<u32>,
        #[serde(rename = "invertDirection", default)]
        invert_direction: Option<bool>,
        #[serde(rename = "poleTargetId", default)]
        pole_target_id: Option<u32>,
    },
    Transform {
        #[serde(rename = "copyX", default)]
        copy_x: Option<bool>,
        #[serde(rename = "copyY", default)]
        copy_y: Option<bool>,
        #[serde(rename = "copyRotation", default)]
        copy_rotation: Option<bool>,
        #[serde(rename = "copyScale", default)]
        copy_scale: Option<bool>,
    },
    Rotation {
        #[serde(rename = "offsetAngle", default)]
        offset_angle: Option<f32>,
    },
    Scale {
        #[serde(rename = "copyX", default)]
        copy_x: Option<bool>,
        #[serde(rename = "copyY", default)]
        copy_y: Option<bool>,
    },
    Distance {
        #[serde(default)]
        distance: Option<f32>,
        #[serde(rename = "distanceMode", default)]
        distance_mode: Option<DistanceMode>,
    },
    FollowPath {
        #[serde(rename = "pathOffset", default)]
        path_offset: Option<f32>,
        #[serde(default)]
        orient: Option<bool>,
        #[serde(rename = "offsetAngle", default)]
        offset_angle: Option<f32>,
    },
}

/// A serialized property keyframe relative to a clipboard base time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CopiedKeyframe {
    #[serde(rename = "targetId")]
    pub target_id: u32,
    pub key: String,
    pub offset: f32,
    pub value: serde_json::Value,
    #[serde(default = "default_linear_interp")]
    pub interpolation: Interpolation,
}

fn default_linear_interp() -> Interpolation {
    Interpolation::Linear
}

/// All keyframes of one property track stored alongside a node clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CopiedTrack {
    #[serde(rename = "animationId")]
    pub animation_id: u32,
    #[serde(rename = "animationName")]
    pub animation_name: String,
    #[serde(rename = "objectId")]
    pub object_id: u32,
    pub key: String,
    pub keyframes: Vec<CopiedKeyframe>,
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

/// A Bone weight entry for a `Vertex` (finite non-negative weight).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WeightIn {
    #[serde(rename = "boneId")]
    pub bone_id: u32,
    pub weight: f32,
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
    /// Objects created right after this one, under it.
    // P2b Call 2; compound.rs.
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
