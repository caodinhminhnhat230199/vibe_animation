//! Replay state and per-command semantics (ADR-0004 replay rules, tiny-skia
//! column of the P1c replay table).

use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, MaskType, Paint, Path, PathBuilder, Pixmap, Shader, Stroke,
    Transform,
};
use vbie_draw::{Command, DrawMaskMode, Mat2D, StrokeCap, StrokeJoin, StrokeStyle, Verb};

use crate::image::Image;
use crate::layer::{Effect, Layer, MAX_LAYER_DEPTH};
use crate::mask;
use crate::paint;

/// What SAVE and LAYER_BEGIN push and RESTORE / LAYER_END bring back.
#[derive(Clone)]
struct State {
    ctm: Transform,
    /// Shared until a CLIP_PATH changes it, so SAVE never copies a mask.
    clip: Option<Rc<Mask>>,
}

/// Unified stack for SAVE, LAYER_BEGIN, and MASK_* blocks.
struct Entry {
    state: State,
    kind: EntryKind,
}

enum EntryKind {
    Save,
    Layer(Layer),
    MaskPhase { mode: DrawMaskMode, parent: Pixmap },
    MaskContent { mask: Mask, parent: Pixmap },
    CappedMaskBegin,
    CappedMaskContent,
}

struct Replay {
    /// The innermost open layer, or the output.
    target: Pixmap,
    state: State,
    stack: Vec<Entry>,
    /// Open layers in `stack`.
    layers: usize,
    /// `None` = defined but empty (no tiny-skia geometry): paints skip it,
    /// a clip to it clips everything.
    paths: HashMap<u32, Option<Path>>,
    images: HashMap<u32, Image>,
}

pub(crate) fn replay(commands: &[Command], target: Pixmap) -> Pixmap {
    let mut r = Replay {
        target,
        state: State {
            ctm: Transform::identity(),
            clip: None,
        },
        stack: Vec::new(),
        layers: 0,
        paths: HashMap::new(),
        images: HashMap::new(),
    };
    for c in commands {
        r.apply(c);
    }
    // Entries still open at the end are popped in order.
    while !r.stack.is_empty() {
        r.restore();
    }
    r.target
}

impl Replay {
    fn apply(&mut self, c: &Command) {
        match c {
            Command::DefinePath { id, path } | Command::UpdatePath { id, path } => {
                self.paths.insert(*id, build_path(path));
            }
            Command::FreePath { id } => {
                self.paths.remove(id);
            }
            Command::Save => self.push(EntryKind::Save),
            Command::Restore | Command::LayerEnd => self.restore(),
            Command::Transform(m) => self.state.ctm = self.state.ctm.pre_concat(transform(*m)),
            Command::ClipPath {
                path_id,
                rule,
                matrix,
            } => self.clip(*path_id, fill_rule(*rule), *matrix),
            Command::FillSolid {
                path_id,
                argb,
                rule,
            } => self.fill(
                *path_id,
                fill_rule(*rule),
                Some(Shader::SolidColor(paint::color(*argb))),
            ),
            Command::FillLinear {
                path_id,
                rule,
                start,
                end,
                stops,
            } => self.fill(
                *path_id,
                fill_rule(*rule),
                paint::linear(*start, *end, stops),
            ),
            Command::FillRadial {
                path_id,
                rule,
                center,
                radius,
                stops,
            } => self.fill(
                *path_id,
                fill_rule(*rule),
                paint::radial(*center, *radius, stops),
            ),
            Command::Stroke {
                path_id,
                style,
                paint,
            } => self.stroke(*path_id, style, paint::shader(paint)),
            Command::LayerBegin { opacity, blend } => {
                self.begin_layer(*opacity, *blend, None);
            }
            Command::EffectBegin {
                opacity,
                blend,
                effect,
                sigma,
                tint,
            } => {
                let effect = Effect::new(&self.target, *effect, *sigma, *tint);
                self.begin_layer(*opacity, *blend, effect);
            }
            Command::EffectStackBegin {
                opacity,
                blend,
                effects,
            } => {
                let effect = Effect::stack(&self.target, effects);
                self.begin_layer(*opacity, *blend, effect);
            }
            Command::DefineImage { id, mime, bytes } => {
                if let Some(img) = Image::define(self.images.get(id), *mime, bytes) {
                    self.images.insert(*id, img);
                }
            }
            Command::Image { id, rect, opacity } => {
                if let Some(img) = self.images.get(id) {
                    let (ctm, clip) = (self.state.ctm, self.state.clip.as_deref());
                    img.draw(&mut self.target, *rect, *opacity, ctm, clip);
                }
            }
            Command::MaskBegin(mode) => self.mask_begin(*mode),
            Command::MaskContent => self.mask_content(),
            Command::MaskEnd => self.mask_end(),
            Command::Vertices {
                image_id,
                vertices,
                indices,
                paint,
            } => {
                if *image_id == 0 {
                    let (ctm, clip) = (self.state.ctm, self.state.clip.as_deref());
                    crate::mesh::draw_vertices(
                        &mut self.target,
                        vertices,
                        indices,
                        paint,
                        None,
                        ctm,
                        clip,
                    );
                } else if let Some(tex) = self.images.get(image_id).and_then(Image::texture) {
                    let (ctm, clip) = (self.state.ctm, self.state.clip.as_deref());
                    crate::mesh::draw_vertices(
                        &mut self.target,
                        vertices,
                        indices,
                        paint,
                        Some(tex),
                        ctm,
                        clip,
                    );
                }
            }
        }
    }

