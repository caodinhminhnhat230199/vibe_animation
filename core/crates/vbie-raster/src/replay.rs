//! Replay state and per-command semantics (ADR-0004 replay rules, tiny-skia
//! column of the P1c replay table).

use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Shader, Stroke, Transform,
};
use vbie_draw::{Command, Mat2D, StrokeCap, StrokeJoin, StrokeStyle, Verb};

use crate::paint;

/// What SAVE pushes and RESTORE brings back. Task 6 adds the layer data
/// (LAYER_BEGIN pushes onto the same stack).
#[derive(Clone)]
struct State {
    ctm: Transform,
    /// Shared until a CLIP_PATH changes it, so SAVE never copies a mask.
    clip: Option<Rc<Mask>>,
}

struct Replay {
    target: Pixmap,
    state: State,
    stack: Vec<State>,
    paths: HashMap<u32, Path>,
}

pub(crate) fn replay(commands: &[Command], target: Pixmap) -> Pixmap {
    let mut r = Replay {
        target,
        state: State {
            ctm: Transform::identity(),
            clip: None,
        },
        stack: Vec::new(),
        paths: HashMap::new(),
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
                match build_path(path) {
                    Some(p) => self.paths.insert(*id, p),
                    None => self.paths.remove(id),
                };
            }
            Command::FreePath { id } => {
                self.paths.remove(id);
            }
            Command::Save => self.stack.push(self.state.clone()),
            Command::Restore => self.restore(),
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
                *rule,
                Some(Shader::SolidColor(paint::color(*argb))),
            ),
            Command::FillLinear {
                path_id,
                rule,
                start,
                end,
                stops,
            } => self.fill(*path_id, *rule, paint::linear(*start, *end, stops)),
            Command::FillRadial {
                path_id,
                rule,
                center,
                radius,
                stops,
            } => self.fill(*path_id, *rule, paint::radial(*center, *radius, stops)),
            Command::Stroke {
                path_id,
                style,
                paint,
            } => self.stroke(*path_id, style, paint::shader(paint)),
            // Layers and images: Task 6.
            Command::LayerBegin { .. }
            | Command::LayerEnd
            | Command::DefineImage { .. }
            | Command::Image { .. } => {}
        }
    }

    /// Pops the top entry; an empty stack is a no-op.
    fn restore(&mut self) {
        if let Some(s) = self.stack.pop() {
            self.state = s;
        }
    }

    /// Anti-aliased, intersected with the current clip.
    fn clip(&mut self, id: u32, rule: FillRule, m: Mat2D) {
        let Some(path) = self.paths.get(&id) else {
            return;
        };
        let ts = self.state.ctm.pre_concat(transform(m));
        match &mut self.state.clip {
            Some(mask) => Rc::make_mut(mask).intersect_path(path, rule, true, ts),
            None => {
                let Some(mut mask) = Mask::new(self.target.width(), self.target.height()) else {
                    return;
                };
                mask.fill_path(path, rule, true, ts);
                self.state.clip = Some(Rc::new(mask));
            }
        }
    }

    fn fill(&mut self, id: u32, rule: vbie_draw::FillRule, shader: Option<Shader<'static>>) {
        let (Some(path), Some(shader)) = (self.paths.get(&id), shader) else {
            return;
        };
        let (ctm, clip) = (self.state.ctm, self.state.clip.as_deref());
        self.target
            .fill_path(path, &aa(shader), fill_rule(rule), ctm, clip);
    }

    fn stroke(&mut self, id: u32, style: &StrokeStyle, shader: Option<Shader<'static>>) {
        if style.thickness.is_nan() || style.thickness <= 0.0 {
            return;
        }
        let (Some(path), Some(shader)) = (self.paths.get(&id), shader) else {
            return;
        };
        let stroke = Stroke {
            width: style.thickness,
            miter_limit: if style.miter_limit.is_nan() {
                4.0
            } else {
                style.miter_limit.max(1.0)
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

/// Built up to the first verb lacking points; `None` (no drawable geometry)
/// makes the id unknown.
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
