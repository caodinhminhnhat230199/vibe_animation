//! `quality_report`: measures joint gaps, aliasing, stillness, and reference palette fidelity.

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_format::{Object, Value};
use vbie_raster::Pixmap;
use vbie_runtime::Instance;
use vbie_schema::{props, types};

use crate::doc::float_or_default as float;
use crate::keyframe::{Interpolation, animation as find_animation, interpolation_of, is_keyframe};
use crate::tools::quality_metrics::{aliasing_metric, fidelity_metric};
use crate::tools::verify_motion::frame_diff_permille;
use crate::{EditError, Editor, render};

/// Thresholds table for `quality_report` (single source of truth).
pub(crate) const MAX_RENDERS: usize = 16;
pub(crate) const MAX_SIDE: u32 = 512;
pub(crate) const MIN_SIDE: u32 = 16;
pub(crate) const DEFAULT_SIDE: u32 = 256;
pub(crate) const MAX_JOINTS: usize = 4;
pub(crate) const JOINT_GAP_MIN_ALPHA: u8 = 200;
pub(crate) const STILLNESS_EPSILON_PERMILLE: u64 = 1;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct QualityArgs {
    animation: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
    /// Used by the editor host to route attached reference image bytes into `call`.
    #[serde(default)]
    #[allow(dead_code)]
    reference_index: Option<u8>,
}

struct RenderBudget {
    used: usize,
}

impl RenderBudget {
    fn new() -> Self {
        Self { used: 0 }
    }

    fn render(
        &mut self,
        editor: &mut Editor,
        pose: (Option<u32>, f32),
        w: u32,
        h: u32,
    ) -> Result<Pixmap, EditError> {
        if self.used >= MAX_RENDERS {
            return Err(EditError::Render(
                "quality_report render budget exceeded".into(),
            ));
        }
        self.used += 1;
        render::frame_pixmap(&editor.doc, &mut editor.preview, pose, w, h)
    }
}

fn extreme_times(editor: &Editor, anim_id: Option<u32>, duration: f32, bone_id: u32) -> Vec<f32> {
    let Some(aid) = anim_id else {
        return vec![0.0];
    };
    if !duration.is_finite() || duration <= 0.0 {
        return vec![0.0];
    }
    let mut samples: Vec<(f32, f32)> = Vec::new();
    for kp_id in editor.doc.children(Some(aid)) {
        let Some(kp) = editor.doc.get(kp_id) else {
            continue;
        };
        if kp.type_key != types::KEYED_PROPERTY
            || kp.reference(props::OBJECT_ID) != Some(bone_id)
            || !matches!(kp.get(props::PROPERTY), Some(Value::Uint(p)) if *p == u32::from(props::ROTATION))
        {
            continue;
        }
        for kf_id in editor.doc.children(Some(kp_id)) {
            if let Some(kf) = editor.doc.get(kf_id)
                && kf.type_key == types::KEYFRAME
            {
                let t = float(kf, props::TIME);
                let v = float(kf, props::VALUE);
                if t.is_finite() && v.is_finite() {
                    samples.push((t, v));
                }
            }
        }
    }
    if samples.len() >= 2 {
        let min_item = samples.iter().min_by(|a, b| a.1.total_cmp(&b.1)).copied();
        let max_item = samples.iter().max_by(|a, b| a.1.total_cmp(&b.1)).copied();
        if let (Some((t0, _)), Some((t1, _))) = (min_item, max_item) {
            if (t0 - t1).abs() <= 1e-4 {
                return vec![t0];
            }
            return vec![t0, t1];
        }
    }
    vec![duration * 0.25, duration * 0.75]
}

fn joint_world_pos(
    editor: &mut Editor,
    anim_id: Option<u32>,
    time: f32,
    bone_id: u32,
) -> Option<([f32; 2], f32, f32)> {
    let pose = editor.preview.pose(&editor.doc, anim_id, time).ok()?;
    let file = editor.preview.file(editor.doc.document())?;
    let ab_idx = editor.preview.artboard_index();
    let (ab_w, ab_h) = file.artboard_size(ab_idx)?;
    let mut inst = Instance::new_on_artboard(file, ab_idx, None).ok()?;
    inst.seek(pose.animation, pose.time);
    let node = inst.nodes().into_iter().find(|n| n.id == bone_id)?;
    let [tx, ty] = [node.world.0[4], node.world.0[5]];
    if !tx.is_finite() || !ty.is_finite() || !ab_w.is_finite() || !ab_h.is_finite() {
        return None;
    }
    Some(([tx, ty], ab_w, ab_h))
}

