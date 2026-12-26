//! `repeat_node`: repeats a node in a ring, grid or line (clone_subtree under the hood) and, with an
//! animation, gives every copy the source's keys on that node shifted by its place in the row and
//! offset to its position, so one motion ripples through the copies. One undo step.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_runtime::Instance;
use vbie_schema::{prop_def, props, types};

use crate::doc::float_or_default as float;
use crate::keyframe::{interpolation_of, is_keyframe};
use crate::measure::measure;
use crate::preview::Pose;
use crate::{EditError, Editor};

use super::{ToolResult, args, clone, refs};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Layout {
    Ring,
    Grid,
    Line,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RepeatArgs {
    source_id: u32,
    /// Copies in total, the source included.
    count: usize,
    layout: Layout,
    /// Ring radius.
    #[serde(default = "radius")]
    radius: f32,
    /// Ring center; defaults to the middle of the source (the source moves onto the ring).
    center: Option<[f32; 2]>,
    /// Ring: turn each copy to face outward.
    #[serde(default)]
    rotate: bool,
    /// Grid columns.
    #[serde(default = "columns")]
    columns: usize,
    /// Grid and line step between copies.
    #[serde(default = "spacing")]
    spacing: [f32; 2],
    animation_id: Option<u32>,
    #[serde(default)]
    delay: f32,
}

const fn radius() -> f32 {
    60.0
}
const fn columns() -> usize {
    4
}
const fn spacing() -> [f32; 2] {
    [40.0, 40.0]
}

/// From the node's origin to the middle of its box, in its parent's space. An imported or grouped
/// layer has its origin at a corner or elsewhere, and a ring turns the copies about it.
fn middle(editor: &mut Editor, id: u32) -> [f32; 2] {
    let inst = editor
        .preview
        .instance(editor.doc.document(), Pose::BASE)
        .map(|i| &*i);
    let nodes = inst.map(Instance::nodes).unwrap_or_default();
    let Some(m) = measure(&editor.doc, &nodes, inst, &HashSet::from([id]), Some(id)) else {
        return [0.0; 2];
    };
    let world = |id| nodes.iter().find(|n| n.id == id).map(|n| n.world.0);
    let Some([.., ox, oy]) = world(id) else {
        return [0.0; 2];
    };
    let [x0, y0, x1, y1] = m.local;
    let [x, y] = m.at((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (dx, dy) = (x - ox, y - oy);
    let parent = editor.doc.get(id).and_then(|o| o.parent_id());
    let [a, b, c, d, ..] = parent
        .and_then(world)
        .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let det = a * d - b * c;
    let out = [(d * dx - c * dy) / det, (a * dy - b * dx) / det];
    if out.iter().all(|v| v.is_finite()) {
        out
    } else {
        [0.0; 2]
    }
}

/// Position and added rotation of copy `i` of `n`; `mid` is [`middle`] of the source.
fn place(input: &RepeatArgs, origin: [f32; 2], mid: [f32; 2], i: usize) -> ([f32; 2], f32) {
    match input.layout {
        Layout::Ring => {
            let [cx, cy] = input
                .center
                .unwrap_or([origin[0] + mid[0], origin[1] + mid[1]]);
            let angle =
                i as f32 * std::f32::consts::TAU / input.count as f32 - std::f32::consts::FRAC_PI_2;
            let turn = if input.rotate {
                angle + std::f32::consts::FRAC_PI_2
            } else {
                0.0
            };
            let (sin, cos) = turn.sin_cos();
            (
                [
                    cx + input.radius * angle.cos() - (cos * mid[0] - sin * mid[1]),
                    cy + input.radius * angle.sin() - (sin * mid[0] + cos * mid[1]),
                ],
                turn,
            )
        }
        Layout::Grid => {
            let (col, row) = (i % input.columns.max(1), i / input.columns.max(1));
            (
                [
                    origin[0] + col as f32 * input.spacing[0],
                    origin[1] + row as f32 * input.spacing[1],
                ],
                0.0,
            )
        }
        Layout::Line => (
            [
                origin[0] + i as f32 * input.spacing[0],
                origin[1] + i as f32 * input.spacing[1],
            ],
            0.0,
        ),
    }
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: RepeatArgs = args(value)?;
    let finite = [
        input.radius,
        input.delay,
        input.spacing[0],
        input.spacing[1],
    ]
    .iter()
    .all(|v| v.is_finite())
        && input.center.is_none_or(|c| c.iter().all(|v| v.is_finite()));
    if !(2..=33).contains(&input.count) || !finite || input.delay < 0.0 || input.columns == 0 {
        return Err(EditError::BadQuery(
            "count must be 2..=33 with finite radius, spacing, center and delay >= 0".into(),
        ));
    }
    let source = editor
        .doc
        .get(input.source_id)
        .ok_or(EditError::UnknownId(input.source_id))?;
    let origin = [float(source, props::X), float(source, props::Y)];
    let base_rotation = float(source, props::ROTATION);
    let mid = match input.layout {
        Layout::Ring => middle(editor, input.source_id),
        Layout::Grid | Layout::Line => [0.0; 2],
    };
    let places: Vec<_> = (0..input.count)
        .map(|i| place(&input, origin, mid, i))
        .collect();
    // The source's own keys in the animation: (property, time, value, easing).
    let keys = match input.animation_id {
        Some(anim) => source_keys(editor, anim, input.source_id)?,
        None => Vec::new(),
    };
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = (|| -> Result<Json, EditError> {
        let overrides: Vec<Json> = places[1..]
            .iter()
            .enumerate()
            .map(|(i, ([x, y], turn))| json!({"x": x, "y": y, "rotation": base_rotation + turn, "name": format!("{} {}", source_name(editor, input.source_id), i + 2)}))
            .collect();
        let cloned = match clone::call(
            editor,
            &json!({"sourceId": input.source_id, "count": input.count - 1, "overrides": overrides}),
        )? {
            ToolResult::Json(v) => v,
            ToolResult::Png(_) => return Err(EditError::BadQuery("unexpected image".into())),
        };
        let mut ids = vec![json!(input.source_id)];
        ids.extend(cloned["roots"].as_array().cloned().unwrap_or_default());
        let (([sx, sy], turn0), anim) = (places[0], input.animation_id);
        let mut commands = vec![
            json!({"op": "set", "id": input.source_id, "key": "x", "value": sx}),
            json!({"op": "set", "id": input.source_id, "key": "y", "value": sy}),
            json!({"op": "set", "id": input.source_id, "key": "rotation", "value": base_rotation + turn0}),
        ];
        if let Some(anim) = anim {
            for (i, (id, ([x, y], turn))) in ids.iter().zip(&places).enumerate() {
                for (key, time, value, ease) in &keys {
                    let shifted = match key.as_str() {
                        "x" => value - origin[0] + x,
                        "y" => value - origin[1] + y,
                        "rotation" => value + turn,
                        _ => *value,
                    };
                    commands.push(json!({"op": "setKeyframe", "animationId": anim, "id": id, "key": key,
                        "time": time + input.delay * i as f32, "value": shifted, "interpolation": ease}));
                }
            }
        }
        for chunk in commands.chunks(250) {
            refs::apply_commands_with_refs(editor, &json!({ "commands": chunk }))?;
        }
        Ok(json!({"ids": ids, "keysPerCopy": keys.len()}))
    })();
    match (needs_tx, result) {
        (true, Ok(v)) => {
            editor.commit()?;
            Ok(ToolResult::Json(v))
        }
        (true, Err(e)) => {
            let _ = editor.rollback();
            Err(e)
        }
        (false, r) => r.map(ToolResult::Json),
    }
}

fn source_name(editor: &Editor, id: u32) -> String {
    editor
        .doc
        .get(id)
        .map(|o| o.string(props::NAME).to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Copy".into())
}

/// The float keys `node` has in `animation`, sorted by time.
fn source_keys(
    editor: &Editor,
    animation: u32,
    node: u32,
) -> Result<Vec<(String, f32, f32, Json)>, EditError> {
    let doc = &editor.doc;
    let mut out = Vec::new();
    for kp in crate::keyframe_edit::object_keyframes(doc, animation, node)? {
        let Some(k) = doc
            .get(kp)
            .filter(|o| is_keyframe(o) && o.type_key == types::KEYFRAME)
        else {
            continue;
        };
        let Some(prop) =
            k.parent_id()
                .and_then(|p| doc.get(p))
                .and_then(|p| match p.get(props::PROPERTY) {
                    Some(vbie_format::Value::Uint(key)) => {
                        u16::try_from(*key).ok().and_then(prop_def)
                    }
                    _ => None,
                })
        else {
            continue;
        };
        let ease = serde_json::to_value(interpolation_of(doc, k))
            .map_err(|e| EditError::BadQuery(e.to_string()))?;
        out.push((
            prop.name.to_owned(),
            float(k, props::TIME),
            float(k, props::VALUE),
            ease,
        ));
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    Ok(out)
}
