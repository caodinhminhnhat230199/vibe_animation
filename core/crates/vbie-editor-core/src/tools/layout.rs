//! Semantic measurement and layout tools: `measure_text`, `get_visual_bounds`, `layout_nodes`.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_format::Value;
use vbie_runtime::Instance;
use vbie_runtime::text::{FontData, MAX_TEXT_BYTES, RunSpec, TextLayoutSpec, layout_text};
use vbie_schema::{TextAlign, TextWrap, props, types};

use crate::measure::{Box4, measure};
use crate::preview::Pose;
use crate::query::{active_artboard, board_box};
use crate::{Command, EditError, Editor};

use super::{ToolResult, args};

const MAX_LAYOUT_IDS: usize = 128;
const MAX_BOUNDS_IDS: usize = 256;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MeasureTextArg {
    text: String,
    font_id: Option<u32>,
    font_size: f32,
    line_height: Option<f32>,
    letter_spacing: Option<f32>,
    max_width: Option<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VisualBoundsArg {
    ids: Vec<u32>,
    animation: Option<u32>,
    #[serde(default)]
    time: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum LayoutMode {
    Align,
    Distribute,
    StackH,
    StackV,
    Grid,
    CenterInArtboard,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LayoutNodesArg {
    ids: Vec<u32>,
    mode: LayoutMode,
    align: Option<String>,
    #[serde(default)]
    gap: f32,
    row_gap: Option<f32>,
    columns: Option<usize>,
}

fn rect_json(id: Option<u32>, b: Box4) -> Json {
    let w = (b[2] - b[0]).max(0.0);
    let h = (b[3] - b[1]).max(0.0);
    let cx = b[0] + w * 0.5;
    let cy = b[1] + h * 0.5;
    match id {
        Some(id) => json!({
            "id": id,
            "x": b[0], "y": b[1], "width": w, "height": h,
            "centerX": cx, "centerY": cy,
        }),
        None => json!({
            "x": b[0], "y": b[1], "width": w, "height": h,
            "centerX": cx, "centerY": cy,
        }),
    }
}

pub(super) fn union_box(acc: Option<Box4>, b: Box4) -> Box4 {
    acc.map_or(b, |a| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

fn resolve_font(editor: &Editor, font_id: Option<u32>) -> Result<Option<FontData>, EditError> {
    let obj = match font_id {
        Some(id) => {
            let found = editor.doc.get(id).ok_or(EditError::UnknownId(id))?;
            if found.type_key != types::FONT_ASSET {
                return Err(EditError::BadQuery(format!(
                    "object {id} is not a FontAsset"
                )));
            }
            Some(found)
        }
        None => editor
            .doc
            .document()
            .objects
            .iter()
            .find(|o| o.type_key == types::FONT_ASSET),
    };
    let Some(obj) = obj else {
        return Ok(None);
    };
    let Some(Value::Bytes(raw)) = obj.get(props::BYTES) else {
        return Ok(None);
    };
    Ok(FontData::parse(raw))
}

pub(super) fn measure_text(editor: &Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: MeasureTextArg = args(value)?;
    if input.text.len() > MAX_TEXT_BYTES {
        return Err(EditError::BadQuery("text exceeds 16 KiB limit".into()));
    }
    if !input.font_size.is_finite() || input.font_size <= 0.0 {
        return Err(EditError::BadQuery(
            "fontSize must be a positive finite number".into(),
        ));
    }
    let line_height = input.line_height.unwrap_or(1.2);
    let letter_spacing = input.letter_spacing.unwrap_or(0.0);
    if !line_height.is_finite() || line_height <= 0.0 || !letter_spacing.is_finite() {
        return Err(EditError::BadQuery(
            "lineHeight and letterSpacing must be finite".into(),
        ));
    }
    let max_width = input.max_width.unwrap_or(0.0);
    if !max_width.is_finite() || max_width < 0.0 {
        return Err(EditError::BadQuery(
            "maxWidth must be non-negative and finite".into(),
        ));
    }
    let font = resolve_font(editor, input.font_id)?;
    let line_count = input.text.split('\n').count().max(1);
    if let Some(font_data) = &font {
        let wrap = if max_width > 0.0 {
            TextWrap::Wrap
        } else {
            TextWrap::NoWrap
        };
        let runs = [RunSpec {
            text: &input.text,
            font: Some(font_data),
            font_size: input.font_size,
        }];
        let out = layout_text(&TextLayoutSpec {
            width: max_width,
            height: 0.0,
            align: TextAlign::Left,
            wrap,
            line_height,
            letter_spacing,
            runs: &runs,
        });
        let baseline = (font_data.ascender() / font_data.units_per_em()) * input.font_size;
        return Ok(ToolResult::Json(json!({
            "width": out.content_width,
            "height": out.content_height,
            "baseline": baseline,
            "lines": line_count,
            "measuredWithFont": true,
        })));
    }
    // Fallback deterministic metric when no FontAsset is embedded yet.
    let longest_line = input
        .text
        .split('\n')
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let char_advance = input.font_size * 0.58 + letter_spacing;
    let raw_w = (longest_line as f32) * char_advance.max(0.0);
    let (w, est_lines) = if max_width > 0.0 && raw_w > max_width {
        let wraps = (raw_w / max_width).ceil() as usize;
        (max_width, line_count.max(wraps))
    } else {
        (raw_w, line_count)
    };
    let h = (est_lines as f32) * input.font_size * line_height;
    Ok(ToolResult::Json(json!({
        "width": w,
        "height": h,
        "baseline": input.font_size * 0.8,
        "lines": est_lines,
        "measuredWithFont": false,
    })))
}

pub(super) fn measure_boxes(
    editor: &mut Editor,
    ids: &[u32],
    animation: Option<u32>,
    time: f32,
) -> Result<Vec<(u32, Box4)>, EditError> {
    if !time.is_finite() {
        return Err(EditError::BadQuery("time must be finite".into()));
    }
    let pose = match animation {
        Some(_) => editor.preview.pose(&editor.doc, animation, time)?,
        None => Pose::BASE,
    };
    let inst = editor
        .preview
        .instance(editor.doc.document(), pose)
        .map(|i| &*i);
    let nodes = inst.map(Instance::nodes).unwrap_or_default();
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        if editor.doc.get(id).is_none() {
            return Err(EditError::UnknownId(id));
        }
        let set = HashSet::from([id]);
        if let Some(m) = measure(&editor.doc, &nodes, inst, &set, Some(id)) {
            out.push((id, m.aabb));
        }
    }
    Ok(out)
}

pub(super) fn get_visual_bounds(
    editor: &mut Editor,
    value: &Json,
) -> Result<ToolResult, EditError> {
    let input: VisualBoundsArg = args(value)?;
    if input.ids.is_empty() || input.ids.len() > MAX_BOUNDS_IDS {
        return Err(EditError::BadQuery(format!(
            "ids must contain 1..={MAX_BOUNDS_IDS} object IDs"
        )));
    }
    let boxes = measure_boxes(editor, &input.ids, input.animation, input.time)?;
    let mut total: Option<Box4> = None;
    let items: Vec<Json> = boxes
        .iter()
        .map(|&(id, b)| {
            total = Some(union_box(total, b));
            rect_json(Some(id), b)
        })
        .collect();
    Ok(ToolResult::Json(json!({
        "bounds": items,
        "union": total.map(|b| rect_json(None, b)),
    })))
}

pub(super) fn layout_nodes(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: LayoutNodesArg = args(value)?;
    if input.ids.is_empty() || input.ids.len() > MAX_LAYOUT_IDS {
        return Err(EditError::BadQuery(format!(
            "ids must contain 1..={MAX_LAYOUT_IDS} object IDs"
        )));
    }
    let gap = input.gap;
    let row_gap = input.row_gap.unwrap_or(gap);
    if !gap.is_finite() || !row_gap.is_finite() {
        return Err(EditError::BadQuery("gap and rowGap must be finite".into()));
    }
    let boxes = measure_boxes(editor, &input.ids, None, 0.0)?;
    if boxes.is_empty() {
        return Err(EditError::BadCommand(
            "none of the supplied nodes have measurable visual bounds".into(),
        ));
    }
    let board = active_artboard(&editor.doc)
        .map(board_box)
        .unwrap_or([0.0, 0.0, 400.0, 400.0]);
    let mut overall: Option<Box4> = None;
    for &(_, b) in &boxes {
        overall = Some(union_box(overall, b));
    }
    let union = overall.unwrap_or(board);
    let align = input.align.as_deref().unwrap_or("");

    let mut deltas: Vec<(u32, f32, f32, Box4)> = Vec::with_capacity(boxes.len());
    match input.mode {
        LayoutMode::Align => {
            let ref_box = if boxes.len() == 1 { board } else { union };
            let rcx = (ref_box[0] + ref_box[2]) * 0.5;
            let rcy = (ref_box[1] + ref_box[3]) * 0.5;
            for &(id, b) in &boxes {
                let w = b[2] - b[0];
                let h = b[3] - b[1];
                let (dx, dy) = match align {
                    "left" => (ref_box[0] - b[0], 0.0),
                    "right" => (ref_box[2] - b[2], 0.0),
                    "centerX" => (rcx - (b[0] + w * 0.5), 0.0),
                    "top" => (0.0, ref_box[1] - b[1]),
                    "bottom" => (0.0, ref_box[3] - b[3]),
                    "centerY" => (0.0, rcy - (b[1] + h * 0.5)),
                    "center" | "" => (rcx - (b[0] + w * 0.5), rcy - (b[1] + h * 0.5)),
                    other => {
                        return Err(EditError::BadQuery(format!("unknown align {other:?}")));
                    }
                };
                deltas.push((id, dx, dy, b));
            }
        }
        LayoutMode::Distribute => {
            if boxes.len() < 3 {
                return Err(EditError::BadCommand(
                    "distribute requires at least 3 nodes".into(),
                ));
            }
            let vertical = align == "y" || align == "vertical";
            let mut sorted = boxes.clone();
            sorted.sort_by(|a, b| {
                let ka = if vertical { a.1[1] } else { a.1[0] };
                let kb = if vertical { b.1[1] } else { b.1[0] };
                ka.total_cmp(&kb)
            });
            let first = sorted[0].1;
            let last = sorted[sorted.len() - 1].1;
            let span = if vertical {
                last[3] - first[1]
            } else {
                last[2] - first[0]
            };
            let sizes: f32 = sorted
                .iter()
                .map(|(_, b)| if vertical { b[3] - b[1] } else { b[2] - b[0] })
                .sum();
            let spacing = (span - sizes) / ((sorted.len() - 1) as f32);
            let mut cursor = if vertical { first[1] } else { first[0] };
            for &(id, b) in &sorted {
                let (dx, dy) = if vertical {
                    (0.0, cursor - b[1])
                } else {
                    (cursor - b[0], 0.0)
                };
                cursor += (if vertical { b[3] - b[1] } else { b[2] - b[0] }) + spacing;
                deltas.push((id, dx, dy, b));
            }
        }
        LayoutMode::StackH => {
            let mut cursor = boxes[0].1[0];
            let ref_top = boxes[0].1[1];
            let ref_bottom = boxes[0].1[3];
            let ref_cy = (ref_top + ref_bottom) * 0.5;
            for &(id, b) in &boxes {
                let w = b[2] - b[0];
                let h = b[3] - b[1];
                let dx = cursor - b[0];
                let dy = match align {
                    "top" => ref_top - b[1],
                    "bottom" => ref_bottom - b[3],
                    _ => ref_cy - (b[1] + h * 0.5),
                };
                cursor += w + gap;
                deltas.push((id, dx, dy, b));
            }
        }
        LayoutMode::StackV => {
            let mut cursor = boxes[0].1[1];
            let ref_left = boxes[0].1[0];
            let ref_right = boxes[0].1[2];
            let ref_cx = (ref_left + ref_right) * 0.5;
            for &(id, b) in &boxes {
                let w = b[2] - b[0];
                let h = b[3] - b[1];
                let dy = cursor - b[1];
                let dx = match align {
                    "left" => ref_left - b[0],
                    "right" => ref_right - b[2],
                    _ => ref_cx - (b[0] + w * 0.5),
                };
                cursor += h + gap;
                deltas.push((id, dx, dy, b));
            }
        }
        LayoutMode::Grid => {
            let cols = input.columns.unwrap_or(2).clamp(1, MAX_LAYOUT_IDS);
            let rows = boxes.len().div_ceil(cols);
            let mut col_w = vec![0.0_f32; cols];
            let mut row_h = vec![0.0_f32; rows];
            for (idx, &(_, b)) in boxes.iter().enumerate() {
                let c = idx % cols;
                let r = idx / cols;
                col_w[c] = col_w[c].max(b[2] - b[0]);
                row_h[r] = row_h[r].max(b[3] - b[1]);
            }
            let total_w: f32 = col_w.iter().sum::<f32>() + gap * (cols.saturating_sub(1) as f32);
            let total_h: f32 =
                row_h.iter().sum::<f32>() + row_gap * (rows.saturating_sub(1) as f32);
            let (origin_x, origin_y) = if align == "center" {
                (
                    (board[0] + board[2] - total_w) * 0.5,
                    (board[1] + board[3] - total_h) * 0.5,
                )
            } else {
                (boxes[0].1[0], boxes[0].1[1])
            };
            let mut col_x = vec![origin_x; cols];
            for c in 1..cols {
                col_x[c] = col_x[c - 1] + col_w[c - 1] + gap;
            }
            let mut row_y = vec![origin_y; rows];
            for r in 1..rows {
                row_y[r] = row_y[r - 1] + row_h[r - 1] + row_gap;
            }
            for (idx, &(id, b)) in boxes.iter().enumerate() {
                let c = idx % cols;
                let r = idx / cols;
                let w = b[2] - b[0];
                let h = b[3] - b[1];
                let target_x = col_x[c] + (col_w[c] - w) * 0.5;
                let target_y = row_y[r] + (row_h[r] - h) * 0.5;
                deltas.push((id, target_x - b[0], target_y - b[1], b));
            }
        }
        LayoutMode::CenterInArtboard => {
            let bcx = (board[0] + board[2]) * 0.5;
            let bcy = (board[1] + board[3]) * 0.5;
            let ucx = (union[0] + union[2]) * 0.5;
            let ucy = (union[1] + union[3]) * 0.5;
            let dx = bcx - ucx;
            let dy = bcy - ucy;
            for &(id, b) in &boxes {
                deltas.push((id, dx, dy, b));
            }
        }
    }

    let cmds: Vec<Command> = deltas
        .iter()
        .filter(|&&(_, dx, dy, _)| dx.abs() > 1e-4 || dy.abs() > 1e-4)
        .map(|&(id, dx, dy, _)| Command::Transform {
            ids: vec![id],
            matrix: [1.0, 0.0, 0.0, 1.0, dx, dy],
        })
        .collect();
    if !cmds.is_empty() {
        editor.apply(&cmds)?;
    }

    let moved: Vec<Json> = deltas
        .iter()
        .map(|&(id, dx, dy, b)| {
            let nb = [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
            json!({
                "id": id,
                "dx": dx,
                "dy": dy,
                "x": nb[0],
                "y": nb[1],
                "width": nb[2] - nb[0],
                "height": nb[3] - nb[1],
            })
        })
        .collect();
    Ok(ToolResult::Json(json!({ "moved": moved })))
}
