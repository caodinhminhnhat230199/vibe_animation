use vbie_schema::DistanceMode;

use super::{SolverCtx, apply_desired_world, decompose, recompose};
use crate::geom::sample_point_and_tangent;
use crate::geom::skin::mat2d_to_f64;
use crate::model::constraints::ConstraintKind;

pub(super) fn solve_spatial(
    kind: &ConstraintKind,
    target_node: usize,
    strength: f64,
    ctx: &mut SolverCtx<'_>,
) {
    let tw_raw = mat2d_to_f64(ctx.worlds[target_node]);
    if !tw_raw.iter().all(|v| v.is_finite()) {
        return;
    }

    match *kind {
        ConstraintKind::Transform {
            owner_node,
            copy_x,
            copy_y,
            copy_rot,
            copy_scale,
        } => {
            let (Some(ow), Some(tw)) = (
                decompose(mat2d_to_f64(ctx.worlds[owner_node])),
                decompose(tw_raw),
            ) else {
                return;
            };
            let mut desired = ow;
            if copy_x {
                desired.x = tw.x;
            }
            if copy_y {
                desired.y = tw.y;
            }
            if copy_rot {
                desired.rot = tw.rot;
            }
            if copy_scale {
                desired.sx = tw.sx;
                desired.sy = tw.sy;
            }
            apply_desired_world(
                owner_node,
                recompose(desired),
                strength,
                ctx.board,
                ctx.locals,
                ctx.worlds,
            );
        }
        ConstraintKind::Rotation {
            owner_node,
            offset_angle,
        } => {
            let (Some(mut desired), Some(tw)) = (
                decompose(mat2d_to_f64(ctx.worlds[owner_node])),
                decompose(tw_raw),
            ) else {
                return;
            };
            let off = f64::from(ctx.floats[offset_angle]);
            desired.rot = if off.is_finite() {
                tw.rot + off
            } else {
                tw.rot
            };
            apply_desired_world(
                owner_node,
                recompose(desired),
                strength,
                ctx.board,
                ctx.locals,
                ctx.worlds,
            );
        }
        ConstraintKind::Scale {
            owner_node,
            copy_x,
            copy_y,
        } => {
            let (Some(mut desired), Some(tw)) = (
                decompose(mat2d_to_f64(ctx.worlds[owner_node])),
                decompose(tw_raw),
            ) else {
                return;
            };
            if copy_x {
                desired.sx = tw.sx;
            }
            if copy_y {
                desired.sy = tw.sy;
            }
            apply_desired_world(
                owner_node,
                recompose(desired),
                strength,
                ctx.board,
                ctx.locals,
                ctx.worlds,
            );
        }
        ConstraintKind::Distance {
            owner_node,
            distance,
            mode,
        } => {
            let req = f64::from(ctx.floats[distance]);
            if !req.is_finite() {
                return;
            }
            let req = req.max(0.0);
            let Some(mut desired) = decompose(mat2d_to_f64(ctx.worlds[owner_node])) else {
                return;
            };
            let dx = desired.x - tw_raw[4];
            let dy = desired.y - tw_raw[5];
            let d = dx.hypot(dy);
            if !d.is_finite() {
                return;
            }
            let active = match mode {
                DistanceMode::Limit => true,
                DistanceMode::Min => d < req,
                DistanceMode::Max => d > req,
            };
            if !active {
                return;
            }
            let (ux, uy) = if d > 1e-9 {
                (dx / d, dy / d)
            } else {
                (1.0, 0.0)
            };
            desired.x = tw_raw[4] + ux * req;
            desired.y = tw_raw[5] + uy * req;
            apply_desired_world(
                owner_node,
                recompose(desired),
                strength,
                ctx.board,
                ctx.locals,
                ctx.worlds,
            );
        }
        ConstraintKind::FollowPath {
            owner_node,
            target_path,
            path_offset,
            orient,
            offset_angle,
        } => {
            let Some(path) = ctx.paths.get(target_path) else {
                return;
            };
            let Some((pt, tan)) = sample_point_and_tangent(path, ctx.floats[path_offset]) else {
                return;
            };
            let Some(mut desired) = decompose(mat2d_to_f64(ctx.worlds[owner_node])) else {
                return;
            };
            let px = f64::from(pt[0]);
            let py = f64::from(pt[1]);
            desired.x = tw_raw[0] * px + tw_raw[2] * py + tw_raw[4];
            desired.y = tw_raw[1] * px + tw_raw[3] * py + tw_raw[5];
            if orient {
                let tx = tw_raw[0] * f64::from(tan[0]) + tw_raw[2] * f64::from(tan[1]);
                let ty = tw_raw[1] * f64::from(tan[0]) + tw_raw[3] * f64::from(tan[1]);
                if tx.hypot(ty) > 1e-9 && tx.is_finite() && ty.is_finite() {
                    let off = f64::from(ctx.floats[offset_angle]);
                    desired.rot = ty.atan2(tx) + if off.is_finite() { off } else { 0.0 };
                }
            }
            apply_desired_world(
                owner_node,
                recompose(desired),
                strength,
                ctx.board,
                ctx.locals,
                ctx.worlds,
            );
        }
        ConstraintKind::Ik { .. } => {}
    }
}
