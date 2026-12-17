//! Sibling mask grouping and draw-list emission (P3c Calls 3-4).

use vbie_draw::{BlendMode, DrawEffect, DrawMaskMode, Encoder, FillRule, Mat2D};
use vbie_schema::MaskMode;

use super::{Frame, ShapeOp, finite};
use crate::model::scene::NodeKind;

struct PreparedMask {
    local: Mat2D,
    clips: Vec<(u32, FillRule, Mat2D)>,
    layer_opacity: Option<f32>,
    effect: Option<(DrawEffect, f32, u32)>,
    ops: Vec<ShapeOp>,
}

fn draw_mask_mode(mode: MaskMode, invert: bool) -> DrawMaskMode {
    match (mode, invert) {
        (MaskMode::Alpha | MaskMode::None, false) => DrawMaskMode::Alpha,
        (MaskMode::Luminance, false) => DrawMaskMode::Luminance,
        (MaskMode::Alpha | MaskMode::None, true) => DrawMaskMode::AlphaInverted,
        (MaskMode::Luminance, true) => DrawMaskMode::LuminanceInverted,
    }
}

impl Frame<'_> {
    fn mask_spec(&self, idx: usize) -> Option<(MaskMode, bool)> {
        match &self.board.nodes[idx].kind {
            NodeKind::Shape(s) => s.mask,
            _ => None,
        }
    }

    /// Emits `kids`, wrapping following non-mask siblings under each preceding
    /// mask `Shape` up to the next mask `Shape` (or the end of `kids`).
    pub(super) fn emit_children(&self, kids: &[usize], factor: f32, ctm: Mat2D, out: &mut Encoder) {
        let mut i = 0;
        while i < kids.len() {
            let idx = kids[i];
            let Some((mode, invert)) = self.mask_spec(idx) else {
                self.node(idx, factor, ctm, out);
                i += 1;
                continue;
            };
            let end = kids[i + 1..]
                .iter()
                .position(|&k| self.mask_spec(k).is_some())
                .map_or(kids.len(), |p| i + 1 + p);
            let targets = &kids[i + 1..end];
            if !targets.is_empty() {
                if let Some(mask) = self.prepare_mask(idx, ctm) {
                    out.mask_begin(draw_mask_mode(mode, invert));
                    Self::emit_mask(mask, out);
                    out.mask_content();
                    for &t in targets {
                        self.node(t, factor, ctm, out);
                    }
                    out.mask_end();
                } else if invert {
                    for &t in targets {
                        self.node(t, factor, ctm, out);
                    }
                }
            }
            i = end;
        }
    }

    fn prepare_mask(&self, idx: usize, parent_ctm: Mat2D) -> Option<PreparedMask> {
        let n = &self.board.nodes[idx];
        let NodeKind::Shape(s) = &n.kind else {
            return None;
        };
        let opacity = self.floats[n.transform.opacity].min(1.0);
        if opacity <= 0.0 {
            return None;
        }
        let local = self.local_mat(idx);
        let mask_ctm = parent_ctm * local;
        if !finite(mask_ctm) {
            return None;
        }
        let clips = self.clip_ops(
            &n.clips,
            self.worlds.get(idx).copied().unwrap_or(Mat2D::IDENTITY),
            mask_ctm,
        )?;
        // Mask renders at parent factor 1.0 and Normal blend so parent opacity flows only to content.
        let effect = self.effect(n, mask_ctm);
        let layer_opacity =
            (effect.is_some() || (opacity < 1.0 && n.drawables > 1)).then_some(opacity);
        let ops = self.shape_ops(
            s,
            if layer_opacity.is_some() {
                1.0
            } else {
                opacity
            },
        );
        if ops.is_empty() {
            return None;
        }
        Some(PreparedMask {
            local,
            clips,
            layer_opacity,
            effect,
            ops,
        })
    }

    fn emit_mask(mask: PreparedMask, out: &mut Encoder) {
        out.save();
        out.transform(mask.local);
        for (id, rule, m) in mask.clips {
            out.clip_path(id, rule, m);
        }
        if let Some(opacity) = mask.layer_opacity {
            if let Some((effect, sigma, tint)) = mask.effect {
                out.effect_begin(opacity, BlendMode::Normal, effect, sigma, tint);
            } else {
                out.layer_begin(opacity, BlendMode::Normal);
            }
        }
        Self::emit_shape_ops(mask.ops, out);
        if mask.layer_opacity.is_some() {
            out.layer_end();
        }
        out.restore();
    }
}
