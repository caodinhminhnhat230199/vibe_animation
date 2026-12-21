//! `quality_report`: measures joint gaps, aliasing, stillness, and reference palette fidelity.

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_format::{Object, Value};
use vbie_raster::Pixmap;
use vbie_runtime::Instance;
use vbie_schema::{props, types};

use crate::doc::float_or_default as float;
use crate::keyframe::animation as find_animation;
use crate::tools::verify_motion::frame_diff_permille;
use crate::{EditError, Editor, raster_analysis, render};

/// Thresholds table for `quality_report` (single source of truth).
pub(crate) const MAX_RENDERS: usize = 16;
pub(crate) const MAX_SIDE: u32 = 512;
pub(crate) const MIN_SIDE: u32 = 16;
pub(crate) const DEFAULT_SIDE: u32 = 256;
pub(crate) const MAX_JOINTS: usize = 4;
pub(crate) const JOINT_GAP_MIN_ALPHA: u8 = 200;
pub(crate) const ALIASING_EDGE_MAG: f32 = 40.0;
pub(crate) const ALIASING_MAX_SCORE: f32 = 0.03;
pub(crate) const STILLNESS_EPSILON_PERMILLE: u64 = 1;
pub(crate) const FIDELITY_MAX_DISTANCE: f32 = 45.0;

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

fn luma(px: [u8; 4]) -> f32 {
    0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])
}

fn downsample_2x(hi: &Pixmap, dst_w: u32, dst_h: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(dst_w, dst_h)?;
    let (sw, sh) = (hi.width() as usize, hi.height() as usize);
    let src = hi.data().as_chunks::<4>().0;
    let dst = out.data_mut().as_chunks_mut::<4>().0;
    for y in 0..dst_h as usize {
        let y0 = (y * sh) / dst_h as usize;
        let y1 = (((y + 1) * sh) / dst_h as usize).max(y0 + 1).min(sh);
        for x in 0..dst_w as usize {
            let x0 = (x * sw) / dst_w as usize;
            let x1 = (((x + 1) * sw) / dst_w as usize).max(x0 + 1).min(sw);
            let mut sum = [0u32; 4];
            let mut count = 0u32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = src[sy * sw + sx];
                    for (acc, c) in sum.iter_mut().zip(p) {
                        *acc += u32::from(c);
                    }
                    count += 1;
                }
            }
            dst[y * dst_w as usize + x] = sum.map(|v| ((v + count / 2) / count.max(1)) as u8);
        }
    }
    Some(out)
}

