//! Motion quality lints reported as non-blocking warnings inside `validate`.

use std::collections::{HashMap, HashSet};

use serde_json::{Value as Json, json};
use vbie_format::{Object, Value};
use vbie_schema::{prop_def, props, types};

use crate::EditDocument;
use crate::doc::float_or_default as float;
use crate::keyframe::{Interpolation, interpolation_of};

mod exit_time;

pub const MAX_MOTION_WARNINGS: usize = 32;

const LOOP_MODE_LOOP: u32 = 1;
const MIN_RANGE_EPS: f32 = 1e-4;
const ABRUPT_SHORT_DT: f32 = 0.08;
const ABRUPT_MIN_VEL: f32 = 1e-3;
const ABRUPT_RATIO: f32 = 4.0;
const LOOP_SEAM_FRACTION: f32 = 0.02;
const TINY_PIXEL_TRAVEL: f32 = 2.0;
const TINY_ANGLE_DEG: f32 = 2.0;
const TIME_EPS: f32 = 1e-4;

struct TrackStats {
    object_id: u32,
    first_t: f32,
    last_t: f32,
    peak_t: f32,
    range: f32,
}

fn object_name(obj: &Object, fallback: &str) -> String {
    match obj.get(props::NAME) {
        Some(Value::String(name)) if !name.is_empty() => name.clone(),
        _ => fallback.to_owned(),
    }
}

fn is_pixel_prop(key: u16) -> bool {
    matches!(
        key,
        props::X
            | props::Y
            | props::ORIGIN_X
            | props::ORIGIN_Y
            | props::WIDTH
            | props::HEIGHT
            | props::CORNER_RADIUS
            | props::THICKNESS
            | props::BLUR_RADIUS
            | props::EFFECT_RADIUS
            | props::OFFSET_X
            | props::OFFSET_Y
            | props::FONT_SIZE
            | props::BONE_LENGTH
    )
}

struct Warnings {
    items: Vec<Json>,
    total: usize,
}

impl Warnings {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            total: 0,
        }
    }

    fn push(
        &mut self,
        kind: &str,
        (anim_id, anim_name): (u32, &str),
        (obj_id, obj_name): (u32, &str),
        property: &str,
        message: String,
        fix: &str,
    ) {
        self.total += 1;
        if self.items.len() < MAX_MOTION_WARNINGS {
            self.items.push(json!({
                "kind": kind,
                "animationId": anim_id,
                "animation": anim_name,
                "objectId": obj_id,
                "object": obj_name,
                "property": property,
                "message": message,
                "fix": fix,
            }));
        }
    }
}

fn is_descendant_bone(doc: &EditDocument, ancestor: u32, mut node_id: u32) -> bool {
    let mut hops = 0usize;
    while hops < 256 {
        let Some(obj) = doc.get(node_id) else {
            return false;
        };
        let Some(parent) = obj.parent_id() else {
            return false;
        };
        if parent == ancestor {
            return true;
        }
        node_id = parent;
        hops += 1;
    }
    false
}

