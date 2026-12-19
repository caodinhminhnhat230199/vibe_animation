//! The browser host selects a local reference. The model supplies only geometry and names.

use super::{MAX_TOOL_ARG_BYTES, ToolResult, args, bounded};
use crate::{EditError, Editor, RasterRegion};
use serde::Deserialize;
use serde_json::{Value as Json, json};

pub fn is_reference_tool(name: &str) -> bool {
    matches!(
        name,
        "trace_reference" | "import_reference_parts" | "analyze_reference"
    )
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
    regions: Vec<RasterRegion>,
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
            Ok(ToolResult::Json(json!(editor.import_raster_parts(
                source,
                &input.name,
                input.at,
                &input.regions
            )?)))
        }
        _ => Err(EditError::BadQuery(format!(
            "unknown reference tool {name}"
        ))),
    }
}
