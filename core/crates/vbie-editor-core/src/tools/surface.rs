//! Surface effects baked from existing format pieces. `motion_blur` adds a LayerBlur to a node and
//! keys its radius from the node's posed speed; `sheen` adds a second fill to a shape whose linear
//! gradient band (clear, highlight, clear) sweeps across the shape's own bounds. One undo step each.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_runtime::Instance;
use vbie_schema::{props, types};

use crate::doc::float_or_default as float;
use crate::keyframe::animation;
use crate::measure::measure;
use crate::preview::Pose;
use crate::{EditError, Editor};

use super::follow::{grid, sample};
use super::{ToolResult, args, refs};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BlurArgs {
    animation_id: u32,
    id: u32,
    /// Blur radius per px/s of speed.
    #[serde(default = "strength")]
    strength: f32,
    #[serde(default = "max_radius")]
    max_radius: f32,
    #[serde(default)]
    start_time: f32,
    end_time: Option<f32>,
    #[serde(default = "fps")]
    fps: f32,
}

const fn strength() -> f32 {
    0.02
}
const fn max_radius() -> f32 {
    12.0
}
const fn fps() -> f32 {
    30.0
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SheenArgs {
    animation_id: u32,
    id: u32,
    #[serde(default)]
    start_time: f32,
    #[serde(default = "duration")]
    duration: f32,
    /// Radians; the band moves along this direction (0 = left to right).
    #[serde(default = "angle")]
    angle: f32,
    /// Band width in the shape's units; defaults to 40% of its larger side.
    width: Option<f32>,
    #[serde(default = "white")]
    color: String,
    #[serde(default = "opacity")]
    opacity: f32,
}

const fn duration() -> f32 {
    0.6
}
const fn angle() -> f32 {
    0.35
}
fn white() -> String {
    "#FFFFFF".into()
}
const fn opacity() -> f32 {
    0.55
}

pub(super) fn bad(message: &str) -> EditError {
    EditError::BadQuery(message.into())
}

/// Runs `commands` in batches as one undo step (joins an open transaction).
fn apply(editor: &mut Editor, commands: &[Json]) -> Result<Json, EditError> {
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let mut first = Json::Null;
    let result = (|| {
        for chunk in commands.chunks(250) {
            let out = refs::apply_commands_with_refs(editor, &json!({ "commands": chunk }))?;
            if let (true, ToolResult::Json(out)) = (first.is_null(), out) {
                first = out;
            }
        }
        Ok(())
    })();
    match (needs_tx, result) {
        (true, Ok(())) => editor.commit()?,
        (true, Err(e)) => {
            let _ = editor.rollback();
            return Err(e);
        }
        (false, r) => r?,
    }
    Ok(first)
}

pub(super) fn motion_blur(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: BlurArgs = args(value)?;
    let end = input.end_time.unwrap_or(float(
        animation(&editor.doc, input.animation_id)?,
        props::DURATION,
    ));
    let (start, fps) = (input.start_time, input.fps);
    let n = ((end - start) * fps).round();
    let numbers = [start, end, fps, input.strength, input.max_radius];
    if !numbers.iter().all(|v| v.is_finite())
        || start < 0.0
        || end <= start
        || fps <= 0.0
        || input.strength <= 0.0
        || input.max_radius <= 0.0
        || !(1.0..=599.0).contains(&n)
    {
        return Err(bad(
            "need 0 <= startTime < endTime, strength > 0, maxRadius > 0 and at most 600 samples",
        ));
    }
    editor
        .doc
        .get(input.id)
        .ok_or(EditError::UnknownId(input.id))?;
    let times = grid(start, end, n as usize);
    let xs = sample(editor, input.animation_id, input.id, props::X, &times)?;
    let ys = sample(editor, input.animation_id, input.id, props::Y, &times)?;
    let last = times.len() - 1;
    let radii: Vec<f32> = (0..=last)
        .map(|i| {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(last));
            let speed = (xs[b] - xs[a]).hypot(ys[b] - ys[a]) / (times[b] - times[a]);
            (speed * input.strength).min(input.max_radius)
        })
        .collect();
    let mut commands = vec![
        json!({"op": "create", "ref": "$blur", "object": {"type": "LayerBlur",
        "parentId": input.id, "props": {"blurRadius": radii[0]}}}),
    ];
    let linear = json!({"type": "linear"});
    for i in 0..=last {
        // A run of equal radii keeps only its ends.
        let inner = i > 0 && i < last && radii[i] == radii[i - 1] && radii[i] == radii[i + 1];
        if !inner {
            commands.push(
                json!({"op": "setKeyframe", "animationId": input.animation_id, "id": "$blur",
                "key": "blurRadius", "time": times[i], "value": radii[i], "interpolation": linear}),
            );
        }
    }
    let out = apply(editor, &commands)?;
    Ok(ToolResult::Json(
        json!({"blurId": out["refs"]["$blur"], "keys": commands.len() - 1}),
    ))
}

