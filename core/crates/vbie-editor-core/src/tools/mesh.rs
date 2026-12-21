//! Agent tool wrapper for `mesh_image_part` (Q7).

use serde::Deserialize;
use serde_json::{Value as Json, json};

use super::{ToolResult, args};
use crate::mesh_geom::MeshDensity;
use crate::{EditError, Editor};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    image_id: u32,
    bone_ids: Vec<u32>,
    #[serde(default)]
    density: MeshDensity,
    #[serde(default)]
    falloff: Option<f32>,
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: Input = args(value)?;
    let summary = editor.mesh_image_part(
        input.image_id,
        &input.bone_ids,
        input.density,
        input.falloff,
    )?;
    Ok(ToolResult::Json(json!(summary)))
}
