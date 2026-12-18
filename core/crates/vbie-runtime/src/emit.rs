//! Scene → draw list, from the fit `SAVE` on: transforms, opacity fold vs
//! layer (Call 10), blend layers (Call 9) and paint ops.

use std::borrow::Cow;

use vbie_draw::{
    BlendMode, DrawEffect, DrawEffectItem, DrawEffectKind, Encoder, FillRule, GradientStop,
    MAX_BLUR_RADIUS, MAX_EFFECT_OFFSET, MAX_EFFECT_SPREAD, MAX_EFFECTS_PER_NODE, Mat2D, MeshVertex,
    Paint, Path, StrokeCap, StrokeJoin, StrokeStyle,
};

mod clip;
mod mask;
mod text;

pub(crate) use text::TextCache;

use crate::geom;
use crate::model::artboard::ArtboardDef;
use crate::model::paint::{PaintKind, PaintSource, StopDef};
use crate::model::scene::{MeshDef, NodeDef, NodeKind, ShapeDef, local_matrix, world_transforms};

/// Current animated values and generated paths of one instance.
pub(super) struct Frame<'a> {
    pub(super) board: &'a ArtboardDef,
    floats: &'a [f32],
    colors: &'a [u32],
    paths: &'a [Path],
    text_paths: &'a [Path],
    pub(super) path_id_offset: u32,
    /// Solved node locals when constraints are active; otherwise evaluated on the fly.
    locals: Option<&'a [Mat2D]>,
    /// Artboard-space transform per node; empty when neither constraints nor clips need it.
    worlds: Cow<'a, [Mat2D]>,
    components: Vec<Option<Frame<'a>>>,
}

pub(crate) struct SceneInput<'a> {
    pub floats: &'a [f32],
    pub colors: &'a [u32],
    pub paths: &'a [Path],
    pub text_paths: &'a [Path],
    pub path_id_offset: u32,
    pub solved: Option<(&'a [Mat2D], &'a [Mat2D])>,
    pub components: Vec<Option<(&'a ArtboardDef, SceneInput<'a>)>>,
}

impl<'a> Frame<'a> {
    fn from_input(board: &'a ArtboardDef, input: SceneInput<'a>) -> Self {
        let has_clips = !board.clips.is_empty() || board.nodes.iter().any(|n| !n.clips.is_empty());
        let (locals, worlds) = match input.solved {
            Some((l, w)) => (Some(l), Cow::Borrowed(w)),
            None => (
                None,
                Cow::Owned(if has_clips || board.has_skins {
                    world_transforms(board, input.floats)
                } else {
                    Vec::new()
                }),
            ),
        };
        let components = input
            .components
            .into_iter()
            .map(|c| c.map(|(cb, ci)| Frame::from_input(cb, ci)))
            .collect();
        Frame {
            board,
            floats: input.floats,
            colors: input.colors,
            paths: input.paths,
            text_paths: input.text_paths,
            path_id_offset: input.path_id_offset,
            locals,
            worlds,
            components,
        }
    }

    fn emit_embedded(&self, factor: f32, ctm: Mat2D, out: &mut Encoder) {
        let Some(clips) = self.clip_ops(&self.board.clips, Mat2D::IDENTITY, ctm) else {
            return;
        };
        for (id, rule, m) in clips {
            out.clip_path(id, rule, m);
        }
        self.emit_children(&self.board.roots, factor, ctm, out);
    }
}

pub(crate) fn draw_scene(
    board: &ArtboardDef,
    fit: Mat2D,
    input: SceneInput<'_>,
    out: &mut Encoder,
) {
    let f = Frame::from_input(board, input);
    // A clip that cannot be expressed skips everything it clips (Call 12).
    let Some(clips) = f.clip_ops(&board.clips, Mat2D::IDENTITY, fit) else {
        return;
    };
    out.save();
    out.transform(fit);
    for (id, rule, m) in clips {
        out.clip_path(id, rule, m);
    }
    f.emit_children(&board.roots, 1.0, fit, out);
    out.restore();
}

