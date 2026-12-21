//! Smooth inverse-distance bone skinning weights for image meshes (Q7).

pub(crate) const MAX_MESH_BONES: usize = 4;
const MIN_WEIGHT: f64 = 1e-4;

fn point_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

/// Computes normalized LBS weights (at most 4 bones, summing to 1.0) from world-space bone segments.
pub(crate) fn compute_weights(
    world_point: [f64; 2],
    bone_segments: &[(u32, [f64; 2], [f64; 2])],
    falloff: Option<f32>,
) -> Vec<(u32, f32)> {
    if bone_segments.is_empty() {
        return Vec::new();
    }
    if bone_segments.len() == 1 {
        return vec![(bone_segments[0].0, 1.0)];
    }
    let avg_len = bone_segments
        .iter()
        .map(|&(_, a, b)| (b[0] - a[0]).hypot(b[1] - a[1]))
        .sum::<f64>()
        / bone_segments.len() as f64;
    let sigma = falloff
        .map(f64::from)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or_else(|| (0.25 * avg_len).clamp(4.0, 200.0));
    let s2 = sigma * sigma;

    let mut raw: Vec<(u32, f64)> = bone_segments
        .iter()
        .map(|&(id, a, b)| {
            let d = point_to_segment(world_point, a, b);
            let denom = d * d + s2;
            (id, 1.0 / (denom * denom))
        })
        .collect();
    raw.sort_by(|a, b| b.1.total_cmp(&a.1));
    raw.truncate(MAX_MESH_BONES);
    let max_w = raw.first().map_or(0.0, |e| e.1);
    let kept: Vec<(u32, f64)> = raw
        .into_iter()
        .filter(|&(_, w)| max_w <= 0.0 || w / max_w >= MIN_WEIGHT)
        .collect();
    let total: f64 = kept.iter().map(|&(_, w)| w).sum();
    if total <= 0.0 || !total.is_finite() {
        return vec![(bone_segments[0].0, 1.0)];
    }
    kept.into_iter()
        .map(|(id, w)| (id, (w / total) as f32))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_bone_gives_unit_weight() {
        let segs = [(10, [0.0, 0.0], [50.0, 0.0])];
        assert_eq!(compute_weights([25.0, 10.0], &segs, None), vec![(10, 1.0)]);
    }

    #[test]
    fn two_bones_blend_smoothly_across_the_joint() {
        let segs = [(1, [0.0, 0.0], [60.0, 0.0]), (2, [60.0, 0.0], [120.0, 0.0])];
        let mid = compute_weights([60.0, 0.0], &segs, None);
        assert_eq!(mid.len(), 2);
        let w1 = mid.iter().find(|e| e.0 == 1).unwrap().1;
        let w2 = mid.iter().find(|e| e.0 == 2).unwrap().1;
        assert!((w1 - 0.5).abs() < 0.02, "w1={w1}");
        assert!((w2 - 0.5).abs() < 0.02, "w2={w2}");

        let left = compute_weights([10.0, 0.0], &segs, None);
        let right = compute_weights([110.0, 0.0], &segs, None);
        let wl = left.iter().find(|e| e.0 == 1).unwrap().1;
        let wr = right.iter().find(|e| e.0 == 2).unwrap().1;
        assert!(wl > 0.95, "wl={wl}");
        assert!(wr > 0.95, "wr={wr}");

        let mut prev_w2 = 0.0_f32;
        for step in 0..=12 {
            let x = step as f64 * 10.0;
            let ws = compute_weights([x, 0.0], &segs, None);
            let sum: f32 = ws.iter().map(|e| e.1).sum();
            assert!((sum - 1.0).abs() < 1e-4, "sum={sum}");
            let cur_w2 = ws.iter().find(|e| e.0 == 2).map_or(0.0, |e| e.1);
            assert!(cur_w2 + 1e-5 >= prev_w2, "non-monotonic at x={x}");
            prev_w2 = cur_w2;
        }
    }

    #[test]
    fn handles_zero_length_bones_non_finite_falloff_and_four_bone_cap() {
        let segs = [
            (1, [0.0, 0.0], [0.0, 0.0]),
            (2, [20.0, 0.0], [20.0, 0.0]),
            (3, [40.0, 0.0], [40.0, 0.0]),
            (4, [60.0, 0.0], [60.0, 0.0]),
            (5, [80.0, 0.0], [80.0, 0.0]),
        ];
        let ws = compute_weights([30.0, 0.0], &segs, Some(f32::NAN));
        assert!(ws.len() <= MAX_MESH_BONES);
        let sum: f32 = ws.iter().map(|e| e.1).sum();
        assert!((sum - 1.0).abs() < 1e-4, "sum={sum}");
    }
}