    fn begin_layer(&mut self, opacity: f32, blend: vbie_draw::BlendMode, effect: Option<Effect>) {
        if self.layers >= MAX_LAYER_DEPTH {
            // LAYER_END still restores when no offscreen surface can be opened.
            self.push(EntryKind::Save);
            return;
        }
        let clear_clip = effect.is_some();
        let layer = Layer::begin(&mut self.target, opacity, blend, effect);
        self.layers += 1;
        self.push(EntryKind::Layer(layer));
        if clear_clip {
            // Filter the full source. Restore reapplies the held clip to the filtered result.
            self.state.clip = None;
        }
    }

    fn push(&mut self, kind: EntryKind) {
        let state = self.state.clone();
        self.stack.push(Entry { state, kind });
    }

    fn mask_begin(&mut self, mode: DrawMaskMode) {
        if self.layers + 2 > MAX_LAYER_DEPTH {
            self.push(EntryKind::CappedMaskBegin);
            return;
        }
        let state = self.state.clone();
        self.layers += 2;
        let blank = mask::blank_like(&self.target);
        let parent = std::mem::replace(&mut self.target, blank);
        self.state.clip = None;
        self.stack.push(Entry {
            state,
            kind: EntryKind::MaskPhase { mode, parent },
        });
    }

    fn mask_content(&mut self) {
        let mut idx = self.stack.len();
        while idx > 0 {
            idx -= 1;
            match self.stack[idx].kind {
                EntryKind::Save | EntryKind::Layer(_) => {}
                EntryKind::MaskPhase { .. } | EntryKind::CappedMaskBegin => {
                    while self.stack.len() > idx + 1 {
                        self.restore();
                    }
                    let Some(e) = self.stack.pop() else { return };
                    match e.kind {
                        EntryKind::CappedMaskBegin => {
                            self.state = e.state.clone();
                            self.stack.push(Entry {
                                state: e.state,
                                kind: EntryKind::CappedMaskContent,
                            });
                        }
                        EntryKind::MaskPhase { mode, parent } => {
                            let content = mask::blank_like(&parent);
                            let mask_pix = std::mem::replace(&mut self.target, content);
                            let m = mask::into_mask(mask_pix, mode);
                            self.state = State {
                                ctm: e.state.ctm,
                                clip: None,
                            };
                            self.stack.push(Entry {
                                state: e.state,
                                kind: EntryKind::MaskContent { mask: m, parent },
                            });
                        }
                        _ => {}
                    }
                    return;
                }
                _ => return,
            }
        }
    }

    fn mask_end(&mut self) {
        let mut idx = self.stack.len();
        while idx > 0 {
            idx -= 1;
            match self.stack[idx].kind {
                EntryKind::Save | EntryKind::Layer(_) => {}
                EntryKind::MaskPhase { .. }
                | EntryKind::MaskContent { .. }
                | EntryKind::CappedMaskBegin
                | EntryKind::CappedMaskContent => {
                    while self.stack.len() > idx + 1 {
                        self.restore();
                    }
                    self.restore();
                    return;
                }
            }
        }
    }

    /// Pops the top entry; an empty stack is a no-op. A layer gets the
    /// transform and clip of its LAYER_BEGIN back, then composites through
    /// that clip.
    fn restore(&mut self) {
        let Some(e) = self.stack.pop() else { return };
        self.state = e.state;
        match e.kind {
            EntryKind::Save | EntryKind::CappedMaskBegin | EntryKind::CappedMaskContent => {}
            EntryKind::Layer(layer) => {
                self.layers -= 1;
                layer.end(&mut self.target, self.state.clip.as_deref());
            }
            EntryKind::MaskPhase { parent, .. } => {
                // Incomplete mask without MASK_CONTENT: discard mask surface.
                self.layers -= 2;
                self.target = parent;
            }
            EntryKind::MaskContent { mask, parent } => {
                self.layers -= 2;
                let content = std::mem::replace(&mut self.target, parent);
                mask::composite_masked(
                    &mut self.target,
                    &content,
                    mask,
                    self.state.clip.as_deref(),
                );
            }
        }
    }

