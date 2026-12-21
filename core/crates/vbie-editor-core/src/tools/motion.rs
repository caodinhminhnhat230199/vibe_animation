//! Expressive `animate_preset` tool generating cubic/spring keyframes with optional stagger.

use serde::Deserialize;
use serde_json::json;
use vbie_format::Value;
use vbie_schema::{props, types};

use crate::doc::float_or_default;
use crate::{Command, EditDocument, EditError, Editor, Interpolation, Key};

use super::motion_char::{self, CharArgs, CharPreset};
use super::motion_fx::{self, FxPreset, FxTarget};
use super::{ToolResult, args};

const MAX_TARGETS: usize = 32;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum MotionPreset {
    FadeIn,
    PopIn,
    SlideUp,
    PulseGlow,
    HoverLift,
    PressSquish,
    BorderSweep,
    #[serde(untagged)]
    Char(CharPreset),
    #[serde(untagged)]
    Fx(FxPreset),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AnimatePresetArg {
    animation_id: u32,
    targets: Vec<u32>,
    preset: MotionPreset,
    #[serde(default)]
    start_time: f32,
    duration: f32,
    #[serde(default)]
    stagger: f32,
    intensity: Option<f32>,
    /// Burst start and suck-in end in the targets' parent space; defaults to their mean position.
    center: Option<[f32; 2]>,
    /// Wiggle and flicker randomness; the same seed gives the same motion.
    #[serde(default)]
    seed: u64,
}

pub(super) fn find_trim_paths(doc: &EditDocument, root: u32, out: &mut Vec<u32>) {
    let Some(obj) = doc.get(root) else {
        return;
    };
    if obj.type_key == types::TRIM_PATH {
        out.push(root);
        return;
    }
    for child in doc.children(Some(root)) {
        find_trim_paths(doc, child, out);
    }
}

fn has_effect(doc: &EditDocument, id: u32) -> bool {
    doc.get(id)
        .and_then(|o| o.get(props::EFFECT_MODE))
        .is_some_and(|v| !matches!(v, Value::Enum(0)))
}

fn push_key(cmds: &mut Vec<Command>, animation_id: u32, id: u32, key: &str, time: f32, value: f32) {
    cmds.push(Command::SetKeyframe {
        animation_id,
        id,
        key: Key::Name(key.to_owned()),
        time,
        value: json!(value),
        interpolation: None,
    });
}

fn ease_out() -> Interpolation {
    Interpolation::Cubic {
        x1: 0.22,
        y1: 1.0,
        x2: 0.36,
        y2: 1.0,
    }
}

fn ease_in_out() -> Interpolation {
    Interpolation::Cubic {
        x1: 0.45,
        y1: 0.0,
        x2: 0.55,
        y2: 1.0,
    }
}

fn snappy_spring() -> Interpolation {
    Interpolation::Spring {
        mass: Some(1.0),
        stiffness: Some(260.0),
        damping: Some(18.0),
        settle: None,
    }
}

pub(super) fn call(
    editor: &mut Editor,
    value: &serde_json::Value,
) -> Result<ToolResult, EditError> {
    let input: AnimatePresetArg = args(value)?;
    if input.targets.is_empty() || input.targets.len() > MAX_TARGETS {
        return Err(EditError::BadQuery(format!(
            "targets must contain 1..={MAX_TARGETS} node IDs"
        )));
    }
    if !input.start_time.is_finite()
        || input.start_time < 0.0
        || !input.duration.is_finite()
        || !(0.01..=60.0).contains(&input.duration)
        || !input.stagger.is_finite()
        || !(0.0..=5.0).contains(&input.stagger)
    {
        return Err(EditError::BadQuery(
            "startTime, duration (0.01..=60), and stagger (0..=5) must be valid finite numbers"
                .into(),
        ));
    }
    let intensity = input.intensity.unwrap_or(1.0);
    let (min_intensity, max_intensity) = if matches!(input.preset, MotionPreset::Char(_)) {
        (0.0, 1.0)
    } else {
        (0.1, 3.0)
    };
    if !intensity.is_finite() || !(min_intensity..=max_intensity).contains(&intensity) {
        return Err(EditError::BadQuery(format!(
            "intensity must be finite and within {min_intensity}..={max_intensity}"
        )));
    }
    let anim = editor
        .doc
        .get(input.animation_id)
        .ok_or(EditError::NotAnimation(input.animation_id))?;
    if anim.type_key != types::ANIMATION {
        return Err(EditError::NotAnimation(input.animation_id));
    }

    if let MotionPreset::Char(preset) = input.preset {
        let created = motion_char::apply(
            editor,
            preset,
            &CharArgs {
                animation_id: input.animation_id,
                targets: &input.targets,
                start_time: input.start_time,
                duration: input.duration,
                stagger: input.stagger,
                intensity,
                seed: input.seed,
            },
        )?;
        return Ok(ToolResult::Json(json!({
            "createdKeyframes": created,
            "animationId": input.animation_id,
        })));
    }

    let mut key_cmds: Vec<Command> = Vec::new();
    let mut easing_plan: Vec<(u32, &'static str, f32, Interpolation)> = Vec::new();

    for (idx, &target) in input.targets.iter().enumerate() {
        let obj = editor.doc.get(target).ok_or(EditError::UnknownId(target))?;
        let t0 = input.start_time + input.stagger * (idx as f32);
        let t_mid = t0 + input.duration * 0.55;
        let t1 = t0 + input.duration;
        let base_y = float_or_default(obj, props::Y);
        let base_sx = float_or_default(obj, props::SCALE_X);
        let base_sy = float_or_default(obj, props::SCALE_Y);
        let base_op = float_or_default(obj, props::OPACITY);

        match input.preset {
            MotionPreset::Fx(preset) => {
                let center = match input.center {
                    Some(c) if c.iter().all(|v| v.is_finite()) => c,
                    Some(_) => return Err(EditError::BadQuery("center must be finite".into())),
                    None => motion_fx::centroid(&editor.doc, &input.targets),
                };
                let fx = FxTarget {
                    id: target,
                    t0,
                    duration: input.duration,
                    intensity,
                    center,
                    seed: input.seed,
                };
                key_cmds.extend(motion_fx::keys(
                    &editor.doc,
                    input.animation_id,
                    preset,
                    &fx,
                )?);
            }
            MotionPreset::FadeIn => {
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t0,
                    0.0,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t1,
                    base_op,
                );
                easing_plan.push((target, "opacity", t0, ease_out()));
            }
            MotionPreset::PopIn => {
                let start_s = (0.65_f32 / intensity.sqrt()).clamp(0.2, 0.9);
                let over_s = 1.0 + 0.08 * intensity;
                for (prop, base) in [("scaleX", base_sx), ("scaleY", base_sy)] {
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        target,
                        prop,
                        t0,
                        base * start_s,
                    );
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        target,
                        prop,
                        t_mid,
                        base * over_s,
                    );
                    push_key(&mut key_cmds, input.animation_id, target, prop, t1, base);
                    easing_plan.push((target, prop, t0, ease_out()));
                    easing_plan.push((target, prop, t_mid, snappy_spring()));
                }
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t0,
                    0.0,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t_mid,
                    base_op,
                );
                easing_plan.push((target, "opacity", t0, ease_out()));
            }
            MotionPreset::SlideUp => {
                let lift = 28.0 * intensity;
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "y",
                    t0,
                    base_y + lift,
                );
                push_key(&mut key_cmds, input.animation_id, target, "y", t1, base_y);
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t0,
                    0.0,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t1,
                    base_op,
                );
                easing_plan.push((target, "y", t0, ease_out()));
                easing_plan.push((target, "opacity", t0, ease_out()));
            }
            MotionPreset::PulseGlow => {
                let half = t0 + input.duration * 0.5;
                if has_effect(&editor.doc, target) {
                    let base_r = float_or_default(obj, props::EFFECT_RADIUS);
                    let peak_r = (base_r + 10.0 * intensity).min(32.0);
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        target,
                        "effectRadius",
                        t0,
                        base_r,
                    );
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        target,
                        "effectRadius",
                        half,
                        peak_r,
                    );
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        target,
                        "effectRadius",
                        t1,
                        base_r,
                    );
                    easing_plan.push((target, "effectRadius", t0, ease_in_out()));
                    easing_plan.push((target, "effectRadius", half, ease_in_out()));
                } else {
                    let peak = 1.0 + 0.06 * intensity;
                    for (prop, base) in [("scaleX", base_sx), ("scaleY", base_sy)] {
                        push_key(&mut key_cmds, input.animation_id, target, prop, t0, base);
                        push_key(
                            &mut key_cmds,
                            input.animation_id,
                            target,
                            prop,
                            half,
                            base * peak,
                        );
                        push_key(&mut key_cmds, input.animation_id, target, prop, t1, base);
                        easing_plan.push((target, prop, t0, ease_in_out()));
                        easing_plan.push((target, prop, half, ease_in_out()));
                    }
                }
                let dim = (base_op * (1.0 - 0.18 * intensity)).clamp(0.35, 1.0);
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t0,
                    dim,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    half,
                    base_op,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "opacity",
                    t1,
                    dim,
                );
                easing_plan.push((target, "opacity", t0, ease_in_out()));
                easing_plan.push((target, "opacity", half, ease_in_out()));
            }
            MotionPreset::HoverLift => {
                let lift = 6.0 * intensity;
                let boost = 1.0 + 0.04 * intensity;
                push_key(&mut key_cmds, input.animation_id, target, "y", t0, base_y);
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "y",
                    t1,
                    base_y - lift,
                );
                easing_plan.push((target, "y", t0, ease_out()));
                for (prop, base) in [("scaleX", base_sx), ("scaleY", base_sy)] {
                    push_key(&mut key_cmds, input.animation_id, target, prop, t0, base);
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        target,
                        prop,
                        t1,
                        base * boost,
                    );
                    easing_plan.push((target, prop, t0, ease_out()));
                }
            }
            MotionPreset::PressSquish => {
                let sx_down = (1.0 - 0.06 * intensity).clamp(0.7, 0.99);
                let sy_down = (1.0 - 0.09 * intensity).clamp(0.65, 0.99);
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "scaleX",
                    t0,
                    base_sx,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "scaleX",
                    t_mid,
                    base_sx * sx_down,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "scaleX",
                    t1,
                    base_sx,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "scaleY",
                    t0,
                    base_sy,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "scaleY",
                    t_mid,
                    base_sy * sy_down,
                );
                push_key(
                    &mut key_cmds,
                    input.animation_id,
                    target,
                    "scaleY",
                    t1,
                    base_sy,
                );
                easing_plan.push((target, "scaleX", t0, ease_out()));
                easing_plan.push((target, "scaleX", t_mid, snappy_spring()));
                easing_plan.push((target, "scaleY", t0, ease_out()));
                easing_plan.push((target, "scaleY", t_mid, snappy_spring()));
            }
            MotionPreset::BorderSweep => {
                let mut trims = Vec::new();
                find_trim_paths(&editor.doc, target, &mut trims);
                if trims.is_empty() {
                    return Err(EditError::BadCommand(format!(
                        "borderSweep target {target} has no TrimPath child"
                    )));
                }
                for trim_id in trims {
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        trim_id,
                        "offset",
                        t0,
                        0.0,
                    );
                    push_key(
                        &mut key_cmds,
                        input.animation_id,
                        trim_id,
                        "offset",
                        t1,
                        1.0,
                    );
                    easing_plan.push((trim_id, "offset", t0, ease_in_out()));
                }
            }
            MotionPreset::Char(_) => {
                return Err(EditError::BadQuery("unexpected character preset".into()));
            }
        }
    }

    let created_count = key_cmds.len();
    // Apply keyframes and their easing in one atomic batch (single undo step).
    let mut all_cmds = key_cmds;
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = (|| -> Result<(), EditError> {
        editor.apply(&all_cmds)?;
        all_cmds.clear();
        let mut interp_cmds = Vec::new();
        for (obj_id, prop_name, time, interp) in easing_plan {
            if let Some(kf_id) =
                find_keyframe(&editor.doc, input.animation_id, obj_id, prop_name, time)
            {
                interp_cmds.push(Command::SetInterpolation {
                    ids: vec![kf_id],
                    interpolation: interp,
                });
            }
        }
        if !interp_cmds.is_empty() {
            editor.apply(&interp_cmds)?;
        }
        Ok(())
    })();
    match (needs_tx, result) {
        (true, Ok(())) => editor.commit()?,
        (true, Err(e)) => {
            let _ = editor.rollback();
            return Err(e);
        }
        (false, Ok(())) => {}
        (false, Err(e)) => return Err(e),
    }

    Ok(ToolResult::Json(json!({
        "createdKeyframes": created_count,
        "animationId": input.animation_id,
    })))
}

fn find_keyframe(
    doc: &EditDocument,
    animation_id: u32,
    object_id: u32,
    prop_name: &str,
    time: f32,
) -> Option<u32> {
    let want_key = vbie_schema::prop_by_name(prop_name)?.key;
    for kp_id in doc.children(Some(animation_id)) {
        let kp = doc.get(kp_id)?;
        if kp.type_key != types::KEYED_PROPERTY {
            continue;
        }
        if kp.reference(props::OBJECT_ID) != Some(object_id) {
            continue;
        }
        let prop_matches =
            matches!(kp.get(props::PROPERTY), Some(Value::Uint(k)) if *k == u32::from(want_key));
        if !prop_matches {
            continue;
        }
        for kf_id in doc.children(Some(kp_id)) {
            let kf = doc.get(kf_id)?;
            if (float_or_default(kf, props::TIME) - time).abs() < 1e-3 {
                return Some(kf_id);
            }
        }
    }
    None
}