/// Measures edge discrepancy between a 1× render and a 2× render downsampled to 1×.
fn aliasing_metric(lo: &Pixmap, hi: &Pixmap) -> Json {
    let (w, h) = (lo.width() as usize, lo.height() as usize);
    let Some(down) = downsample_2x(hi, lo.width(), lo.height()) else {
        return json!({ "score": 0.0, "edgePixels": 0, "threshold": ALIASING_MAX_SCORE, "passed": true });
    };
    let lo_px = lo.data().as_chunks::<4>().0;
    let dn_px = down.data().as_chunks::<4>().0;
    let mut edge_pixels = 0usize;
    let mut diff_sum = 0.0_f64;
    if w >= 3 && h >= 3 {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let sample = |ox: usize, oy: usize| -> (f32, f32) {
                    let p = lo_px[oy * w + ox];
                    (luma(p), f32::from(p[3]))
                };
                let (tl_l, tl_a) = sample(x - 1, y - 1);
                let (tc_l, tc_a) = sample(x, y - 1);
                let (tr_l, tr_a) = sample(x + 1, y - 1);
                let (ml_l, ml_a) = sample(x - 1, y);
                let (mr_l, mr_a) = sample(x + 1, y);
                let (bl_l, bl_a) = sample(x - 1, y + 1);
                let (bc_l, bc_a) = sample(x, y + 1);
                let (br_l, br_a) = sample(x + 1, y + 1);
                let gx_l = -tl_l + tr_l - 2.0 * ml_l + 2.0 * mr_l - bl_l + br_l;
                let gy_l = -tl_l - 2.0 * tc_l - tr_l + bl_l + 2.0 * bc_l + br_l;
                let gx_a = -tl_a + tr_a - 2.0 * ml_a + 2.0 * mr_a - bl_a + br_a;
                let gy_a = -tl_a - 2.0 * tc_a - tr_a + bl_a + 2.0 * bc_a + br_a;
                let mag = (gx_l.hypot(gy_l)).max(gx_a.hypot(gy_a)) / 4.0;
                if mag >= ALIASING_EDGE_MAG {
                    edge_pixels += 1;
                    let idx = y * w + x;
                    let d_l = f64::from((luma(lo_px[idx]) - luma(dn_px[idx])).abs()) / 255.0;
                    let d_a = f64::from(lo_px[idx][3].abs_diff(dn_px[idx][3])) / 255.0;
                    diff_sum += d_l.max(d_a);
                }
            }
        }
    }
    let score = if edge_pixels > 0 {
        (diff_sum / edge_pixels as f64) as f32
    } else {
        0.0
    };
    json!({
        "score": (score * 10000.0).round() / 10000.0,
        "edgePixels": edge_pixels,
        "threshold": ALIASING_MAX_SCORE,
        "passed": score <= ALIASING_MAX_SCORE,
    })
}

fn parse_hex_rgb(hex: &str) -> Option<[f32; 3]> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some([f32::from(r), f32::from(g), f32::from(b)])
}

fn extract_palette(report: &Json) -> Vec<([f32; 3], f64)> {
    let Some(items) = report["palette"].as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|entry| {
            let rgb = parse_hex_rgb(entry["color"].as_str()?)?;
            let px = entry["pixels"].as_f64()?;
            (px > 0.0).then_some((rgb, px))
        })
        .collect()
}

fn fidelity_metric(frame0: &Pixmap, reference_source: &[u8]) -> Result<Json, EditError> {
    let ref_report = raster_analysis::analyze(reference_source, 8)?;
    let draft_report = raster_analysis::analyze_pixmap(frame0, 8)?;
    let ref_pal = extract_palette(&ref_report);
    let draft_pal = extract_palette(&draft_report);
    if ref_pal.is_empty() || draft_pal.is_empty() {
        return Ok(json!({
            "distance": 441.7,
            "threshold": FIDELITY_MAX_DISTANCE,
            "passed": false,
        }));
    }
    let mut weight_sum = 0.0_f64;
    let mut dist_sum = 0.0_f64;
    for (r_rgb, pixels) in &ref_pal {
        let min_d = draft_pal
            .iter()
            .map(|(d_rgb, _)| {
                let dr = f64::from(r_rgb[0] - d_rgb[0]);
                let dg = f64::from(r_rgb[1] - d_rgb[1]);
                let db = f64::from(r_rgb[2] - d_rgb[2]);
                (dr * dr + dg * dg + db * db).sqrt()
            })
            .fold(f64::INFINITY, f64::min);
        dist_sum += min_d * pixels;
        weight_sum += pixels;
    }
    let distance = if weight_sum > 0.0 {
        dist_sum / weight_sum
    } else {
        441.7
    };
    Ok(json!({
        "distance": (distance * 100.0).round() / 100.0,
        "threshold": FIDELITY_MAX_DISTANCE,
        "passed": distance <= f64::from(FIDELITY_MAX_DISTANCE),
    }))
}