    /// Anti-aliased, intersected with the current clip. A non-finite matrix
    /// skips the clip.
    fn clip(&mut self, id: u32, rule: FillRule, m: Mat2D) {
        let Some(path) = self.paths.get(&id) else {
            return;
        };
        if !m.0.iter().all(|v| v.is_finite()) {
            return;
        }
        let ts = self.state.ctm.pre_concat(transform(m));
        match (path, &mut self.state.clip) {
            (Some(path), Some(mask)) => Rc::make_mut(mask).intersect_path(path, rule, true, ts),
            (Some(path), None) => {
                let mut mask = self.empty_mask();
                mask.fill_path(path, rule, true, ts);
                self.state.clip = Some(Rc::new(mask));
            }
            // An empty path clips everything.
            (None, _) => self.state.clip = Some(Rc::new(self.empty_mask())),
        }
    }

    /// Fully clipped mask the size of the target (infallible, unlike `Mask::new`).
    fn empty_mask(&self) -> Mask {
        let mut mask = Mask::from_pixmap(self.target.as_ref(), MaskType::Alpha);
        mask.clear();
        mask
    }

    fn fill(&mut self, id: u32, rule: FillRule, shader: Option<Shader<'static>>) {
        let (Some(Some(path)), Some(shader)) = (self.paths.get(&id), shader) else {
            return;
        };
        let (ctm, clip) = (self.state.ctm, self.state.clip.as_deref());
        self.target.fill_path(path, &aa(shader), rule, ctm, clip);
    }

    fn stroke(&mut self, id: u32, style: &StrokeStyle, shader: Option<Shader<'static>>) {
        if style.thickness.is_nan() || style.thickness <= 0.0 {
            return;
        }
        let (Some(Some(path)), Some(shader)) = (self.paths.get(&id), shader) else {
            return;
        };
        let stroke = Stroke {
            width: style.thickness,
            // Non-finite → 4, finite < 1 → 1.
            miter_limit: if style.miter_limit.is_finite() {
                style.miter_limit.max(1.0)
            } else {
                4.0
            },
            line_cap: match style.cap {
                StrokeCap::Butt => LineCap::Butt,
                StrokeCap::Round => LineCap::Round,
                StrokeCap::Square => LineCap::Square,
            },
            line_join: match style.join {
                StrokeJoin::Miter => LineJoin::Miter,
                StrokeJoin::Round => LineJoin::Round,
                StrokeJoin::Bevel => LineJoin::Bevel,
            },
            dash: None,
        };
        let (ctm, clip) = (self.state.ctm, self.state.clip.as_deref());
        self.target
            .stroke_path(path, &aa(shader), &stroke, ctm, clip);
    }
}

fn aa(shader: Shader<'static>) -> Paint<'static> {
    Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }
}

fn transform(Mat2D([a, b, c, d, tx, ty]): Mat2D) -> Transform {
    Transform::from_row(a, b, c, d, tx, ty)
}

fn fill_rule(rule: vbie_draw::FillRule) -> FillRule {
    match rule {
        vbie_draw::FillRule::NonZero => FillRule::Winding,
        vbie_draw::FillRule::EvenOdd => FillRule::EvenOdd,
    }
}

/// Built up to the first verb lacking points; `None` = no drawable geometry
/// (e.g. a lone move, or bounds overflowing f32).
fn build_path(p: &vbie_draw::Path) -> Option<Path> {
    let mut pts = p.points.iter().copied();
    let mut b = PathBuilder::new();
    for verb in &p.verbs {
        match verb {
            Verb::Move => {
                let Some([x, y]) = pts.next() else { break };
                b.move_to(x, y);
            }
            Verb::Line => {
                let Some([x, y]) = pts.next() else { break };
                b.line_to(x, y);
            }
            Verb::Cubic => {
                let (Some([x1, y1]), Some([x2, y2]), Some([x, y])) =
                    (pts.next(), pts.next(), pts.next())
                else {
                    break;
                };
                b.cubic_to(x1, y1, x2, y2, x, y);
            }
            Verb::Close => b.close(),
        }
    }
    b.finish()
}

#[cfg(test)]
mod tests;
