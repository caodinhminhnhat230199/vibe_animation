//! Clips (Call 12): clip matrices relative to the CTM.

use vbie_draw::{FillRule, Mat2D};

use super::{Frame, finite};
use crate::model::scene::ClipDef;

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
                Some((self.board.paths[c.path].id + self.path_id_offset, c.rule, m))
            })
            .collect()
    }
}