/// The platform must never compose a non-finite matrix (`fit·world`, `CTM·clip`).
pub(super) fn finite(m: Mat2D) -> bool {
    m.0.iter().all(|v| v.is_finite())
}

pub(super) enum ShapeOp {
    Fill {
        id: u32,
        rule: FillRule,
        paint: Paint,
    },
    Stroke {
        id: u32,
        style: StrokeStyle,
        paint: Paint,
    },
}

/// `clamp(round_half_away(a × factor), 0, 255)` on the alpha of `argb`.
pub(super) fn fold_alpha(argb: u32, factor: f32) -> u32 {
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
/// miter limit becomes 4, one below 1 becomes 1 (Canvas2D ignores values <= 0).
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
            miter_limit.max(1.0)
        } else {
            4.0
        },
    })
}

impl Frame<'_> {
    pub(super) fn local_mat(&self, i: usize) -> Mat2D {
        match self.locals {
            Some(l) => l[i],
            None => local_matrix(self.floats, &self.board.nodes[i].transform),
        }
    }

    fn effect(&self, node: &NodeDef, ctm: Mat2D) -> Option<(DrawEffect, f32, u32)> {
        let effect = node.effect.as_ref()?;
        let [a, b, c, d, ..] = ctm.0.map(f64::from);
        let scale = a.hypot(b).max(c.hypot(d));
        let sigma = f64::from(self.floats[effect.radius]) * scale;
        (sigma > 0.0).then_some((
            effect.kind,
            sigma.min(32.0) as f32,
            self.colors[effect.tint],
        ))
    }

    pub(super) fn effect_stack(&self, node: &NodeDef, ctm: Mat2D) -> Vec<DrawEffectItem> {
        if node.effect_stack.is_empty() {
            return Vec::new();
        }
        let [a, b, c, d, ..] = ctm.0.map(f64::from);
        let scale = a.hypot(b).max(c.hypot(d));
        let mut items = Vec::new();
        for eff in &node.effect_stack {
            if items.len() >= MAX_EFFECTS_PER_NODE {
                break;
            }
            let sigma = (f64::from(self.floats[eff.blur_radius].max(0.0)) * scale)
                .clamp(0.0, f64::from(MAX_BLUR_RADIUS)) as f32;
            let ox = eff.offset_x.map_or(0.0, |i| {
                (f64::from(self.floats[i]) * scale)
                    .clamp(-f64::from(MAX_EFFECT_OFFSET), f64::from(MAX_EFFECT_OFFSET))
                    as f32
            });
            let oy = eff.offset_y.map_or(0.0, |i| {
                (f64::from(self.floats[i]) * scale)
                    .clamp(-f64::from(MAX_EFFECT_OFFSET), f64::from(MAX_EFFECT_OFFSET))
                    as f32
            });
            let spread = eff.spread.map_or(0.0, |i| {
                (f64::from(self.floats[i].max(0.0)) * scale)
                    .clamp(0.0, f64::from(MAX_EFFECT_SPREAD)) as f32
            });
            let color = eff.tint.map_or(0, |i| self.colors[i]);
            let active = match eff.kind {
                DrawEffectKind::LayerBlur | DrawEffectKind::BackgroundBlur => sigma > 0.0,
                DrawEffectKind::OuterGlow => (sigma > 0.0 || spread > 0.0) && (color >> 24) > 0,
                DrawEffectKind::DropShadow | DrawEffectKind::InnerShadow => {
                    (sigma > 0.0 || spread > 0.0 || ox != 0.0 || oy != 0.0) && (color >> 24) > 0
                }
            };
            if active {
                items.push(DrawEffectItem {
                    kind: eff.kind,
                    sigma,
                    offset_x: ox,
                    offset_y: oy,
                    spread,
                    color,
                });
            }
        }
        // If legacy v1.5 scalar effect is also present alongside v1.6 stack, fold it in.
        if items.len() < MAX_EFFECTS_PER_NODE
            && let Some((kind, sigma, tint)) = self.effect(node, ctm)
        {
            items.push(DrawEffectItem {
                kind: match kind {
                    DrawEffect::Blur => DrawEffectKind::LayerBlur,
                    DrawEffect::Glow => DrawEffectKind::OuterGlow,
                },
                sigma,
                offset_x: 0.0,
                offset_y: 0.0,
                spread: 0.0,
                color: tint,
            });
        }
        items
    }

    /// `factor` is the inherited opacity folded into paint alpha; `ctm` is the
    /// parent's `fit·world` in f32, as the platform composes it.
    fn node(&self, i: usize, factor: f32, ctm: Mat2D, out: &mut Encoder) {
        let n = &self.board.nodes[i];
        let opacity = self.floats[n.transform.opacity].min(1.0);
        if opacity <= 0.0 {
            return;
        }
        let blend = match &n.kind {
            NodeKind::Shape(s) => s.blend,
            NodeKind::Text(t) => t.blend,
            _ => BlendMode::Normal,
        };
        let local = self.local_mat(i);
        // A non-finite local matrix (a huge scale times an origin) or a product
        // that overflows (nested huge scales) skips the subtree.
        let ctm = ctm * local;
        if !finite(ctm) {
            return;
        }
        let Some(clips) = self.clip_ops(
            &n.clips,
            self.worlds.get(i).copied().unwrap_or(Mat2D::IDENTITY),
            ctm,
        ) else {
            return;
        };
        let text_clip = match &n.kind {
            NodeKind::Text(t) => match t.clip_path {
                Some((slot, id)) => {
                    if self.text_paths[slot].verbs.is_empty() {
                        return;
                    }
                    Some(id)
                }
                None => None,
            },
            _ => None,
        };
        let stack = self.effect_stack(n, ctm);
        let effect = if stack.is_empty() {
            self.effect(n, ctm)
        } else {
            None
        };
        let layer = !stack.is_empty()
            || effect.is_some()
            || blend != BlendMode::Normal
            || (opacity < 1.0 && n.drawables > 1);
        out.save();
        out.transform(local);
        for (id, rule, m) in clips {
            out.clip_path(id, rule, m);
        }
        if let Some(id) = text_clip {
            out.clip_path(id + self.path_id_offset, FillRule::NonZero, Mat2D::IDENTITY);
        }
        let factor = if layer {
            if !stack.is_empty() {
                out.effect_stack_begin(factor * opacity, blend, &stack);
            } else if let Some((effect, sigma, tint)) = effect {
                out.effect_begin(factor * opacity, blend, effect, sigma, tint);
            } else {
                out.layer_begin(factor * opacity, blend);
            }
            1.0
        } else {
            factor * opacity
        };
        match &n.kind {
            NodeKind::Group | NodeKind::Bone { .. } => {
                self.emit_children(&n.children, factor, ctm, out)
            }
            NodeKind::Image {
                image_id,
                width,
                height,
                mesh,
            } => {
                if let Some(m) = mesh {
                    self.emit_mesh(
                        *image_id,
                        m,
                        &Paint::Solid(fold_alpha(0xffff_ffff, factor)),
                        out,
                    );
                } else {
                    let (w, h) = (self.floats[*width], self.floats[*height]);
                    if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
                        out.image(*image_id, [-w / 2.0, -h / 2.0, w, h], factor);
                    }
                }
            }
            NodeKind::Shape(s) => {
                if let Some(m) = &s.mesh {
                    self.emit_shape_mesh(s, m, factor, out);
                } else {
                    Self::emit_shape_ops(self.shape_ops(s, factor), out);
                }
            }
            NodeKind::Text(t) => self.emit_text_node(t, factor, out),
            NodeKind::Component(c) => {
                if let Some(Some(child)) = self.components.get(c.child_idx) {
                    child.emit_embedded(factor, ctm, out);
                }
            }
        }
        if layer {
            out.layer_end();
        }
        out.restore();
    }

    pub(super) fn shape_ops(&self, s: &ShapeDef, factor: f32) -> Vec<ShapeOp> {
        let mut ops = Vec::new();
        for p in &s.paints {
            let pi = match p.kind {
                PaintKind::Fill(_) => s.path,
                PaintKind::Stroke { path, .. } => path,
            };
            if self.paths[pi].verbs.is_empty() {
                continue;
            }
            let Some(paint) = resolve_paint(&p.source, self.floats, self.colors, factor) else {
                continue;
            };
            let id = self.board.paths[pi].id + self.path_id_offset;
            match p.kind {
                PaintKind::Fill(rule) => ops.push(ShapeOp::Fill { id, rule, paint }),
                PaintKind::Stroke {
                    thickness,
                    miter_limit,
                    cap,
                    join,
                    ..
                } => {
                    let Some(style) =
                        stroke_style(self.floats[thickness], self.floats[miter_limit], cap, join)
                    else {
                        continue;
                    };
                    ops.push(ShapeOp::Stroke { id, style, paint });
                }
            }
        }
        ops
    }

    pub(super) fn emit_shape_ops(ops: Vec<ShapeOp>, out: &mut Encoder) {
        for op in ops {
            match op {
                ShapeOp::Fill { id, rule, paint } => fill(out, id, rule, paint),
                ShapeOp::Stroke { id, style, paint } => out.stroke(id, &style, &paint),
            }
        }
    }

    fn build_mesh_vertices(&self, m: &MeshDef) -> Vec<MeshVertex> {
        let bone_xforms = geom::compute_skin_xforms(m.skin.as_ref(), Some(&self.worlds));
        m.vertices
            .iter()
            .map(|v| {
                let bx = self.floats[v.x];
                let by = self.floats[v.y];
                let [x, y] = if bone_xforms.is_empty() || v.weights.is_empty() {
                    [bx, by]
                } else {
                    let mut vw = [(0usize, 0.0_f32); geom::MAX_WEIGHTS_PER_VERTEX];
                    let mut len = 0;
                    for &(bone_idx, slot) in &v.weights {
                        if len >= geom::MAX_WEIGHTS_PER_VERTEX {
                            break;
                        }
                        let w = self.floats[slot];
                        if w.is_finite()
                            && w > 0.0
                            && bone_xforms.get(bone_idx).is_some_and(Option::is_some)
                        {
                            vw[len] = (bone_idx, w);
                            len += 1;
                        }
                    }
                    geom::deform_point(bx, by, &bone_xforms, &vw[..len])
                };
                let bu = self.floats[v.u];
                let bv = self.floats[v.v];
                MeshVertex {
                    x: if x.is_finite() { x } else { 0.0 },
                    y: if y.is_finite() { y } else { 0.0 },
                    u: if bu.is_finite() { bu } else { 0.0 },
                    v: if bv.is_finite() { bv } else { 0.0 },
                }
            })
            .collect()
    }

    fn emit_mesh(&self, image_id: u32, m: &MeshDef, paint: &Paint, out: &mut Encoder) {
        if m.vertices.is_empty() || m.indices.len() < 3 {
            return;
        }
        let verts = self.build_mesh_vertices(m);
        out.vertices(image_id, &verts, &m.indices, paint);
    }

    fn emit_shape_mesh(&self, s: &ShapeDef, m: &MeshDef, factor: f32, out: &mut Encoder) {
        if m.vertices.is_empty() || m.indices.len() < 3 {
            return;
        }
        let mut verts: Option<Vec<MeshVertex>> = None;
        for p in &s.paints {
            if !matches!(p.kind, PaintKind::Fill(_)) {
                continue;
            }
            let Some(paint) = resolve_paint(&p.source, self.floats, self.colors, factor) else {
                continue;
            };
            let v = verts.get_or_insert_with(|| self.build_mesh_vertices(m));
            out.vertices(0, v, &m.indices, &paint);
        }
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
        assert_eq!(style(2.0, f32::NEG_INFINITY).unwrap().miter_limit, 4.0);
        for low in [-3.0, 0.0, 0.5] {
            assert_eq!(style(2.0, low).unwrap().miter_limit, 1.0);
        }
    }
}