fn joint_gaps_metric(
    editor: &mut Editor,
    budget: &mut RenderBudget,
    anim_id: Option<u32>,
    duration: f32,
    w: u32,
    h: u32,
) -> Result<(Json, bool), EditError> {
    let mut child_bones: Vec<(u32, String)> = editor
        .doc
        .document()
        .objects
        .iter()
        .filter(|o| {
            o.type_key == types::BONE
                && o.parent_id()
                    .and_then(|pid| editor.doc.get(pid))
                    .is_some_and(|p| p.type_key == types::BONE)
        })
        .map(|o| {
            let name = match o.get(props::NAME) {
                Some(Value::String(s)) if !s.is_empty() => s.clone(),
                _ => format!("Bone {}", o.id()),
            };
            (o.id(), name)
        })
        .collect();
    child_bones.sort_unstable_by_key(|(id, _)| *id);
    let total_joints = child_bones.len();
    let truncated = total_joints > MAX_JOINTS;
    child_bones.truncate(MAX_JOINTS);

    let mut joints = Vec::new();
    let mut global_min = 255u8;
    for (bone_id, name) in child_bones {
        let times = extreme_times(editor, anim_id, duration, bone_id);
        let mut best_alpha = 255u8;
        let mut best_time = 0.0_f32;
        let mut sampled = false;
        for t in times {
            let Some(([tx, ty], ab_w, ab_h)) = joint_world_pos(editor, anim_id, t, bone_id) else {
                continue;
            };
            if ab_w <= 0.0 || ab_h <= 0.0 {
                continue;
            }
            let frame = budget.render(editor, (anim_id, t), w, h)?;
            let scale = (w as f32 / ab_w).min(h as f32 / ab_h);
            let ox = (w as f32 - ab_w * scale) * 0.5;
            let oy = (h as f32 - ab_h * scale) * 0.5;
            let px = (ox + tx * scale).floor().clamp(0.0, (w - 1) as f32) as usize;
            let py = (oy + ty * scale).floor().clamp(0.0, (h - 1) as f32) as usize;
            let alpha = frame.pixels()[py * w as usize + px].alpha();
            sampled = true;
            if alpha < best_alpha {
                best_alpha = alpha;
                best_time = t;
            }
        }
        let passed = sampled && best_alpha >= JOINT_GAP_MIN_ALPHA;
        if sampled {
            global_min = global_min.min(best_alpha);
        } else {
            global_min = 0;
        }
        joints.push(json!({
            "boneId": bone_id,
            "name": name,
            "minAlpha": if sampled { best_alpha } else { 0 },
            "time": best_time,
            "sampled": sampled,
            "passed": passed,
        }));
    }
    let passed = global_min >= JOINT_GAP_MIN_ALPHA;
    Ok((
        json!({
            "minAlpha": global_min,
            "totalJoints": total_joints,
            "truncated": truncated,
            "threshold": JOINT_GAP_MIN_ALPHA,
            "passed": passed,
            "joints": joints,
        }),
        passed,
    ))
}

/// Whether every keyframe of `animation` holds: a flipbook, not a motion.
fn only_holds(doc: &crate::doc::EditDocument, animation: u32) -> bool {
    doc.children(Some(animation))
        .into_iter()
        .flat_map(|track| doc.children(Some(track)))
        .filter_map(|key| doc.get(key))
        .filter(|key| is_keyframe(key))
        .all(|key| matches!(interpolation_of(doc, key), Interpolation::Hold))
}

