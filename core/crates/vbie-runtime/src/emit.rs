//! Scene → draw list, from the fit `SAVE` on: transforms, opacity fold vs
//! layer (Call 10), blend layers (Call 9) and paint ops.

use vbie_draw::{BlendMode, Encoder, Mat2D, Path};

use crate::model::artboard::ArtboardDef;
use crate::model::paint::{PaintKind, PaintSource};
use crate::model::scene::{NodeKind, local_matrix};

/// Current animated values and generated paths of one instance.
struct Frame<'a> {
    board: &'a ArtboardDef,
    floats: &'a [f32],
    colors: &'a [u32],
    paths: &'a [Path],
}

pub(crate) fn draw_scene(
    board: &ArtboardDef,
    fit: Mat2D,
    floats: &[f32],
    colors: &[u32],
    paths: &[Path],
    out: &mut Encoder,
) {
    let f = Frame {
        board,
        floats,
        colors,
        paths,
    };
    out.save();
    out.transform(fit);
    for &n in &board.roots {
        f.node(n, 1.0, out);
    }
    out.restore();
}

/// `clamp(round_half_away(a × factor), 0, 255)` on the alpha of `argb`.
fn fold_alpha(argb: u32, factor: f32) -> u32 {
    if factor == 1.0 {
        return argb;
    }
    let a = (f64::from(argb >> 24) * f64::from(factor))
        .round()
        .clamp(0.0, 255.0) as u32;
    (a << 24) | (argb & 0x00ff_ffff)
}

impl Frame<'_> {
    /// `factor` is the inherited opacity folded into paint alpha.
    fn node(&self, i: usize, factor: f32, out: &mut Encoder) {
        let n = &self.board.nodes[i];
        let opacity = self.floats[n.transform.opacity].min(1.0);
        if opacity <= 0.0 {
            return;
        }
        let blend = match &n.kind {
            NodeKind::Shape(s) => s.blend,
            NodeKind::Group => BlendMode::Normal,
        };
        let local = local_matrix(self.floats, &n.transform);
        if !local.0.iter().all(|v| v.is_finite()) {
            return; // e.g. a huge scale times an origin overflows f32
        }
        let layer = blend != BlendMode::Normal || (opacity < 1.0 && n.drawables > 1);
        out.save();
        out.transform(local);
        let factor = if layer {
            out.layer_begin(factor * opacity, blend);
            1.0
        } else {
            factor * opacity
        };
        match &n.kind {
            NodeKind::Group => {
                for &c in &n.children {
                    self.node(c, factor, out);
                }
            }
            NodeKind::Shape(s) => {
                let def = &self.board.paths[s.path];
                if !self.paths[s.path].verbs.is_empty() {
                    for p in &s.paints {
                        let argb = match p.source {
                            PaintSource::None => 0,
                            PaintSource::Solid(c) => fold_alpha(self.colors[c], factor),
                        };
                        let PaintKind::Fill(rule) = p.kind;
                        out.fill_solid(def.id, argb, rule);
                    }
                }
            }
        }
        if layer {
            out.layer_end();
        }
        out.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_alpha_rounds_half_away_and_keeps_rgb() {
        assert_eq!(fold_alpha(0xff3b_5bdb, 0.5), 0x803b_5bdb);
        assert_eq!(fold_alpha(0x0100_0000, 0.5), 0x0100_0000);
        assert_eq!(fold_alpha(0x8012_3456, 1.0), 0x8012_3456);
        assert_eq!(fold_alpha(0xff00_0000, 0.25), 0x4000_0000);
    }
}
