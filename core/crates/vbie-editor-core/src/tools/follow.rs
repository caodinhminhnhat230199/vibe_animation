//! `follow_through`: bakes secondary motion. A damped spring chases the driver's posed value (rotation,
//! x, y ...) sampled over the animation; the follower gets the spring's lag behind the driver (a child
//! that already inherits the driver's motion) or the whole trailing motion (a free node), times a
//! gain, as linear keys at a fixed rate. One undo step.

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_format::Value;
use vbie_schema::{Kind, prop_by_name, props, types};

use crate::doc::float_or_default as float;
use crate::keyed::posed;
use crate::keyframe::{animatable, animation};
use crate::{EditError, Editor};

use super::{ToolResult, args, refs};

const MAX_KEYS: usize = 600;
const MAX_STIFFNESS: f32 = 10_000.0;
const MAX_DAMPING: f32 = 1_000.0;
/// Spring integration steps per second at least; stiffer or more damped springs take more so that
/// semi-implicit Euler stays stable (h * damping and h^2 * stiffness well under their limits of 2 and 4).
const SUBSTEP_RATE: f32 = 480.0;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FollowArgs {
    animation_id: u32,
    driver_id: u32,
    follower_id: u32,
    /// The driver's property the spring chases.
    #[serde(default = "rotation")]
    key: String,
    /// The follower's property that gets keys; defaults to `key`.
    follower_key: Option<String>,
    /// The follower is a child of the driver (inherits its motion): key only the lag.
    #[serde(default = "yes")]
    inherit: bool,
    #[serde(default = "one")]
    gain: f32,
    #[serde(default = "stiffness")]
    stiffness: f32,
    #[serde(default = "damping")]
    damping: f32,
    #[serde(default)]
    start_time: f32,
    /// Defaults to the animation's duration.
    end_time: Option<f32>,
    #[serde(default = "fps")]
    fps: f32,
}

fn rotation() -> String {
    "rotation".into()
}
const fn yes() -> bool {
    true
}
const fn one() -> f32 {
    1.0
}
const fn stiffness() -> f32 {
    120.0
}
const fn damping() -> f32 {
    10.0
}
const fn fps() -> f32 {
    30.0
}

/// `n + 1` evenly spaced times from `start` to exactly `end`.
pub(super) fn grid(start: f32, end: f32, n: usize) -> Vec<f32> {
    let step = (end - start) / n as f32;
    (0..=n)
        .map(|i| if i == n { end } else { start + step * i as f32 })
        .collect()
}

/// `id`'s float `key` posed in `animation` at each of `times`.
pub(super) fn sample(
    editor: &mut Editor,
    animation: u32,
    id: u32,
    key: u16,
    times: &[f32],
) -> Result<Vec<f32>, EditError> {
    times
        .iter()
        .map(|&t| {
            let pose = editor.preview.pose(&editor.doc, Some(animation), t)?;
            let inst = editor.preview.instance(editor.doc.document(), pose);
            let o = editor.doc.get(id).ok_or(EditError::UnknownId(id))?;
            Ok(posed(inst.as_deref(), o, key))
        })
        .collect()
}

/// The float property `name` when `type_key` can key it.
pub(super) fn float_key(name: &str, type_key: u16) -> Result<u16, EditError> {
    prop_by_name(name)
        .filter(|d| d.kind == Kind::Float && animatable(type_key, d.key))
        .map(|d| d.key)
        .ok_or_else(|| EditError::BadQuery(format!("{name} is not an animatable number here")))
}