pub(super) fn call(
    editor: &mut Editor,
    value: &Json,
    reference_source: Option<&[u8]>,
) -> Result<super::ToolResult, EditError> {
    let input: QualityArgs = super::args(value)?;
    let w = input.width.unwrap_or(DEFAULT_SIDE);
    let h = input.height.unwrap_or(DEFAULT_SIDE);
    if !(MIN_SIDE..=MAX_SIDE).contains(&w) || !(MIN_SIDE..=MAX_SIDE).contains(&h) {
        return Err(EditError::BadQuery(format!(
            "quality_report width and height must be within {MIN_SIDE}..={MAX_SIDE}"
        )));
    }
    let anim_id = match input.animation {
        Some(id) => {
            let _ = find_animation(&editor.doc, id)?;
            Some(id)
        }
        None => editor
            .doc
            .document()
            .objects
            .iter()
            .filter(|o| o.type_key == types::ANIMATION)
            .map(Object::id)
            .min(),
    };
    let duration = anim_id
        .and_then(|id| editor.doc.get(id))
        .map_or(0.0, |anim| float(anim, props::DURATION));
    let has_keys = anim_id.is_some_and(|aid| {
        editor.doc.children(Some(aid)).into_iter().any(|kp| {
            editor
                .doc
                .get(kp)
                .is_some_and(|o| o.type_key == types::KEYED_PROPERTY)
                && editor.doc.children(Some(kp)).len() >= 2
        })
    });

    let mut budget = RenderBudget::new();
    let frame0 = budget.render(editor, (anim_id, 0.0), w, h)?;
    let (aliasing, aliasing_ok) = if w * 2 <= MAX_SIDE && h * 2 <= MAX_SIDE {
        let hi = budget.render(editor, (anim_id, 0.0), w * 2, h * 2)?;
        aliasing_metric(&frame0, &hi)
    } else {
        let half_w = (w / 2).max(MIN_SIDE);
        let half_h = (h / 2).max(MIN_SIDE);
        let half = budget.render(editor, (anim_id, 0.0), half_w, half_h)?;
        aliasing_metric(&half, &frame0)
    };

    let (stillness, stillness_ok) = if let Some(aid) = anim_id
        && duration.is_finite()
        && duration > 0.0
        && has_keys
    {
        let mut prev = frame0.clone();
        let mut changed = false;
        let mut deltas = Vec::with_capacity(5);
        for step in 1..=5 {
            let t = duration * (step as f32 / 5.0);
            let cur = budget.render(editor, (Some(aid), t), w, h)?;
            changed |= prev.data() != cur.data();
            deltas.push(frame_diff_permille(&prev, &cur));
            prev = cur;
        }
        let still_frames = deltas
            .iter()
            .filter(|&&d| d <= STILLNESS_EPSILON_PERMILLE)
            .count();
        let max_delta = deltas.iter().copied().max().unwrap_or(0);
        // Drawings that flip on hold keys rest between flips, and a small sprite changes few pixels.
        let ok = if only_holds(&editor.doc, aid) {
            changed
        } else {
            max_delta > STILLNESS_EPSILON_PERMILLE && still_frames * 2 <= deltas.len()
        };
        (
            json!({
                "stillFrames": still_frames,
                "totalIntervals": deltas.len(),
                "maxDeltaPermille": max_delta,
                "deltasPermille": deltas,
                "passed": ok,
            }),
            ok,
        )
    } else {
        (
            json!({
                "stillFrames": 0,
                "totalIntervals": 0,
                "maxDeltaPermille": 0,
                "deltasPermille": [],
                "passed": true,
            }),
            true,
        )
    };

    let (joint_gaps, joints_ok) = joint_gaps_metric(editor, &mut budget, anim_id, duration, w, h)?;
    let (fidelity, fidelity_ok) = match reference_source {
        Some(bytes) => {
            let (val, ok) = fidelity_metric(&frame0, bytes)?;
            (Some(val), ok)
        }
        None => (None, true),
    };

    let passed = joints_ok && aliasing_ok && stillness_ok && fidelity_ok;
    Ok(super::ToolResult::Json(json!({
        "passed": passed,
        "renders": budget.used,
        "jointGaps": joint_gaps,
        "aliasing": aliasing,
        "stillness": stillness,
        "fidelity": fidelity,
    })))
}