/// `#RRGGBB` as `#AARRGGBB` with `alpha`.
fn argb(hex: &str, alpha: f32) -> Option<String> {
    let rgb = hex
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))?;
    Some(format!(
        "#{:02X}{}",
        (alpha * 255.0) as u8,
        rgb.to_ascii_uppercase()
    ))
}

pub(super) fn sheen(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: SheenArgs = args(value)?;
    let numbers = [input.start_time, input.duration, input.angle, input.opacity];
    if !numbers.iter().all(|v| v.is_finite())
        || input.start_time < 0.0
        || input.duration <= 0.0
        || !(0.0..=1.0).contains(&input.opacity)
        || input.width.is_some_and(|w| !w.is_finite() || w <= 0.0)
    {
        return Err(bad(
            "need startTime >= 0, duration > 0, width > 0 and opacity in 0..=1",
        ));
    }
    let (Some(clear), Some(light)) = (argb(&input.color, 0.0), argb(&input.color, input.opacity))
    else {
        return Err(bad("color must be #RRGGBB"));
    };
    animation(&editor.doc, input.animation_id)?;
    let shape = editor
        .doc
        .get(input.id)
        .ok_or(EditError::UnknownId(input.id))?;
    if shape.type_key != types::SHAPE {
        return Err(bad("sheen needs a Shape"));
    }
    // The shape's own bounds, in the space its paint uses.
    let inst = editor
        .preview
        .instance(editor.doc.document(), Pose::BASE)
        .map(|i| &*i);
    let nodes = inst.map(Instance::nodes).unwrap_or_default();
    let ids = HashSet::from([input.id]);
    let [x0, y0, x1, y1] = measure(&editor.doc, &nodes, inst, &ids, Some(input.id))
        .ok_or_else(|| bad("the shape has no geometry"))?
        .local;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (ux, uy) = (input.angle.cos(), input.angle.sin());
    let reach = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        .iter()
        .map(|(x, y)| (x - cx) * ux + (y - cy) * uy)
        .fold(0.0_f32, f32::max);
    let width = input.width.unwrap_or(0.4 * (x1 - x0).max(y1 - y0));
    // The band's start point travels from fully before the box to fully past it.
    let (from, to) = (-reach - width, reach);
    let (t0, t1) = (input.start_time, input.start_time + input.duration);
    let fill = shape_children(editor, input.id);
    let mut commands = vec![
        json!({"op": "create", "ref": "$fill", "index": fill, "object": {"type": "Fill", "parentId": input.id,
        "children": [{"type": "LinearGradient", "ref": "$paint", "props": {
            "startX": cx + ux * from, "startY": cy + uy * from,
            "endX": cx + ux * (from + width), "endY": cy + uy * (from + width)},
        "children": [
            {"type": "GradientStop", "props": {"position": 0, "color": clear}},
            {"type": "GradientStop", "props": {"position": 0.5, "color": light}},
            {"type": "GradientStop", "props": {"position": 1, "color": clear}}]}]}}),
    ];
    let ease = json!({"type": "preset", "name": "easeInOut"});
    for (time, d) in [(t0, from), (t1, to)] {
        for (key, v) in [
            ("startX", cx + ux * d),
            ("startY", cy + uy * d),
            ("endX", cx + ux * (d + width)),
            ("endY", cy + uy * (d + width)),
        ] {
            commands.push(
                json!({"op": "setKeyframe", "animationId": input.animation_id, "id": "$paint",
                "key": key, "time": time, "value": v, "interpolation": ease}),
            );
        }
    }
    let out = apply(editor, &commands)?;
    Ok(ToolResult::Json(
        json!({"fillId": out["refs"]["$fill"], "gradientId": out["refs"]["$paint"]}),
    ))
}

/// Where a new fill goes: after the shape's existing fills, before its strokes.
fn shape_children(editor: &Editor, id: u32) -> usize {
    let kids = editor.doc.children(Some(id));
    kids.iter()
        .rposition(|&c| editor.doc.get(c).is_some_and(|o| o.type_key == types::FILL))
        .map_or(kids.len(), |i| i + 1)
}
