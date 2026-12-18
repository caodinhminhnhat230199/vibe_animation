use vbie_draw::Mat2D;

use super::{
    SolverCtx, decompose, finite_mat, lerp_angle, parent_world_inv, propagate_subtree, recompose,
};
use crate::geom::skin::mat2d_to_f64;
use crate::model::artboard::ArtboardDef;
use crate::model::scene::NodeKind;

const MAX_FABRIK_ITERS: usize = 32;
const FABRIK_TOL: f64 = 1e-3;

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn bone_world_len(
    node: usize,
    board: &ArtboardDef,
    floats: &[f32],
    worlds: &[Mat2D],
) -> Option<f64> {
    let NodeKind::Bone { length } = board.nodes[node].kind else {
        return None;
    };
    let len = f64::from(floats[length]);
    if !len.is_finite() || len <= 0.0 {
        return None;
    }
    let w = mat2d_to_f64(worlds[node]);
    if !w.iter().all(|v| v.is_finite()) {
        return None;
    }
    let world_len = (w[0] * len).hypot(w[1] * len);
    (world_len.is_finite() && world_len > 1e-6).then_some(world_len)
}

fn aim_bone(bone: usize, world_angle: f64, strength: f64, ctx: &mut SolverCtx<'_>) -> bool {
    let Some((pw, inv_pw)) = parent_world_inv(bone, ctx.board, ctx.worlds) else {
        return false;
    };
    let Some(base) = decompose(mat2d_to_f64(ctx.locals[bone])) else {
        return false;
    };
    let (sin, cos) = world_angle.sin_cos();
    let ldx = inv_pw[0] * cos + inv_pw[2] * sin;
    let ldy = inv_pw[1] * cos + inv_pw[3] * sin;
    if !ldx.is_finite() || !ldy.is_finite() || ldx.hypot(ldy) <= 1e-12 {
        return false;
    }
    let target_rot = ldy.atan2(ldx);
    let mut updated = base;
    updated.rot = lerp_angle(base.rot, target_rot, strength);
    let Some(new_local) = finite_mat(recompose(updated)) else {
        return false;
    };
    ctx.locals[bone] = new_local;
    ctx.worlds[bone] = pw * new_local;
    true
}

fn pole_sign(
    p0: [f64; 2],
    target: [f64; 2],
    l1: f64,
    alpha: f64,
    angle_a: f64,
    invert: bool,
    pole: Option<[f64; 2]>,
) -> f64 {
    if let Some(p) = pole
        && p[0].is_finite()
        && p[1].is_finite()
    {
        let mid = [(p0[0] + target[0]) * 0.5, (p0[1] + target[1]) * 0.5];
        let pv = [p[0] - mid[0], p[1] - mid[1]];
        if pv[0].hypot(pv[1]) > 1e-6 {
            let dot_for = |sign: f64| {
                let (sin, cos) = (alpha - sign * angle_a).sin_cos();
                let j = [p0[0] + l1 * cos, p0[1] + l1 * sin];
                (j[0] - mid[0]) * pv[0] + (j[1] - mid[1]) * pv[1]
            };
            let dp = dot_for(1.0);
            let dn = dot_for(-1.0);
            if (dp - dn).abs() > 1e-6 {
                return if dp >= dn { 1.0 } else { -1.0 };
            }
        }
    }
    if invert { -1.0 } else { 1.0 }
}

fn solve_2bone(
    bones: [usize; 2],
    lens: [f64; 2],
    target: [f64; 2],
    invert: bool,
    pole: Option<[f64; 2]>,
    strength: f64,
    ctx: &mut SolverCtx<'_>,
) -> bool {
    let [b0, b1] = bones;
    let [l1, l2] = lens;
    let w0 = mat2d_to_f64(ctx.worlds[b0]);
    let p0 = [w0[4], w0[5]];
    let dx = target[0] - p0[0];
    let dy = target[1] - p0[1];
    let d_raw = dx.hypot(dy);
    if !d_raw.is_finite() {
        return false;
    }
    let alpha = if d_raw > 1e-9 { dy.atan2(dx) } else { 0.0 };
    let reach = l1 + l2;
    let theta0 = if d_raw >= reach - 1e-6 {
        alpha
    } else {
        let min_d = (l1 - l2).abs() + 1e-4;
        let d = d_raw.max(min_d).min(reach);
        let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
        let angle_a = cos_a.acos();
        let sign = pole_sign(p0, target, l1, alpha, angle_a, invert, pole);
        alpha - sign * angle_a
    };
    if !aim_bone(b0, theta0, strength, ctx) {
        return false;
    }
    propagate_subtree(b0, ctx.board, ctx.locals, ctx.worlds);

    let w1 = mat2d_to_f64(ctx.worlds[b1]);
    let p1 = [w1[4], w1[5]];
    let theta1 = if d_raw >= reach - 1e-6 {
        alpha
    } else {
        let vdx = target[0] - p1[0];
        let vdy = target[1] - p1[1];
        if vdx.hypot(vdy) > 1e-9 {
            vdy.atan2(vdx)
        } else {
            theta0 + std::f64::consts::PI
        }
    };
    aim_bone(b1, theta1, strength, ctx)
}

