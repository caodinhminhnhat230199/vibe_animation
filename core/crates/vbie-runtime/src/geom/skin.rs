//! Pure-Rust Linear Blend Skinning (LBS) over `PathVertex` positions and cubic tangent handles.

use vbie_draw::Mat2D;

use super::PathVertex;

/// Hard budget on bones referenced by one `Skin`.
pub(crate) const MAX_BONES_PER_SKIN: usize = 64;
/// Hard budget on active positive bone influences per vertex.
pub(crate) const MAX_WEIGHTS_PER_VERTEX: usize = 4;

const DET_EPS: f64 = 1e-12;

/// Promotes an `f32` affine matrix `[a, b, c, d, tx, ty]` to `f64` for cross-platform skin math.
pub(crate) fn mat2d_to_f64(m: Mat2D) -> [f64; 6] {
    m.0.map(f64::from)
}

/// Multiplies two `f64` 2D affine matrices `a * b`.
pub(crate) fn mul_mat2d_f64(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

/// Inverts an `f64` 2D affine matrix; returns `None` when singular or non-finite.
pub(crate) fn invert_mat2d_f64(m: [f64; 6]) -> Option<[f64; 6]> {
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    let [a, b, c, d, tx, ty] = m;
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() <= DET_EPS {
        return None;
    }
    let inv_det = 1.0 / det;
    let inv = [
        d * inv_det,
        -b * inv_det,
        -c * inv_det,
        a * inv_det,
        (c * ty - d * tx) * inv_det,
        (b * tx - a * ty) * inv_det,
    ];
    inv.iter().all(|v| v.is_finite()).then_some(inv)
}

pub(crate) fn map_point(m: [f64; 6], x: f32, y: f32) -> (f32, f32) {
    let (fx, fy) = (f64::from(x), f64::from(y));
    (
        (m[0] * fx + m[2] * fy + m[4]) as f32,
        (m[1] * fx + m[3] * fy + m[5]) as f32,
    )
}

fn map_delta(m: [f64; 6], dx: f32, dy: f32) -> (f32, f32) {
    let (fx, fy) = (f64::from(dx), f64::from(dy));
    (
        (m[0] * fx + m[2] * fy) as f32,
        (m[1] * fx + m[3] * fy) as f32,
    )
}

fn copy_vertex(v: &PathVertex) -> PathVertex {
    PathVertex {
        x: v.x,
        y: v.y,
        in_x: v.in_x,
        in_y: v.in_y,
        out_x: v.out_x,
        out_y: v.out_y,
        cubic: v.cubic,
    }
}

fn blend_skin_matrix(
    bone_xforms: &[Option<[f64; 6]>],
    weights: &[(usize, f32)],
) -> Option<[f64; 6]> {
    let mut active = [([0.0_f64; 6], 0.0_f64); MAX_WEIGHTS_PER_VERTEX];
    let mut count = 0usize;
    let mut total = 0.0_f64;
    for &(bone_idx, w) in weights {
        if count >= MAX_WEIGHTS_PER_VERTEX {
            break;
        }
        if !w.is_finite() || w <= 0.0 {
            continue;
        }
        let Some(Some(xform)) = bone_xforms.get(bone_idx) else {
            continue;
        };
        let fw = f64::from(w);
        active[count] = (*xform, fw);
        total += fw;
        count += 1;
    }
    if count == 0 || !total.is_finite() || total <= 0.0 {
        return None;
    }
    let mut blended = [0.0_f64; 6];
    for &(m, w) in &active[..count] {
        let nw = w / total;
        for (b, c) in blended.iter_mut().zip(m) {
            *b += c * nw;
        }
    }
    blended.iter().all(|c| c.is_finite()).then_some(blended)
}

/// Computes per-skin-bone deformation transforms `inv(W_owner) * W_bone * inv(B_bone) * B_owner`.
pub(crate) fn compute_skin_xforms(
    skin: Option<&crate::model::path::SkinDef>,
    worlds: Option<&[Mat2D]>,
) -> Vec<Option<[f64; 6]>> {
    match (skin, worlds) {
        (Some(sk), Some(ws)) => {
            let shape_inv = ws
                .get(sk.shape_node)
                .and_then(|&m| invert_mat2d_f64(mat2d_to_f64(m)));
            sk.bones
                .iter()
                .map(|sb| {
                    let si = shape_inv?;
                    let ibs = sb.inv_bind_shape?;
                    let bw = mat2d_to_f64(*ws.get(sb.bone_node)?);
                    let m = mul_mat2d_f64(mul_mat2d_f64(si, bw), ibs);
                    m.iter().all(|c| c.is_finite()).then_some(m)
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Deforms a `(x, y)` rest coordinate via Linear Blend Skinning.
pub(crate) fn deform_point(
    x: f32,
    y: f32,
    bone_xforms: &[Option<[f64; 6]>],
    weights: &[(usize, f32)],
) -> [f32; 2] {
    let Some(blended) = blend_skin_matrix(bone_xforms, weights) else {
        return [x, y];
    };
    let (dx, dy) = map_point(blended, x, y);
    [dx, dy]
}

/// Deforms a `PathVertex` in shape-local space by blending normalized `bone_xforms` in `f64`
/// and casting once to `f32`. Anchor points use the affine transform; relative cubic handles
/// (`in_x/in_y`, `out_x/out_y`) transform through its 2x2 linear part.
pub(crate) fn deform_vertex(
    v: &PathVertex,
    bone_xforms: &[Option<[f64; 6]>],
    weights: &[(usize, f32)],
) -> PathVertex {
    let Some(blended) = blend_skin_matrix(bone_xforms, weights) else {
        return copy_vertex(v);
    };
    let (x, y) = map_point(blended, v.x, v.y);
    let (in_x, in_y) = if v.cubic {
        map_delta(blended, v.in_x, v.in_y)
    } else {
        (v.in_x, v.in_y)
    };
    let (out_x, out_y) = if v.cubic {
        map_delta(blended, v.out_x, v.out_y)
    } else {
        (v.out_x, v.out_y)
    };
    PathVertex {
        x,
        y,
        in_x,
        in_y,
        out_x,
        out_y,
        cubic: v.cubic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invert_rejects_singular_and_non_finite() {
        assert!(invert_mat2d_f64([0.0, 0.0, 0.0, 0.0, 1.0, 2.0]).is_none());
        assert!(invert_mat2d_f64([1.0, 0.0, 1.0, 0.0, 0.0, 0.0]).is_none());
        assert!(invert_mat2d_f64([f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]).is_none());
        let m = mat2d_to_f64(Mat2D::from_trs(10.0, 20.0, 0.5, 2.0, 1.5));
        let inv = invert_mat2d_f64(m).unwrap();
        let prod = mul_mat2d_f64(m, inv);
        let id = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        for (a, b) in prod.iter().zip(id) {
            assert!((a - b).abs() < 1e-12, "{prod:?}");
        }
    }

    #[test]
    fn deform_handles_invalid_weights_and_rotates_handles() {
        let v = PathVertex {
            x: 10.0,
            y: 0.0,
            in_x: 0.0,
            in_y: -5.0,
            out_x: 0.0,
            out_y: 5.0,
            cubic: true,
        };
        let rot90 = mat2d_to_f64(Mat2D::from_trs(
            0.0,
            0.0,
            std::f32::consts::FRAC_PI_2,
            1.0,
            1.0,
        ));
        let xforms = [Some(rot90), None, Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])];
        // Invalid weights fall back cleanly to original vertex
        let same = deform_vertex(&v, &xforms, &[(0, -1.0), (0, f32::NAN), (1, 1.0), (9, 1.0)]);
        assert_eq!(same.x, v.x);
        assert_eq!(same.out_y, v.out_y);

        // 100% rot90 rotates both position and relative handles
        let out = deform_vertex(&v, &xforms, &[(0, 0.0), (0, 2.5)]);
        assert!(out.x.abs() < 1e-5 && (out.y - 10.0).abs() < 1e-5);
        assert!((out.in_x - 5.0).abs() < 1e-5 && out.in_y.abs() < 1e-5);
        assert!((out.out_x + 5.0).abs() < 1e-5 && out.out_y.abs() < 1e-5);
    }

    #[test]
    fn deform_blends_two_bones_and_caps_at_four_weights() {
        let v = PathVertex {
            x: 10.0,
            y: 0.0,
            in_x: 0.0,
            in_y: -4.0,
            out_x: 0.0,
            out_y: 4.0,
            cubic: true,
        };
        let id = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let shift_y20 = [1.0, 0.0, 0.0, 1.0, 0.0, 20.0];
        let shift_x100 = [1.0, 0.0, 0.0, 1.0, 100.0, 0.0];
        let xforms = [Some(id), Some(shift_y20), Some(shift_x100)];
        // Normalized 2-bone blend: weight 1 on id (10,0) + weight 3 on shift_y20 (10,20) => (10, 15).
        let blended = deform_vertex(&v, &xforms, &[(0, 1.0), (1, 3.0)]);
        assert!((blended.x - 10.0).abs() < 1e-5);
        assert!((blended.y - 15.0).abs() < 1e-5);
        assert!((blended.out_y - 4.0).abs() < 1e-5);

        // 5th valid weight (bone 2 shifted +100 in X) is ignored due to MAX_WEIGHTS_PER_VERTEX = 4.
        let capped = deform_vertex(
            &v,
            &xforms,
            &[(0, 1.0), (0, 1.0), (0, 1.0), (0, 1.0), (2, 10.0)],
        );
        assert!((capped.x - 10.0).abs() < 1e-5);
        assert!(capped.y.abs() < 1e-5);
    }
}
