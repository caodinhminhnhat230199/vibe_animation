//! Scene → draw list, from the fit `SAVE` on: transforms, opacity fold vs
//! layer (Call 10), blend layers (Call 9) and paint ops.

use vbie_draw::{BlendMode, Encoder, FillRule, GradientStop, Mat2D, Paint, Path, StrokeStyle};

use crate::model::artboard::ArtboardDef;
use crate::model::paint::{PaintKind, PaintSource, StopDef};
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

fn fill(out: &mut Encoder, id: u32, rule: FillRule, paint: Paint) {
    match paint {
        Paint::Solid(argb) => out.fill_solid(id, argb, rule),
        Paint::Linear { start, end, stops } => out.fill_linear(id, rule, start, end, &stops),
        Paint::Radial {
            center,
            radius,
            stops,
        } => out.fill_radial(id, rule, center, radius, &stops),
    }
}

/// The paint for the current slot values with alpha folded by `factor`, gradients
/// normalized (Call 13: sorted, clamped, ≥ 2 stops or solid). `None` skips the op.
pub(crate) fn resolve_paint(
    src: &PaintSource,
    floats: &[f32],
    colors: &[u32],
    factor: f32,
) -> Option<Paint> {
    let (stop_defs, geometry) = match src {
        PaintSource::None => return Some(Paint::Solid(0)),
        PaintSource::Solid(c) => return Some(Paint::Solid(fold_alpha(colors[*c], factor))),
        PaintSource::Linear { start, end, stops } => {
            let (s, e) = (start.map(|i| floats[i]), end.map(|i| floats[i]));
            let ok = s.iter().chain(&e).all(|v| v.is_finite()) && s != e;
            (
                stops,
                ok.then_some(Paint::Linear {
                    start: s,
                    end: e,
                    stops: Vec::new(),
                }),
            )
        }
        PaintSource::Radial {
            center,
            radius,
            stops,
        } => {
            let (c, r) = (center.map(|i| floats[i]), floats[*radius]);
            let ok = c.iter().all(|v| v.is_finite()) && r.is_finite() && r > 0.0;
            (
                stops,
                ok.then_some(Paint::Radial {
                    center: c,
                    radius: r,
                    stops: Vec::new(),
                }),
            )
        }
    };
    let mut stops: Vec<GradientStop> = stop_defs
        .iter()
        .map(|StopDef { color, position }| {
            let p = floats[*position];
            GradientStop {
                position: if p.is_nan() { 0.0 } else { p.clamp(0.0, 1.0) },
                argb: fold_alpha(colors[*color], factor),
            }
        })
        .collect();
    stops.sort_by(|a, b| a.position.total_cmp(&b.position)); // stable
    let last = stops.last()?.argb;
    Some(match geometry {
        Some(Paint::Linear { start, end, .. }) if stops.len() > 1 => {
            Paint::Linear { start, end, stops }
        }
        Some(Paint::Radial { center, radius, .. }) if stops.len() > 1 => Paint::Radial {
            center,
            radius,
            stops,
        },
        _ => Paint::Solid(last),
    })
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
                for p in &s.paints {
                    let pi = match p.kind {
                        PaintKind::Fill(_) => s.path,
                        PaintKind::Stroke { path, .. } => path,
                    };
                    if self.paths[pi].verbs.is_empty() {
                        continue;
                    }
                    let Some(paint) = resolve_paint(&p.source, self.floats, self.colors, factor)
                    else {
                        continue;
                    };
                    let id = self.board.paths[pi].id;
                    match p.kind {
                        PaintKind::Fill(rule) => fill(out, id, rule, paint),
                        PaintKind::Stroke {
                            thickness,
                            miter_limit,
                            cap,
                            join,
                            ..
                        } => {
                            let thickness = self.floats[thickness];
                            if !(thickness > 0.0 && thickness.is_finite()) {
                                continue;
                            }
                            let miter_limit = self.floats[miter_limit];
                            let style = StrokeStyle {
                                thickness,
                                cap,
                                join,
                                miter_limit: if miter_limit.is_finite() {
                                    miter_limit
                                } else {
                                    4.0
                                },
                            };
                            out.stroke(id, &style, &paint);
                        }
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
