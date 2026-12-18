//! Deterministic `f64` constraint & IK solver over artboard local and world transforms.

mod ik;
mod spatial;

use std::f64::consts::{PI, TAU};

use vbie_draw::{Mat2D, Path};

use super::skin::{invert_mat2d_f64, mat2d_to_f64, mul_mat2d_f64};
use crate::model::artboard::ArtboardDef;
use crate::model::constraints::ConstraintKind;
use crate::model::scene::local_matrix;

#[derive(Clone, Copy)]
pub(super) struct Trs64 {
    pub x: f64,
    pub y: f64,
    pub rot: f64,
    pub sx: f64,
    pub sy: f64,
}

pub(super) struct SolverCtx<'a> {
    pub board: &'a ArtboardDef,
    pub floats: &'a [f32],
    pub paths: &'a [Path],
    pub locals: &'a mut [Mat2D],
    pub worlds: &'a mut [Mat2D],
}

pub(super) fn finite_mat(m: [f64; 6]) -> Option<Mat2D> {
    let out = Mat2D(m.map(|v| v as f32));
    out.0.iter().all(|v| v.is_finite()).then_some(out)
}

pub(super) fn decompose(m: [f64; 6]) -> Option<Trs64> {
    if !m.iter().all(|v| v.is_finite()) {
        return None;
    }
    let [a, b, c, d, x, y] = m;
    let sx = a.hypot(b);
    let (rot, sy) = if sx > 1e-12 {
        (b.atan2(a), (a * d - b * c) / sx)
    } else {
        let len_y = c.hypot(d);
        if len_y > 1e-12 {
            ((-c).atan2(d), len_y)
        } else {
            (0.0, 0.0)
        }
    };
    let trs = Trs64 { x, y, rot, sx, sy };
    (trs.x.is_finite()
        && trs.y.is_finite()
        && trs.rot.is_finite()
        && trs.sx.is_finite()
        && trs.sy.is_finite())
    .then_some(trs)
}

pub(super) fn recompose(t: Trs64) -> [f64; 6] {
    let (sin, cos) = t.rot.sin_cos();
    [cos * t.sx, sin * t.sx, -sin * t.sy, cos * t.sy, t.x, t.y]
}

pub(super) fn lerp_angle(a: f64, b: f64, t: f64) -> f64 {
    let mut diff = (b - a).rem_euclid(TAU);
    if diff > PI {
        diff -= TAU;
    }
    a + diff * t
}

pub(super) fn blend_mat(base: Mat2D, target: [f64; 6], strength: f64) -> Option<Mat2D> {
    if strength <= 0.0 {
        return Some(base);
    }
    if strength >= 1.0 {
        return finite_mat(target);
    }
    let a = decompose(mat2d_to_f64(base))?;
    let b = decompose(target)?;
    let t = strength;
    let out = Trs64 {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        rot: lerp_angle(a.rot, b.rot, t),
        sx: a.sx + (b.sx - a.sx) * t,
        sy: a.sy + (b.sy - a.sy) * t,
    };
    finite_mat(recompose(out))
}

pub(super) fn parent_world_inv(
    node: usize,
    board: &ArtboardDef,
    worlds: &[Mat2D],
) -> Option<(Mat2D, [f64; 6])> {
    let pw = match board.nodes[node].parent {
        Some(p) => worlds[p],
        None => Mat2D::IDENTITY,
    };
    let inv = invert_mat2d_f64(mat2d_to_f64(pw))?;
    Some((pw, inv))
}

pub(super) fn apply_desired_world(
    owner: usize,
    desired_world: [f64; 6],
    strength: f64,
    board: &ArtboardDef,
    locals: &mut [Mat2D],
    worlds: &mut [Mat2D],
) {
    let Some((_, inv_parent)) = parent_world_inv(owner, board, worlds) else {
        return;
    };
    let desired_local = mul_mat2d_f64(inv_parent, desired_world);
    let Some(new_local) = blend_mat(locals[owner], desired_local, strength) else {
        return;
    };
    locals[owner] = new_local;
    propagate_subtree(owner, board, locals, worlds);
}

pub(super) fn propagate_subtree(
    root: usize,
    board: &ArtboardDef,
    locals: &[Mat2D],
    worlds: &mut [Mat2D],
) {
    let parent_w = match board.nodes[root].parent {
        Some(p) => worlds[p],
        None => Mat2D::IDENTITY,
    };
    worlds[root] = parent_w * locals[root];
    let mut stack = vec![root];
    while let Some(idx) = stack.pop() {
        let pw = worlds[idx];
        for &child in &board.nodes[idx].children {
            worlds[child] = pw * locals[child];
            stack.push(child);
        }
    }
}

/// Evaluates all artboard constraints in resolved topological order, updating
/// `locals` and `worlds` deterministically in `f64`.
pub(crate) fn solve_constraints(
    board: &ArtboardDef,
    floats: &[f32],
    paths: &[Path],
    locals: &mut Vec<Mat2D>,
    worlds: &mut Vec<Mat2D>,
) {
    let n = board.nodes.len();
    locals.resize(n, Mat2D::IDENTITY);
    for (i, node) in board.nodes.iter().enumerate() {
        locals[i] = local_matrix(floats, &node.transform);
    }
    worlds.resize(n, Mat2D::IDENTITY);
    let mut stack: Vec<(usize, Mat2D)> =
        board.roots.iter().map(|&r| (r, Mat2D::IDENTITY)).collect();
    while let Some((i, pw)) = stack.pop() {
        worlds[i] = pw * locals[i];
        stack.extend(board.nodes[i].children.iter().map(|&c| (c, worlds[i])));
    }

    let mut ctx = SolverCtx {
        board,
        floats,
        paths,
        locals,
        worlds,
    };
    for c in &board.constraints {
        let raw_s = floats[c.strength];
        if !raw_s.is_finite() || raw_s <= 0.0 {
            continue;
        }
        let strength = f64::from(raw_s.clamp(0.0, 1.0));
        match &c.kind {
            ConstraintKind::Ik {
                bones,
                invert,
                pole_node,
            } => {
                ik::solve_ik(
                    bones,
                    c.target_node,
                    *invert,
                    *pole_node,
                    strength,
                    &mut ctx,
                );
            }
            kind => {
                spatial::solve_spatial(kind, c.target_node, strength, &mut ctx);
            }
        }
    }
}