/// Integrates a damped spring chasing `driven` (linear between samples spaced by `step` seconds).
/// When `cyclic` is true, runs one warmup pass to reach periodic steady-state and matches `last == first`
/// by linearly removing the tiny residual drift.
pub(super) fn simulate_spring(driven: &[f32], step: f32, k: f32, c: f32, cyclic: bool) -> Vec<f32> {
    if driven.is_empty() {
        return Vec::new();
    }
    let rate = SUBSTEP_RATE.max(2.0 * k.sqrt()).max(2.0 * c);
    let substeps = (step * rate).ceil().max(1.0) as usize;
    let h = step / substeps as f32;
    let (mut s, mut v) = (driven[0], 0.0_f32);
    if cyclic {
        for w in driven.windows(2) {
            for j in 1..=substeps {
                let target = w[0] + (w[1] - w[0]) * j as f32 / substeps as f32;
                v += (k * (target - s) - c * v) * h;
                s += v * h;
            }
        }
    }
    let mut values = Vec::with_capacity(driven.len());
    values.push(s);
    for w in driven.windows(2) {
        for j in 1..=substeps {
            let target = w[0] + (w[1] - w[0]) * j as f32 / substeps as f32;
            v += (k * (target - s) - c * v) * h;
            s += v * h;
        }
        values.push(s);
    }
    if cyclic && values.len() >= 2 {
        let last = values.len() - 1;
        let drift = values[last] - values[0];
        for (i, val) in values.iter_mut().enumerate() {
            *val -= drift * (i as f32 / last as f32);
        }
        values[last] = values[0];
    }
    values
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: FollowArgs = args(value)?;
    let anim = animation(&editor.doc, input.animation_id)?;
    let end = input.end_time.unwrap_or(float(anim, props::DURATION));
    let (start, k, c) = (input.start_time, input.stiffness, input.damping);
    let span = end - start;
    let n = (span * input.fps).round();
    if ![start, end, k, c, input.gain, input.fps]
        .iter()
        .all(|v| v.is_finite())
        || start < 0.0
        || span <= 0.0
        || !(k > 0.0 && k <= MAX_STIFFNESS)
        || !(0.0..=MAX_DAMPING).contains(&c)
        || input.fps <= 0.0
        || !(1.0..=(MAX_KEYS - 1) as f32).contains(&n)
    {
        return Err(EditError::BadQuery(format!(
            "need 0 <= startTime < endTime, stiffness in (0, {MAX_STIFFNESS}], damping in [0, {MAX_DAMPING}] and at most {MAX_KEYS} keys at fps"
        )));
    }
    let n = n as usize;
    let driver = editor
        .doc
        .get(input.driver_id)
        .ok_or(EditError::UnknownId(input.driver_id))?;
    let driver_key = float_key(&input.key, driver.type_key)?;
    let follower = editor
        .doc
        .get(input.follower_id)
        .ok_or(EditError::UnknownId(input.follower_id))?;
    let follower_name = input.follower_key.as_deref().unwrap_or(&input.key);
    let follower_key = float_key(follower_name, follower.type_key)?;

    let step = span / n as f32;
    let times = grid(start, end, n);
    // The follower's own animated value where the range starts (its keys there are about to be replaced).
    let base = sample(
        editor,
        input.animation_id,
        input.follower_id,
        follower_key,
        &[start],
    )?[0];
    let driven = sample(
        editor,
        input.animation_id,
        input.driver_id,
        driver_key,
        &times,
    )?;

    // The spring starts at rest on the driver and chases it (driver linear between samples).
    let values = simulate_spring(&driven, step, k, c, false);
    let reference = |i: usize| if input.inherit { driven[i] } else { driven[0] };
    if !values.iter().all(|v| v.is_finite()) || !base.is_finite() {
        return Err(EditError::BadQuery(
            "the spring did not settle to finite values".into(),
        ));
    }

    // Keys the follower already has on that property within the range are replaced.
    let doc = &editor.doc;
    let stale: Vec<u32> =
        crate::keyframe_edit::object_keyframes(doc, input.animation_id, input.follower_id)?
            .into_iter()
            .filter(|&id| {
                doc.get(id).is_some_and(|key| {
                    let time = float(key, props::TIME);
                    let on_prop = key.parent_id().and_then(|p| doc.get(p)).is_some_and(|p| {
                        p.type_key == types::KEYED_PROPERTY
                            && matches!(p.get(props::PROPERTY), Some(Value::Uint(u)) if *u == u32::from(follower_key))
                    });
                    on_prop && time >= start - 1e-4 && time <= end + 1e-4
                })
            })
            .collect();
    let mut commands: Vec<Json> = stale
        .iter()
        .map(|id| json!({"op": "delete", "id": id}))
        .collect();
    let linear = json!({"type": "linear"});
    for (i, (s, time)) in values.iter().zip(&times).enumerate() {
        let value = base + input.gain * (s - reference(i));
        commands.push(
            json!({"op": "setKeyframe", "animationId": input.animation_id, "id": input.follower_id,
            "key": follower_name, "time": time, "value": value, "interpolation": linear}),
        );
    }

    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = (|| {
        for chunk in commands.chunks(250) {
            refs::apply_commands_with_refs(editor, &json!({ "commands": chunk }))?;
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
    Ok(ToolResult::Json(
        json!({"keys": n + 1, "followerKey": follower_name, "replaced": stale.len()}),
    ))
}
