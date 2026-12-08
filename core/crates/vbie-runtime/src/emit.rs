//! Scene → draw list, from the fit `SAVE` on: transforms, opacity fold vs
//! layer (Call 10), blend layers (Call 9) and paint ops.

use vbie_draw::{
    BlendMode, Encoder, FillRule, GradientStop, Mat2D, Paint, Path, StrokeCap, StrokeJoin,
    StrokeStyle,
};

use crate::model::artboard::ArtboardDef;
use crate::model::paint::{PaintKind, PaintSource, StopDef};
use crate::model::scene::{ClipDef, NodeKind, local_matrix};

/// Current animated values and generated paths of one instance.
struct Frame<'a> {
    board: &'a ArtboardDef,
    floats: &'a [f32],
    colors: &'a [u32],
    paths: &'a [Path],
    /// Artboard-space transform per node; empty when no clip needs it.
    worlds: Vec<Mat2D>,
}

/// Artboard-space transform (fit excluded) of every node, `board.nodes` order.
pub(crate) fn world_transforms(board: &ArtboardDef, floats: &[f32]) -> Vec<Mat2D> {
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

pub(crate) fn draw_scene(
    board: &ArtboardDef,
    fit: Mat2D,
    floats: &[f32],
    colors: &[u32],
    paths: &[Path],
    out: &mut Encoder,
) {
    let has_clips = !board.clips.is_empty() || board.nodes.iter().any(|n| !n.clips.is_empty());
    let f = Frame {
        board,
        floats,
        colors,
        paths,
        worlds: if has_clips {
            world_transforms(board, floats)
        } else {
            Vec::new()
        },
    };
    // A clip that cannot be expressed skips everything it clips (Call 12).
    let Some(clips) = f.clip_ops(&board.clips, Mat2D::IDENTITY) else {
        return;
    };
    out.save();
    out.transform(fit);
    for (id, rule, m) in clips {
        out.clip_path(id, rule, m);
    }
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
                // `+ 0.0` turns -0.0 into 0.0 so total_cmp never reorders equal stops.
                position: if p.is_nan() {
                    0.0
                } else {
                    p.clamp(0.0, 1.0) + 0.0
                },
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

/// `None` skips the stroke (thickness not positive and finite); a non-finite
/// miter limit becomes 4.
fn stroke_style(
    thickness: f32,
    miter_limit: f32,
    cap: StrokeCap,
    join: StrokeJoin,
) -> Option<StrokeStyle> {
    (thickness > 0.0 && thickness.is_finite()).then_some(StrokeStyle {
        thickness,
        cap,
        join,
        miter_limit: if miter_limit.is_finite() {
            miter_limit
        } else {
            4.0
        },
    })
}

impl Frame<'_> {
    /// `(path id, rule, W⁻¹·S)` per clip, where `world` is `W` of the clipped node
    /// and `S` the source's world matrix. `None` when `W` is singular, a source path
    /// is empty or a matrix is not finite: the clipped subtree is skipped.
    fn clip_ops(&self, clips: &[ClipDef], world: Mat2D) -> Option<Vec<(u32, FillRule, Mat2D)>> {
        clips
            .iter()
            .map(|c| {
                if self.paths[c.path].verbs.is_empty() {
                    return None;
                }
                let m = world.relative(self.worlds[c.source_node])?;
                Some((self.board.paths[c.path].id, c.rule, m))
            })
            .collect()
    }

    /// `factor` is the inherited opacity folded into paint alpha.
    fn node(&self, i: usize, factor: f32, out: &mut Encoder) {
        let n = &self.board.nodes[i];
        let opacity = self.floats[n.transform.opacity].min(1.0);
        if opacity <= 0.0 {
            return;
        }
        let blend = match &n.kind {
            NodeKind::Shape(s) => s.blend,
            _ => BlendMode::Normal,
        };
        let local = local_matrix(self.floats, &n.transform);
        if !local.0.iter().all(|v| v.is_finite()) {
            return; // e.g. a huge scale times an origin overflows f32
        }
        let Some(clips) = self.clip_ops(
            &n.clips,
            self.worlds.get(i).copied().unwrap_or(Mat2D::IDENTITY),
        ) else {
            return;
        };
        let layer = blend != BlendMode::Normal || (opacity < 1.0 && n.drawables > 1);
        out.save();
        out.transform(local);
        for (id, rule, m) in clips {
            out.clip_path(id, rule, m);
        }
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
            &NodeKind::Image {
                image_id,
                width,
                height,
            } => {
                let (w, h) = (self.floats[width], self.floats[height]);
                if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
                    out.image(image_id, [-w / 2.0, -h / 2.0, w, h], factor);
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
                            let Some(style) = stroke_style(
                                self.floats[thickness],
                                self.floats[miter_limit],
                                cap,
                                join,
                            ) else {
                                continue;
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

    const NAN: f32 = f32::NAN;

    fn two_stops() -> Vec<StopDef> {
        (0..2)
            .map(|i| StopDef {
                color: i,
                position: i,
            })
            .collect()
    }

    // floats: [start.x, start.y, end.x, end.y, p0, p1]; colors: [red, blue]
    fn linear(floats: &[f32]) -> Option<Paint> {
        let src = PaintSource::Linear {
            start: [0, 1],
            end: [2, 3],
            stops: vec![
                StopDef {
                    color: 0,
                    position: 4,
                },
                StopDef {
                    color: 1,
                    position: 5,
                },
            ],
        };
        resolve_paint(&src, floats, &[0xffff_0000, 0xff00_00ff], 1.0)
    }

    #[test]
    fn non_finite_gradient_geometry_is_solid_of_last_stop() {
        assert!(matches!(
            linear(&[0., 0., 10., 0., 0., 1.]),
            Some(Paint::Linear { .. })
        ));
        for bad in [NAN, f32::INFINITY] {
            assert_eq!(
                linear(&[0., 0., bad, 0., 0., 1.]),
                Some(Paint::Solid(0xff00_00ff))
            );
        }
        let radial = PaintSource::Radial {
            center: [0, 1],
            radius: 2,
            stops: two_stops(),
        };
        let r = |f: &[f32]| resolve_paint(&radial, f, &[0xffff_0000, 0xff00_00ff], 1.0);
        assert_eq!(r(&[0., NAN, 5., 0., 1.]), Some(Paint::Solid(0xff00_00ff)));
        assert_eq!(
            r(&[0., 0., f32::INFINITY, 0., 1.]),
            Some(Paint::Solid(0xff00_00ff))
        );
    }

    #[test]
    fn stop_positions_are_normalized() {
        let Some(Paint::Linear { stops, .. }) = linear(&[0., 0., 10., 0., NAN, -0.0]) else {
            panic!("expected a linear gradient");
        };
        let bits: Vec<u32> = stops.iter().map(|s| s.position.to_bits()).collect();
        assert_eq!(bits, [0.0f32.to_bits(); 2]); // NaN -> 0, -0.0 -> +0.0
        assert_eq!(stops[0].argb, 0xffff_0000); // stable: not reordered by -0.0
    }

    #[test]
    fn non_finite_stroke_values_are_defused() {
        let style = |t, m| stroke_style(t, m, StrokeCap::Butt, StrokeJoin::Miter);
        for t in [NAN, f32::INFINITY, 0.0, -1.0] {
            assert!(style(t, 4.0).is_none());
        }
        assert_eq!(style(2.0, NAN).unwrap().miter_limit, 4.0);
        assert_eq!(style(2.0, f32::INFINITY).unwrap().miter_limit, 4.0);
        assert_eq!(style(2.0, 7.0).unwrap().miter_limit, 7.0);
    }
}
