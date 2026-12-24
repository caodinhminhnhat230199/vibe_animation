//! Agent-facing document, scene-node and draw-cost queries.

use crate::preview::Preview;
use crate::query::chain;
use crate::{EditDocument, EditError};
use serde_json::{Value as Json, json};
use std::collections::HashMap;
use vbie_draw::{Command as DrawCommand, Encoder, decode};
use vbie_format::{Value, validate};
use vbie_runtime::hit::path_aabb;
use vbie_runtime::{Fit, Instance, NodeView, Viewport};
use vbie_schema::{props, type_def, types};

pub(crate) fn query_nodes(
    doc: &EditDocument,
    nodes: &[NodeView<'_>],
    inst: Option<&Instance>,
    type_name: Option<&str>,
    name_contains: Option<&str>,
) -> Json {
    let wanted_type = type_name.map(str::to_lowercase);
    let wanted_name = name_contains.map(str::to_lowercase);
    let mut boxes: HashMap<u32, [f32; 4]> = HashMap::new();
    for node in nodes {
        let Some(object) = doc.get(node.id) else {
            continue;
        };
        let direct = node
            .geometry
            .as_ref()
            .and_then(|path| path_aabb(path, node.world))
            .or_else(|| {
                (object.type_key == types::BONE).then(|| {
                    let length = crate::rig_query::bone_length(object, inst);
                    let [a, b, _, _, tx, ty] = node.world.0;
                    let tip = [a.mul_add(length, tx), b.mul_add(length, ty)];
                    [
                        tx.min(tip[0]),
                        ty.min(tip[1]),
                        tx.max(tip[0]),
                        ty.max(tip[1]),
                    ]
                })
            });
        let Some(rect) = direct else { continue };
        for id in chain(doc, node.id) {
            boxes
                .entry(id)
                .and_modify(|b| {
                    *b = [
                        b[0].min(rect[0]),
                        b[1].min(rect[1]),
                        b[2].max(rect[2]),
                        b[3].max(rect[3]),
                    ];
                })
                .or_insert(rect);
        }
    }
    let found = nodes.iter().filter_map(|node| {
        let object = doc.get(node.id)?;
        let kind = type_def(object.type_key)?.name;
        let name = match object.get(props::NAME) {
            Some(Value::String(value)) => value.as_str(),
            _ => "",
        };
        if wanted_type
            .as_ref()
            .is_some_and(|want| kind.to_lowercase() != *want)
            || wanted_name
                .as_ref()
                .is_some_and(|want| !name.to_lowercase().contains(want))
        {
            return None;
        }
        let bounds = boxes.get(&node.id).copied();
        let bounds = bounds.map(|[x0, y0, x1, y1]| [x0, y0, x1 - x0, y1 - y0]);
        Some(json!({
            "id": node.id, "type": kind, "name": name,
            "parentId": object.parent_id(), "bounds": bounds,
        }))
    });
    Json::Array(found.collect())
}

pub(crate) fn validate_document(doc: &EditDocument) -> Json {
    let source = doc.document();
    let count = source.objects.len();
    let boards = source
        .objects
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .count();
    let min = source.required_runtime();
    let result = validate(&mut source.clone());
    let mut issues = Vec::new();
    match result {
        Ok(report) if report.dropped_objects > 0 => {
            issues.push(format!(
                "{} orphan objects would be dropped",
                report.dropped_objects
            ));
        }
        Ok(_) => {}
        Err(error) => issues.push(error.to_string()),
    }
    json!({
        "valid": issues.is_empty(),
        "minRuntime": {"major": min.major, "minor": min.minor},
        "objectCount": count, "artboardCount": boards,
        "issues": issues,
        "motion": crate::motion_lint::lint(doc),
    })
}

pub(crate) fn perf_report(
    doc: &EditDocument,
    preview: &mut Preview,
    animation: Option<u32>,
    time: f32,
) -> Result<Json, EditError> {
    if !time.is_finite() {
        return Err(EditError::BadQuery("time must be finite".into()));
    }
    let pose = preview.pose(doc, animation, time)?;
    let file = preview.file(doc.document()).ok_or(EditError::NoArtboard)?;
    let board = preview.artboard_index();
    let (width, height) = file.artboard_size(board).ok_or(EditError::NoArtboard)?;
    let mut inst =
        Instance::new_on_artboard(file, board, None).map_err(|_| EditError::NoArtboard)?;
    inst.seek(pose.animation, pose.time);
    let mut encoder = Encoder::new();
    inst.draw(
        Viewport {
            width,
            height,
            fit: Fit::Contain,
        },
        &mut encoder,
    );
    let bytes = encoder.as_bytes();
    inspect_draw_list(bytes)
}

/// Decoding owns path and image buffers, so reject oversized output before duplicating it.
fn inspect_draw_list(bytes: &[u8]) -> Result<Json, EditError> {
    if bytes.len() > vbie_format::MAX_BYTES {
        return Err(EditError::Render(
            "draw list exceeds the 16 MiB metrics budget".into(),
        ));
    }
    let commands = decode(bytes).map_err(|error| EditError::Render(error.to_string()))?;
    let (mut draws, mut defined, mut updated, mut masks, mut layers, mut clips, mut vertices) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let (mut depth, mut max_depth) = (0usize, 0usize);
    for command in commands {
        match command {
            DrawCommand::DefinePath { path, .. } => {
                defined += 1;
                vertices += path.points.len();
            }
            DrawCommand::UpdatePath { path, .. } => {
                updated += 1;
                vertices += path.points.len();
            }
            DrawCommand::FillSolid { .. }
            | DrawCommand::FillLinear { .. }
            | DrawCommand::FillRadial { .. }
            | DrawCommand::Stroke { .. }
            | DrawCommand::Image { .. } => draws += 1,
            DrawCommand::MaskBegin(_) => masks += 1,
            DrawCommand::LayerBegin { .. }
            | DrawCommand::EffectBegin { .. }
            | DrawCommand::EffectStackBegin { .. } => {
                layers += 1;
                depth += 1;
                max_depth = max_depth.max(depth);
            }
            DrawCommand::LayerEnd => depth = depth.saturating_sub(1),
            DrawCommand::ClipPath { .. } => clips += 1,
            _ => {}
        }
    }
    let mut warnings = Vec::new();
    if draws > 100 {
        warnings.push("drawCalls > 100");
    }
    if layers > 4 {
        warnings.push("saveLayers > 4");
    }
    if max_depth > 8 {
        warnings.push("maxLayerDepth > 8");
    }
    if masks > 4 {
        warnings.push("masks > 4");
    }
    Ok(json!({
        "drawListBytes": bytes.len(), "drawCalls": draws,
        "pathsDefined": defined, "pathsUpdated": updated,
        "masks": masks, "saveLayers": layers, "maxLayerDepth": max_depth,
        "clipCalls": clips, "vertices": vertices, "warnings": warnings,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vbie_draw::{BlendMode, DrawMaskMode, FillRule, ImageMime};

    #[test]
    fn metrics_accept_budget_and_reject_oversize_before_decoding() {
        // DEFINE_IMAGE has a 10-byte header. The encoded command is valid at the limit.
        let blob = vec![0; vbie_format::MAX_BYTES - 10];
        let mut encoder = Encoder::new();
        encoder.define_image(1, ImageMime::Png, &blob);
        assert_eq!(encoder.as_bytes().len(), vbie_format::MAX_BYTES);
        assert_eq!(
            inspect_draw_list(encoder.as_bytes()).unwrap()["drawListBytes"],
            vbie_format::MAX_BYTES
        );
        encoder.define_image(2, ImageMime::Png, &[]);
        let error = inspect_draw_list(encoder.as_bytes()).unwrap_err();
        assert_eq!(error.code(), "render");
        assert_eq!(
            error.to_string(),
            "cannot render: draw list exceeds the 16 MiB metrics budget"
        );
    }

    #[test]
    fn metrics_warn_at_documented_thresholds() {
        let mut encoder = Encoder::new();
        for _ in 0..101 {
            encoder.fill_solid(1, 0xff000000, FillRule::NonZero);
        }
        for _ in 0..9 {
            encoder.layer_begin(1.0, BlendMode::Normal);
        }
        for _ in 0..9 {
            encoder.layer_end();
        }
        for _ in 0..5 {
            encoder.mask_begin(DrawMaskMode::Alpha);
            encoder.mask_content();
            encoder.mask_end();
        }
        let report = inspect_draw_list(encoder.as_bytes()).unwrap();
        assert_eq!(report["drawCalls"], 101);
        assert_eq!(report["saveLayers"], 9);
        assert_eq!(report["maxLayerDepth"], 9);
        assert_eq!(report["masks"], 5);
        assert_eq!(
            report["warnings"],
            json!([
                "drawCalls > 100",
                "saveLayers > 4",
                "maxLayerDepth > 8",
                "masks > 4"
            ])
        );
    }
}