fn extreme_times(editor: &Editor, anim_id: Option<u32>, duration: f32, bone_id: u32) -> Vec<f32> {
    let Some(aid) = anim_id else {
        return vec![0.0];
    };
    if duration <= 0.0 {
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
    Some(([node.world.0[4], node.world.0[5]], ab_w, ab_h))
}

fn joint_gaps_metric(
    editor: &mut Editor,
    budget: &mut RenderBudget,
    anim_id: Option<u32>,
    duration: f32,
    w: u32,
    h: u32,
) -> Result<Json, EditError> {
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
    child_bones.truncate(MAX_JOINTS);

    let mut joints = Vec::new();
    let mut global_min = 255u8;
    for (bone_id, name) in child_bones {
        let times = extreme_times(editor, anim_id, duration, bone_id);
        let mut best_alpha = 255u8;
        let mut best_time = 0.0_f32;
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
            if alpha < best_alpha {
                best_alpha = alpha;
                best_time = t;
            }
        }
        global_min = global_min.min(best_alpha);
        joints.push(json!({
            "boneId": bone_id,
            "name": name,
            "minAlpha": best_alpha,
            "time": best_time,
            "passed": best_alpha >= JOINT_GAP_MIN_ALPHA,
        }));
    }
    Ok(json!({
        "minAlpha": global_min,
        "threshold": JOINT_GAP_MIN_ALPHA,
        "passed": global_min >= JOINT_GAP_MIN_ALPHA,
        "joints": joints,
    }))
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
        })
    });

    let mut budget = RenderBudget::new();
    let frame0 = budget.render(editor, (anim_id, 0.0), w, h)?;
    let (lo_aliasing, hi_aliasing) = if w * 2 <= MAX_SIDE && h * 2 <= MAX_SIDE {
        let hi = budget.render(editor, (anim_id, 0.0), w * 2, h * 2)?;
        (aliasing_metric(&frame0, &hi), None)
    } else {
        let half_w = (w / 2).max(MIN_SIDE);
        let half_h = (h / 2).max(MIN_SIDE);
        let half = budget.render(editor, (anim_id, 0.0), half_w, half_h)?;
        (aliasing_metric(&half, &frame0), Some(()))
    };
    let _ = hi_aliasing;

    let stillness = if let Some(aid) = anim_id
        && duration > 0.0
        && has_keys
    {
        let mut prev = frame0.clone();
        let mut deltas = Vec::with_capacity(5);
        for step in 1..=5 {
            let t = duration * (step as f32 / 5.0);
            let cur = budget.render(editor, (Some(aid), t), w, h)?;
            deltas.push(frame_diff_permille(&prev, &cur));
            prev = cur;
        }
        let still_frames = deltas
            .iter()
            .filter(|&&d| d <= STILLNESS_EPSILON_PERMILLE)
            .count();
        let max_delta = deltas.iter().copied().max().unwrap_or(0);
        let passed = max_delta > STILLNESS_EPSILON_PERMILLE && still_frames * 2 <= deltas.len();
        json!({
            "stillFrames": still_frames,
            "totalIntervals": deltas.len(),
            "maxDeltaPermille": max_delta,
            "deltasPermille": deltas,
            "passed": passed,
        })
    } else {
        json!({
            "stillFrames": 0,
            "totalIntervals": 0,
            "maxDeltaPermille": 0,
            "deltasPermille": [],
            "passed": true,
        })
    };

    let joint_gaps = joint_gaps_metric(editor, &mut budget, anim_id, duration, w, h)?;
    let fidelity = match reference_source {
        Some(bytes) => Some(fidelity_metric(&frame0, bytes)?),
        None => None,
    };

    let passed = joint_gaps["passed"].as_bool().unwrap_or(true)
        && lo_aliasing["passed"].as_bool().unwrap_or(true)
        && stillness["passed"].as_bool().unwrap_or(true)
        && fidelity
            .as_ref()
            .is_none_or(|f| f["passed"].as_bool().unwrap_or(true));

    Ok(super::ToolResult::Json(json!({
        "passed": passed,
        "renders": budget.used,
        "jointGaps": joint_gaps,
        "aliasing": lo_aliasing,
        "stillness": stillness,
        "fidelity": fidelity,
    })))
}
