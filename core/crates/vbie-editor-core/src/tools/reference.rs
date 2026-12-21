//! The browser host selects a local reference. The model supplies only geometry and names.

use super::{MAX_TOOL_ARG_BYTES, ToolResult, args, bounded};
use crate::{EditError, Editor, RasterFit, RasterRegion, RigMeshMode, RigPart};
use serde::Deserialize;
use serde_json::{Value as Json, json};

pub fn is_reference_tool(name: &str) -> bool {
    matches!(
        name,
        "trace_reference"
            | "import_reference_parts"
            | "rig_character"
            | "analyze_reference"
            | "import_reference_svg"
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SvgReference {
    name: String,
    #[serde(default)]
    at: [f32; 2],
}

fn default_colors() -> u8 {
    8
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    name: String,
    #[serde(default)]
    parts: Vec<crate::raster_semantics::TracePart>,
    #[serde(default)]
    at: [f32; 2],
    #[serde(default = "default_colors")]
    colors: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Parts {
    name: String,
    #[serde(default)]
    at: [f32; 2],
    #[serde(default)]
    fit: Option<RasterFit>,
    regions: Vec<RasterRegion>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RigCharacterArgs {
    name: String,
    #[serde(default)]
    at: [f32; 2],
    fit: RasterFit,
    parts: Vec<RigPart>,
    #[serde(default)]
    mesh: RigMeshMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Analysis {
    #[serde(default = "default_colors")]
    colors: u8,
    compare_to: Option<crate::raster_semantics::ReferenceSnapshot>,
    #[serde(default)]
    parts: Vec<crate::raster_semantics::TracePart>,
}

pub fn call_reference_tool(
    editor: &mut Editor,
    name: &str,
    value: &Json,
    source: &[u8],
) -> Result<ToolResult, EditError> {
    let mut remaining = MAX_TOOL_ARG_BYTES;
    bounded(value, 0, &mut remaining)?;
    match name {
        "analyze_reference" => {
            let input: Analysis = args(value)?;
            let mut report = crate::raster_analysis::analyze(source, input.colors)?;
            if let Some(baseline) = input.compare_to {
                report["changes"] =
                    crate::raster_semantics::compare(&report, baseline, &input.parts)?;
            }
            Ok(ToolResult::Json(report))
        }
        "trace_reference" => {
            let input: Trace = args(value)?;
            let (id, report) = editor.trace_raster_curves(
                source,
                &input.name,
                input.at,
                input.colors,
                &input.parts,
            )?;
            Ok(ToolResult::Json(json!({"id":id,"report":report})))
        }
        "import_reference_parts" => {
            let input: Parts = args(value)?;
            Ok(ToolResult::Json(json!(editor.import_raster_parts_fitted(
                source,
                &input.name,
                input.at,
                &input.regions,
                input.fit
            )?)))
        }
        "rig_character" => {
            let input: RigCharacterArgs = args(value)?;
            Ok(ToolResult::Json(json!(editor.rig_character(
                source,
                &input.name,
                input.at,
                input.fit,
                &input.parts,
                input.mesh
            )?)))
        }
        "import_reference_svg" => {
            // The user's own SVG file, so the full importer runs (with <use>), unlike SVG the model writes.
            let input: SvgReference = args(value)?;
            let svg = std::str::from_utf8(source)
                .map_err(|_| EditError::BadSvg("the reference is not UTF-8 SVG".into()))?;
            let (id, report) = editor.apply_svg(svg, &input.name, input.at)?;
            Ok(ToolResult::Json(json!({"id": id, "report": report})))
        }
        "quality_report" => super::quality::call(editor, value, Some(source)),
        _ => Err(EditError::BadQuery(format!(
            "unknown reference tool {name}"
        ))),
    }
}
