//! Clips (Call 12): artboard-space node transforms and clip matrices relative to the CTM.

use vbie_draw::{FillRule, Mat2D};

use super::{Frame, finite};
use crate::model::artboard::ArtboardDef;
use crate::model::scene::{ClipDef, local_matrix};

/// Artboard-space transform (fit excluded) of every node, `board.nodes` order.
pub(super) fn world_transforms(board: &ArtboardDef, floats: &[f32]) -> Vec<Mat2D> {
    let mut out = vec![Mat2D::IDENTITY; board.nodes.len()];
    let mut stack: Vec<(usize, Mat2D)> =
        board.roots.iter().map(|&r| (r, Mat2D::IDENTITY)).collect();
    while let Some((i, parent)) = stack.pop() {
        let n = &board.nodes[i];
        out[i] = parent * local_matrix(floats, &n.transform);
        stack.extend(n.children.iter().map(|&c| (c, out[i])));
    }
    out
}

impl Frame<'_> {
    /// `(path id, rule, W⁻¹·S)` per clip, where `world` is `W` of the clipped node
    /// and `S` the source's world matrix. `None` when `W` is singular, a source path
    /// is empty or a matrix, or its product with `ctm`, is not finite: the clipped
    /// subtree is skipped.
    pub(super) fn clip_ops(
        &self,
        clips: &[ClipDef],
        world: Mat2D,
        ctm: Mat2D,
    ) -> Option<Vec<(u32, FillRule, Mat2D)>> {
        clips
            .iter()
            .map(|c| {
                if self.paths[c.path].verbs.is_empty() {
                    return None;
                }
                let m = world.relative(self.worlds[c.source_node])?;
                if !finite(ctm * m) {
                    return None;
                }
                Some((self.board.paths[c.path].id, c.rule, m))
            })
            .collect()
    }
}