pub(crate) fn lint(doc: &EditDocument) -> Json {
    let mut warnings = Warnings::new();
    exit_time::lint(doc, &mut warnings);
    let doc_bones: Vec<u32> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::BONE)
        .map(Object::id)
        .collect();
    let bone_set: HashSet<u32> = doc_bones.iter().copied().collect();

    let mut anim_ids: Vec<u32> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::ANIMATION)
        .map(Object::id)
        .collect();
    anim_ids.sort_unstable();

    for anim_id in anim_ids {
        let Some(anim) = doc.get(anim_id) else {
            continue;
        };
        let anim_name = object_name(anim, "Animation");
        let is_loop = matches!(
            anim.get(props::LOOP),
            Some(Value::Enum(LOOP_MODE_LOOP) | Value::Uint(LOOP_MODE_LOOP))
        );

        let mut keyed: Vec<(u32, u16, u32)> = doc
            .children(Some(anim_id))
            .into_iter()
            .filter_map(|kp_id| {
                let kp = doc.get(kp_id)?;
                if kp.type_key != types::KEYED_PROPERTY {
                    return None;
                }
                let obj_id = kp.reference(props::OBJECT_ID)?;
                let Some(Value::Uint(prop_key)) = kp.get(props::PROPERTY) else {
                    return None;
                };
                u16::try_from(*prop_key)
                    .ok()
                    .map(|key| (obj_id, key, kp_id))
            })
            .collect();
        keyed.sort_unstable();

        let mut bone_tracks: HashMap<u32, Vec<TrackStats>> = HashMap::new();

        for (obj_id, prop_key, kp_id) in keyed {
            let Some(obj) = doc.get(obj_id) else {
                continue;
            };
            let prop_name = prop_def(prop_key).map_or("property", |d| d.name);
            let obj_name = object_name(obj, prop_name);

            let mut keys: Vec<(f32, f32, Interpolation)> = doc
                .children(Some(kp_id))
                .into_iter()
                .filter_map(|kf_id| {
                    let kf = doc.get(kf_id)?;
                    if kf.type_key != types::KEYFRAME {
                        return None;
                    }
                    let t = float(kf, props::TIME);
                    let v = float(kf, props::VALUE);
                    if !t.is_finite() || !v.is_finite() {
                        return None;
                    }
                    Some((t, v, interpolation_of(doc, kf)))
                })
                .collect();
            if keys.len() < 2 {
                continue;
            }
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));

            let (mut min_v, mut max_v) = (keys[0].1, keys[0].1);
            let mut peak_t = keys[0].0;
            let mut max_delta_from_first = 0.0_f32;
            for &(t, v, _) in &keys {
                min_v = min_v.min(v);
                max_v = max_v.max(v);
                let delta = (v - keys[0].1).abs();
                if delta > max_delta_from_first {
                    max_delta_from_first = delta;
                    peak_t = t;
                }
            }
            let range = max_v - min_v;
            if bone_set.contains(&obj_id) && range > MIN_RANGE_EPS {
                bone_tracks.entry(obj_id).or_default().push(TrackStats {
                    object_id: obj_id,
                    first_t: keys[0].0,
                    last_t: keys[keys.len() - 1].0,
                    peak_t,
                    range,
                });
            }

            let anim_ctx = (anim_id, anim_name.as_str());
            let obj_ctx = (obj_id, obj_name.as_str());

            // 1. Linear easing on >50% of active (moving, non-zero dt) segments.
            if range > MIN_RANGE_EPS {
                let mut active = 0usize;
                let mut linear_segments = 0usize;
                for pair in keys.windows(2) {
                    if pair[1].0 - pair[0].0 > 1e-6 && (pair[1].1 - pair[0].1).abs() > MIN_RANGE_EPS
                    {
                        active += 1;
                        if matches!(pair[0].2, Interpolation::Linear) {
                            linear_segments += 1;
                        }
                    }
                }
                if active > 0 && linear_segments * 2 > active {
                    warnings.push(
                        "linear",
                        anim_ctx,
                        obj_ctx,
                        prop_name,
                        format!(
                            "{linear_segments}/{active} segments on {obj_name}.{prop_name} use linear interpolation"
                        ),
                        "Replace linear keyframes with cubic ease-in-out or spring interpolation.",
                    );
                }
            }

            // 2. Abrupt sign flip inside <80ms, >4x speed change, or duplicate-time snap.
            let mut prev_vel: Option<(f32, f32)> = None;
            let mut has_abrupt = false;
            for pair in keys.windows(2) {
                let dt = pair[1].0 - pair[0].0;
                let dv = pair[1].1 - pair[0].1;
                if matches!(pair[0].2, Interpolation::Hold) {
                    prev_vel = None;
                    continue;
                }
                if dt <= 1e-6 {
                    if dv.abs() > MIN_RANGE_EPS {
                        has_abrupt = true;
                        break;
                    }
                    continue;
                }
                let v1 = dv / dt;
                if !v1.is_finite() {
                    has_abrupt = true;
                    break;
                }
                if let Some((dt0, v0)) = prev_vel {
                    let (a0, a1) = (v0.abs(), v1.abs());
                    if a0 > ABRUPT_MIN_VEL && a1 > ABRUPT_MIN_VEL {
                        let sign_flip_fast = (v0.is_sign_positive() != v1.is_sign_positive())
                            && (dt0 < ABRUPT_SHORT_DT || dt < ABRUPT_SHORT_DT);
                        let speed_jump = a0.max(a1) / a0.min(a1) > ABRUPT_RATIO;
                        if sign_flip_fast || speed_jump {
                            has_abrupt = true;
                            break;
                        }
                    }
                }
                prev_vel = Some((dt, v1));
            }
            if has_abrupt {
                warnings.push(
                    "abrupt",
                    anim_ctx,
                    obj_ctx,
                    prop_name,
                    format!("abrupt velocity change on {obj_name}.{prop_name}"),
                    "Widen rapid reversals beyond 80 ms or smooth neighboring segment speeds.",
                );
            }

            // 3. Loop seam mismatch >2% of property range. A track that only holds may cut by one of its own steps.
            let step = match keys.iter().all(|k| matches!(k.2, Interpolation::Hold)) {
                true => keys
                    .windows(2)
                    .fold(0.0, |m: f32, p| m.max((p[1].1 - p[0].1).abs())),
                false => 0.0,
            };
            if is_loop && range > MIN_RANGE_EPS {
                let seam = (keys[keys.len() - 1].1 - keys[0].1).abs();
                if seam > (range * LOOP_SEAM_FRACTION).max(step) {
                    warnings.push(
                        "loopSeam",
                        anim_ctx,
                        obj_ctx,
                        prop_name,
                        format!(
                            "loop seam gap {seam:.3} exceeds 2% of range {range:.3} on {obj_name}.{prop_name}"
                        ),
                        "Match the last keyframe value to the first keyframe value.",
                    );
                }
            }

            // 4. Tiny travel (<2 px or <2 deg).
            let tiny = if is_pixel_prop(prop_key) {
                range < TINY_PIXEL_TRAVEL
            } else if prop_key == props::ROTATION {
                range < TINY_ANGLE_DEG.to_radians()
            } else {
                false
            };
            if tiny {
                let unit = if prop_key == props::ROTATION {
                    "rad"
                } else {
                    "px"
                };
                warnings.push(
                    "tiny",
                    anim_ctx,
                    obj_ctx,
                    prop_name,
                    format!("very small travel ({range:.3} {unit}) on {obj_name}.{prop_name}"),
                    "Increase the travel beyond 2 px / 2 deg or remove the subtle track.",
                );
            }
        }

        // 5. Character rig (>= 3 bones) where children never move after their animated parents.
        if doc_bones.len() >= 3 {
            let mut animated_parents: Vec<(u32, f32, f32, f32)> = Vec::new();
            for (&bone_id, tracks) in &bone_tracks {
                let has_child_bone = doc_bones
                    .iter()
                    .any(|&other| other != bone_id && is_descendant_bone(doc, bone_id, other));
                if has_child_bone {
                    let first_t = tracks
                        .iter()
                        .map(|t| t.first_t)
                        .fold(f32::INFINITY, f32::min);
                    let last_t = tracks
                        .iter()
                        .map(|t| t.last_t)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let peak_t = tracks
                        .iter()
                        .max_by(|a, b| a.range.total_cmp(&b.range))
                        .map_or(first_t, |t| t.peak_t);
                    animated_parents.push((bone_id, first_t, last_t, peak_t));
                }
            }
            animated_parents.sort_unstable_by_key(|&(id, _, _, _)| id);
            if !animated_parents.is_empty() {
                let any_follow = animated_parents
                    .iter()
                    .any(|&(pid, p_first, p_last, p_peak)| {
                        bone_tracks.values().flatten().any(|ct| {
                            ct.object_id != pid
                                && is_descendant_bone(doc, pid, ct.object_id)
                                && (ct.first_t > p_first + TIME_EPS
                                    || ct.last_t > p_last + TIME_EPS
                                    || ct.peak_t > p_peak + TIME_EPS)
                        })
                    });
                if !any_follow {
                    let pid = animated_parents[0].0;
                    let pname = doc
                        .get(pid)
                        .map_or_else(|| "Bone".to_owned(), |o| object_name(o, "Bone"));
                    warnings.push(
                        "noSecondary",
                        (anim_id, anim_name.as_str()),
                        (pid, pname.as_str()),
                        "rotation",
                        format!(
                            "rig parent bone {pname} moves without delayed child follow-through"
                        ),
                        "Add delayed secondary motion on child bones (e.g. follow_through).",
                    );
                }
            }
        }
    }

    json!({
        "warnings": warnings.items,
        "totalWarnings": warnings.total,
    })
}
