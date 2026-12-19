//! `morph_path`: morphs one PointsPath into another with a different vertex count. Both outlines are
//! resampled to the same number of points by arc length, the target's start is rotated to the point
//! nearest the source's start, the source's vertices are replaced by the samples and each sample's
//! x/y is keyed from the source outline to the target outline. One undo step.

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_format::Value;
use vbie_schema::{props, types};

use crate::doc::float_or_default as float;
use crate::{EditDocument, EditError, Editor};

use super::{ToolResult, args, refs};

const DEFAULT_SAMPLES: usize = 32;
const MAX_SAMPLES: usize = 48;
/// Bezier steps per segment when measuring arc length.
const STEPS: usize = 24;

type Point = [f64; 2];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MorphArgs {
    animation_id: u32,
    path_id: u32,
    target_path_id: u32,
    #[serde(default)]
    start_time: f32,
    duration: f32,
    samples: Option<usize>,
    interpolation: Option<Json>,
}

/// The outline of a PointsPath as a dense polyline in its own local space, and whether it is closed.
fn outline(doc: &EditDocument, path: u32) -> Result<(Vec<Point>, bool), EditError> {
    let obj = doc.get(path).ok_or(EditError::UnknownId(path))?;
    if obj.type_key != types::POINTS_PATH {
        return Err(EditError::BadQuery(format!("{path} is not a PointsPath")));
    }
    let closed = matches!(obj.get(props::CLOSED), Some(Value::Bool(true)));
    let verts: Vec<_> = doc
        .children(Some(path))
        .into_iter()
        .filter_map(|id| doc.get(id))
        .filter(|o| o.type_key == types::VERTEX)
        .map(|v| {
            let f = |k| f64::from(float(v, k));
            (
                [f(props::X), f(props::Y)],
                [f(props::IN_X), f(props::IN_Y)],
                [f(props::OUT_X), f(props::OUT_Y)],
            )
        })
        .collect();
    if verts.len() < 2 {
        return Err(EditError::BadQuery(format!(
            "PointsPath {path} needs at least 2 vertices"
        )));
    }
    let segments = if closed { verts.len() } else { verts.len() - 1 };
    let mut points = vec![verts[0].0];
    for i in 0..segments {
        let (a, _, out) = verts[i];
        let (b, inh, _) = verts[(i + 1) % verts.len()];
        let (c1, c2) = (
            [a[0] + out[0], a[1] + out[1]],
            [b[0] + inh[0], b[1] + inh[1]],
        );
        for s in 1..=STEPS {
            let t = s as f64 / STEPS as f64;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            points.push(std::array::from_fn(|k| {
                w[0] * a[k] + w[1] * c1[k] + w[2] * c2[k] + w[3] * b[k]
            }));
        }
    }
    Ok((points, closed))
}

/// `n` points evenly spaced by arc length along `line` (a closed outline does not repeat its start).
fn resample(line: &[Point], n: usize, closed: bool) -> Vec<Point> {
    let len = |a: Point, b: Point| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let mut cumulative = vec![0.0];
    for w in line.windows(2) {
        cumulative.push(cumulative.last().copied().unwrap_or(0.0) + len(w[0], w[1]));
    }
    let total = cumulative.last().copied().unwrap_or(0.0);
    let spacing = if closed {
        total / n as f64
    } else {
        total / (n - 1).max(1) as f64
    };
    let mut at = 0;
    (0..n)
        .map(|i| {
            let d = spacing * i as f64;
            while at + 1 < cumulative.len() - 1 && cumulative[at + 1] < d {
                at += 1;
            }
            let (d0, d1) = (
                cumulative[at],
                cumulative[(at + 1).min(cumulative.len() - 1)],
            );
            let t = if d1 > d0 {
                ((d - d0) / (d1 - d0)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (a, b) = (line[at], line[(at + 1).min(line.len() - 1)]);
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        })
        .collect()
}

/// `target` rotated so it starts at its point nearest `start` (closed outlines only).
fn align(target: Vec<Point>, start: Point) -> Vec<Point> {
    let d = |p: &Point| (p[0] - start[0]).powi(2) + (p[1] - start[1]).powi(2);
    let best = (0..target.len())
        .min_by(|&a, &b| d(&target[a]).total_cmp(&d(&target[b])))
        .unwrap_or(0);
    let mut out = target;
    out.rotate_left(best);
    out
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: MorphArgs = args(value)?;
    let n = input.samples.unwrap_or(DEFAULT_SAMPLES);
    if !(3..=MAX_SAMPLES).contains(&n)
        || !input.duration.is_finite()
        || input.duration <= 0.0
        || !input.start_time.is_finite()
    {
        return Err(EditError::BadQuery(format!(
            "samples must be 3..={MAX_SAMPLES} and duration positive"
        )));
    }
    let (from_line, closed) = outline(&editor.doc, input.path_id)?;
    let (to_line, to_closed) = outline(&editor.doc, input.target_path_id)?;
    let from = resample(&from_line, n, closed);
    let to = resample(&to_line, n, to_closed);
    let to = if closed && to_closed {
        align(to, from[0])
    } else {
        to
    };
    let old: Vec<u32> = editor
        .doc
        .children(Some(input.path_id))
        .into_iter()
        .filter(|&id| {
            editor
                .doc
                .get(id)
                .is_some_and(|o| o.type_key == types::VERTEX)
        })
        .collect();
    let ease = input
        .interpolation
        .unwrap_or_else(|| json!({"type": "preset", "name": "easeInOut"}));
    let (t0, t1) = (input.start_time, input.start_time + input.duration);
    let mut commands = Vec::new();
    for (i, (a, b)) in from.iter().zip(&to).enumerate() {
        let r = format!("$v{i}");
        commands.push(
            json!({"op": "create", "ref": r, "object": {"type": "Vertex", "parentId": input.path_id,
            "props": {"x": a[0] as f32, "y": a[1] as f32}}}),
        );
        for (k, axis) in [("x", 0), ("y", 1)] {
            commands.push(
                json!({"op": "setKeyframe", "animationId": input.animation_id, "id": r, "key": k,
                "time": t0, "value": a[axis] as f32, "interpolation": ease}),
            );
            commands.push(
                json!({"op": "setKeyframe", "animationId": input.animation_id, "id": r, "key": k,
                "time": t1, "value": b[axis] as f32}),
            );
        }
    }
    // One transaction: the old vertices go in batches (a traced path may have hundreds), then the samples.
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = (|| {
        for chunk in old.chunks(200) {
            let deletes: Vec<Json> = chunk
                .iter()
                .map(|id| json!({"op": "delete", "id": id}))
                .collect();
            refs::apply_commands_with_refs(editor, &json!({ "commands": deletes }))?;
        }
        refs::apply_commands_with_refs(editor, &json!({ "commands": commands }))
    })();
    match (needs_tx, result) {
        (true, Ok(_)) => editor.commit()?,
        (true, Err(e)) => {
            let _ = editor.rollback();
            return Err(e);
        }
        (false, r) => {
            r?;
        }
    }
    Ok(ToolResult::Json(
        json!({"pathId": input.path_id, "vertices": n, "closed": closed}),
    ))
}