fn solve_fabrik(
    bones: &[usize],
    lens: &[f64],
    target: [f64; 2],
    invert: bool,
    strength: f64,
    ctx: &mut SolverCtx<'_>,
) -> bool {
    let n = bones.len();
    let mut pts: Vec<[f64; 2]> = bones
        .iter()
        .map(|&b| {
            let m = mat2d_to_f64(ctx.worlds[b]);
            [m[4], m[5]]
        })
        .collect();
    let last_w = mat2d_to_f64(ctx.worlds[bones[n - 1]]);
    let last_dir = {
        let h = last_w[0].hypot(last_w[1]);
        if h > 1e-9 {
            [last_w[0] / h, last_w[1] / h]
        } else {
            [1.0, 0.0]
        }
    };
    pts.push([
        pts[n - 1][0] + last_dir[0] * lens[n - 1],
        pts[n - 1][1] + last_dir[1] * lens[n - 1],
    ]);

    let root = pts[0];
    let total: f64 = lens.iter().sum();
    let target_dist = dist2(root, target);
    if !target_dist.is_finite() || total <= 1e-9 {
        return false;
    }

    if target_dist >= total - 1e-6 {
        let (ux, uy) = if target_dist > 1e-9 {
            (
                (target[0] - root[0]) / target_dist,
                (target[1] - root[1]) / target_dist,
            )
        } else {
            (1.0, 0.0)
        };
        for i in 0..n {
            pts[i + 1] = [pts[i][0] + ux * lens[i], pts[i][1] + uy * lens[i]];
        }
    } else {
        // Nudge collinear joints along a smooth arch so straight folded chains bend deterministically.
        let (rx, ry) = if target_dist > 1e-9 {
            (
                (target[0] - root[0]) / target_dist,
                (target[1] - root[1]) / target_dist,
            )
        } else {
            (1.0, 0.0)
        };
        let collinear = pts.iter().skip(1).all(|p| {
            let cross = ((p[0] - root[0]) * ry - (p[1] - root[1]) * rx).abs();
            cross <= 1e-6 * total
        });
        if collinear {
            let sign = if invert { 1.0 } else { -1.0 };
            let nx = -ry * sign;
            let ny = rx * sign;
            let slack = (total - target_dist).max(0.0);
            let bend = 0.5 * (slack * total).sqrt();
            for (i, p) in pts.iter_mut().enumerate().skip(1).take(n - 1) {
                let frac = (i as f64) / (n as f64);
                let arch = bend * (std::f64::consts::PI * frac).sin();
                p[0] = root[0] + (target[0] - root[0]) * frac + nx * arch;
                p[1] = root[1] + (target[1] - root[1]) * frac + ny * arch;
            }
        }
        for _ in 0..MAX_FABRIK_ITERS {
            if dist2(pts[n], target) <= FABRIK_TOL {
                break;
            }
            pts[n] = target;
            for i in (0..n).rev() {
                let d = dist2(pts[i], pts[i + 1]);
                let dir = if d > 1e-9 {
                    [
                        (pts[i][0] - pts[i + 1][0]) / d,
                        (pts[i][1] - pts[i + 1][1]) / d,
                    ]
                } else {
                    [1.0, 0.0]
                };
                pts[i] = [
                    pts[i + 1][0] + dir[0] * lens[i],
                    pts[i + 1][1] + dir[1] * lens[i],
                ];
            }
            pts[0] = root;
            for i in 0..n {
                let d = dist2(pts[i + 1], pts[i]);
                let dir = if d > 1e-9 {
                    [
                        (pts[i + 1][0] - pts[i][0]) / d,
                        (pts[i + 1][1] - pts[i][1]) / d,
                    ]
                } else {
                    [1.0, 0.0]
                };
                pts[i + 1] = [pts[i][0] + dir[0] * lens[i], pts[i][1] + dir[1] * lens[i]];
            }
        }
    }

    for (i, &b) in bones.iter().enumerate() {
        let dx = pts[i + 1][0] - pts[i][0];
        let dy = pts[i + 1][1] - pts[i][1];
        if dx.hypot(dy) <= 1e-9 || !aim_bone(b, dy.atan2(dx), strength, ctx) {
            return false;
        }
        propagate_subtree(b, ctx.board, ctx.locals, ctx.worlds);
    }
    true
}

pub(super) fn solve_ik(
    bones: &[usize],
    target_node: usize,
    invert: bool,
    pole_node: Option<usize>,
    strength: f64,
    ctx: &mut SolverCtx<'_>,
) {
    let tw = mat2d_to_f64(ctx.worlds[target_node]);
    if !tw[4].is_finite() || !tw[5].is_finite() {
        return;
    }
    let target = [tw[4], tw[5]];
    let pole = pole_node.map(|n| {
        let pw = mat2d_to_f64(ctx.worlds[n]);
        [pw[4], pw[5]]
    });
    let mut lens = Vec::with_capacity(bones.len());
    for &b in bones {
        let Some(len) = bone_world_len(b, ctx.board, ctx.floats, ctx.worlds) else {
            return;
        };
        lens.push(len);
    }
    match bones {
        [b0] => {
            let w0 = mat2d_to_f64(ctx.worlds[*b0]);
            let dx = target[0] - w0[4];
            let dy = target[1] - w0[5];
            if dx.hypot(dy) <= 1e-9 || !aim_bone(*b0, dy.atan2(dx), strength, ctx) {
                return;
            }
            propagate_subtree(*b0, ctx.board, ctx.locals, ctx.worlds);
        }
        [b0, b1] => {
            if !solve_2bone(
                [*b0, *b1],
                [lens[0], lens[1]],
                target,
                invert,
                pole,
                strength,
                ctx,
            ) {
                return;
            }
            propagate_subtree(*b1, ctx.board, ctx.locals, ctx.worlds);
        }
        _ => {
            let _ = solve_fabrik(bones, &lens, target, invert, strength, ctx);
        }
    }
}
