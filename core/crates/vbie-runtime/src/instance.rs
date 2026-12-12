//! A playable copy of one artboard: animated values plus draw-list emission.

use std::borrow::Cow;
use std::sync::Arc;

use vbie_draw::{Encoder, FillRule, Mat2D, Path};

use crate::animation::{AnimationPlayer, KeyValue, Target, apply};
use crate::emit::draw_scene;
use crate::fit::{Viewport, fit_matrix};
use crate::model::paint::PaintKind;
use crate::model::scene::{NodeKind, world_transforms};
use crate::path_cache::PathCache;
use crate::state_machine::{InputInfo, InputValue, StateMachineRun, check_budgets};
use crate::{File, RuntimeError};

/// One Group, Shape or Image of the artboard, as the editor sees it.
pub struct NodeView<'a> {
    pub id: u32,
    /// Artboard space, fit excluded; always finite.
    pub world: Mat2D,
    /// Shape: base path (`None` when empty); Image: its centered rect; Group: `None`.
    pub geometry: Option<Cow<'a, Path>>,
    /// Rule of the Shape's first Fill.
    pub fill: Option<FillRule>,
    /// Largest positive finite Stroke thickness, else 0.
    pub stroke: f32,
}

pub struct Instance {
    file: Arc<File>,
    artboard: usize,
    animation: Option<usize>,
    player: Option<AnimationPlayer>,
    /// Animated copies of the artboard's float and color slots.
    floats: Vec<f32>,
    colors: Vec<u32>,
    paths: PathCache,
    images_sent: bool,
    sm: Option<StateMachineRun>,
}

impl Instance {
    /// `artboard` of `None` picks the first artboard. `state_machine` of
    /// `None` plays the artboard's first animation; a name picks a state
    /// machine of that artboard (within budget), which plays instead.
    pub fn new(
        file: Arc<File>,
        artboard: Option<&str>,
        state_machine: Option<&str>,
    ) -> Result<Instance, RuntimeError> {
        let boards = &file.artboards;
        let idx = match artboard {
            None if boards.is_empty() => return Err(RuntimeError::NoArtboard),
            None => 0,
            Some(n) => boards
                .iter()
                .position(|a| a.name == n)
                .ok_or_else(|| RuntimeError::ArtboardNotFound(n.to_owned()))?,
        };
        let board = &boards[idx];
        let sm = match state_machine {
            None => None,
            Some(n) => {
                let (i, def) = (board.state_machines.iter().enumerate())
                    .find(|(_, s)| s.name == n)
                    .ok_or_else(|| RuntimeError::StateMachineNotFound(n.to_owned()))?;
                check_budgets(def)?;
                Some(StateMachineRun::new(i, def, board))
            }
        };
        let animation = (sm.is_none() && !board.animations.is_empty()).then_some(0);
        let player = animation
            .and_then(|i| board.animations.get(i))
            .map(|a| AnimationPlayer::new(a.duration, a.loop_mode));
        let floats = board.slots.floats.clone();
        let paths = match animation {
            // Any animation of the artboard may pose a state machine (Call 6).
            _ if sm.is_some() => PathCache::new(
                &board.paths,
                &floats,
                board.animations.iter().flat_map(|a| &a.props),
            ),
            Some(a) => PathCache::new(&board.paths, &floats, &board.animations[a].props),
            None => PathCache::new(&board.paths, &floats, &[]),
        };
        let mut inst = Instance {
            file: file.clone(),
            artboard: idx,
            animation,
            player,
            colors: board.slots.colors.clone(),
            floats,
            paths,
            images_sent: false,
            sm,
        };
        inst.apply_animation();
        if inst.sm.is_some() {
            // The first draw shows the initial state (Call 3).
            inst.advance(0.0);
        }
        Ok(inst)
    }

    /// Advances the animation clock, or steps the state machine; returns true
    /// if the pose changed. A non-positive speed means no playback.
    pub fn advance(&mut self, dt: f32) -> bool {
        if let Some(sm) = &mut self.sm {
            let board = &self.file.artboards[self.artboard];
            let def = &board.state_machines[sm.def];
            let changed = sm.advance(def, board, dt, &mut self.floats, &mut self.colors);
            if changed {
                self.paths.regenerate(&board.paths, &self.floats);
            }
            return changed;
        }
        let speed = self.animation.map_or(1.0, |a| {
            self.file.artboards[self.artboard].animations[a].speed
        });
        let changed = self.player.as_mut().is_some_and(|p| p.advance(dt * speed));
        if changed {
            self.apply_animation();
        }
        changed
    }

    /// Replaces the contents of `out` with this frame's draw list. A view or
    /// artboard that cannot be fitted yields an empty list and leaves the path
    /// and image state as it was.
    pub fn draw(&mut self, view: Viewport, out: &mut Encoder) {
        out.clear();
        let board = &self.file.artboards[self.artboard];
        let Some(fit) = fit_matrix(board.width, board.height, view) else {
            return;
        };
        self.paths.emit(&board.paths, out);
        if !self.images_sent {
            for &id in &board.images {
                if let Some((mime, bytes)) = self.file.assets.get(id as usize - 1) {
                    out.define_image(id, *mime, bytes);
                }
            }
            self.images_sent = true;
        }
        draw_scene(
            board,
            fit,
            &self.floats,
            &self.colors,
            self.paths.paths(),
            out,
        );
    }

    /// Forces the next `draw` to resend every `DEFINE_PATH` (current geometry)
    /// and `DEFINE_IMAGE`.
    pub fn invalidate_paths(&mut self) {
        self.paths.invalidate();
        self.images_sent = false;
    }

    /// Poses the artboard at `time` (clamped to the animation, NaN = 0) of
    /// `animation`, or at the base values for `None`. `false`, with nothing
    /// changed, when the index is out of range. Within the current animation
    /// the next `draw` sends only the paths that changed (`UPDATE_PATH`);
    /// another animation rebuilds the path cache, so it resends every
    /// `DEFINE_PATH`. Images are never resent.
    pub fn seek(&mut self, animation: Option<usize>, time: f32) -> bool {
        let board = &self.file.artboards[self.artboard];
        if animation.is_some_and(|a| a >= board.animations.len()) {
            return false;
        }
        self.floats.clone_from(&board.slots.floats);
        self.colors.clone_from(&board.slots.colors);
        self.player = animation.map(|a| {
            let d = &board.animations[a];
            let mut p = AnimationPlayer::new(d.duration, d.loop_mode);
            p.seek(time);
            p
        });
        if animation != self.animation {
            let props = animation.map_or(&[][..], |a| &board.animations[a].props);
            self.paths = PathCache::new(&board.paths, &self.floats, props);
            self.animation = animation;
        }
        self.apply_animation();
        true
    }

    /// The posed value of property `key` of object `id`, when the model reads
    /// it (a float or color slot); `None` otherwise.
    pub fn value(&self, id: u32, key: u16) -> Option<KeyValue> {
        let slots = &self.file.artboards[self.artboard].slots;
        Some(match slots.target(id, u32::from(key))? {
            Target::Float(i) => KeyValue::Float(self.floats[i]),
            Target::Color(i) => KeyValue::Color(self.colors[i]),
        })
    }

    /// Group, Shape and Image nodes in draw order (depth-first, file order).
    /// Nodes with a non-finite world matrix are skipped.
    pub fn nodes(&self) -> Vec<NodeView<'_>> {
        let board = &self.file.artboards[self.artboard];
        let worlds = world_transforms(board, &self.floats);
        let mut out = Vec::new();
        let mut stack: Vec<usize> = board.roots.iter().rev().copied().collect();
        while let Some(i) = stack.pop() {
            let n = &board.nodes[i];
            stack.extend(n.children.iter().rev());
            let world = worlds[i];
            if !world.0.iter().all(|v| v.is_finite()) {
                continue;
            }
            let (mut geometry, mut fill, mut stroke) = (None, None, 0.0_f32);
            match &n.kind {
                NodeKind::Group => {}
                NodeKind::Shape(s) => {
                    let p = &self.paths.paths()[s.path];
                    geometry = (!p.verbs.is_empty()).then_some(Cow::Borrowed(p));
                    for paint in &s.paints {
                        match paint.kind {
                            PaintKind::Fill(rule) => {
                                fill = fill.or(Some(rule));
                            }
                            PaintKind::Stroke { thickness, .. } => {
                                let t = self.floats[thickness];
                                if t.is_finite() && t > stroke {
                                    stroke = t;
                                }
                            }
                        }
                    }
                }
                NodeKind::Image { width, height, .. } => {
                    let (w, h) = (self.floats[*width], self.floats[*height]);
                    if w.is_finite() && h.is_finite() {
                        geometry = Some(Cow::Owned(Path::rect(w, h)));
                    }
                }
            }
            out.push(NodeView {
                id: n.id,
                world,
                geometry,
                fill,
                stroke,
            });
        }
        out
    }

    /// Sets bool input `name` (Call 4). `false`, with nothing changed, for an
    /// unknown name, another kind of input, or no state machine.
    pub fn set_bool(&mut self, name: &str, value: bool) -> bool {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_mut()).is_some_and(|r| r.set_bool(&defs[r.def], name, value))
    }

    /// Sets number input `name`; also `false` for a non-finite `value`.
    pub fn set_number(&mut self, name: &str, value: f32) -> bool {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_mut()).is_some_and(|r| r.set_number(&defs[r.def], name, value))
    }

    /// Fires trigger input `name` for the next advance.
    pub fn fire_trigger(&mut self, name: &str) -> bool {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_mut()).is_some_and(|r| r.fire_trigger(&defs[r.def], name))
    }

    pub fn get_bool(&self, name: &str) -> Option<bool> {
        match self.input(name)? {
            InputValue::Bool(v) => Some(v),
            _ => None,
        }
    }

    pub fn get_number(&self, name: &str) -> Option<f32> {
        match self.input(name)? {
            InputValue::Number(v) => Some(v),
            _ => None,
        }
    }

    /// The state machine's inputs in file order; empty without one.
    pub fn inputs(&self) -> Vec<InputInfo> {
        let defs = &self.file.artboards[self.artboard].state_machines;
        (self.sm.as_ref()).map_or_else(Vec::new, |r| r.inputs(&defs[r.def]))
    }

    fn input(&self, name: &str) -> Option<InputValue> {
        let r = self.sm.as_ref()?;
        r.get(
            &self.file.artboards[self.artboard].state_machines[r.def],
            name,
        )
    }

    fn apply_animation(&mut self) {
        let (Some(a), Some(p)) = (self.animation, &self.player) else {
            return;
        };
        let board = &self.file.artboards[self.artboard];
        let (floats, colors) = (&mut self.floats, &mut self.colors);
        apply(&board.animations[a].props, p.time(), floats, colors);
        self.paths.regenerate(&board.paths, &self.floats);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fit;
    use vbie_draw::{Command, decode};

    const VIEW: Viewport = Viewport {
        width: 200.0,
        height: 200.0,
        fit: Fit::Contain,
    };

    fn draw(i: &mut Instance, view: Viewport) -> Vec<Command> {
        let mut e = Encoder::new();
        i.draw(view, &mut e);
        decode(e.as_bytes()).unwrap()
    }

    #[test]
    fn instance_is_send() {
        fn send<T: Send>() {}
        send::<Instance>();
    }

    #[test]
    fn no_animation_never_advances() {
        let json = br##"{"format":"vbie","version":{"major":0,"minor":1},"objects":[
            {"type":"Artboard","id":1,"name":"A","width":10,"height":10},
            {"type":"Shape","id":2,"parentId":1,"name":"S","x":1,"y":2},
            {"type":"Rect","id":3,"parentId":2,"width":4,"height":4},
            {"type":"Fill","id":4,"parentId":2,"fillRule":"evenodd"},
            {"type":"SolidColor","id":5,"parentId":4,"color":"#80112233"}]}"##;
        let mut i = Instance::new(Arc::new(File::from_json(json).unwrap()), None, None).unwrap();
        assert!(!i.advance(1.0));
        let c = draw(&mut i, VIEW);
        assert!(c.iter().any(|c| matches!(
            c,
            Command::FillSolid {
                argb: 0x8011_2233,
                rule: vbie_draw::FillRule::EvenOdd,
                ..
            }
        )));
    }

    #[test]
    fn keyframes_before_their_keyed_property_still_apply() {
        let json = br##"{"format":"vbie","version":{"major":0,"minor":1},"objects":[
            {"type":"Artboard","id":1,"name":"A","width":10,"height":10},
            {"type":"Shape","id":2,"parentId":1,"name":"S","x":0,"y":0},
            {"type":"Rect","id":3,"parentId":2,"width":4,"height":4},
            {"type":"Fill","id":4,"parentId":2},
            {"type":"Keyframe","id":9,"parentId":8,"time":0,"value":0},
            {"type":"Keyframe","id":10,"parentId":8,"time":1,"value":100},
            {"type":"KeyedProperty","id":8,"parentId":6,"objectId":2,"property":"x"},
            {"type":"Animation","id":6,"name":"Move","duration":1.0,"loop":"oneShot"}]}"##;
        let mut i = Instance::new(Arc::new(File::from_json(json).unwrap()), None, None).unwrap();
        i.advance(0.5);
        let m = draw(&mut i, VIEW)
            .into_iter()
            .filter_map(|c| match c {
                Command::Transform(m) => Some(m),
                _ => None,
            })
            .nth(1)
            .unwrap();
        assert!((m.0[4] - 50.0).abs() < 1e-3);
    }

    #[test]
    fn interpolator_types_load() {
        let x_at_half = |interp: &str| {
            let json = format!(
                r##"{{"format":"vbie","version":{{"major":0,"minor":1}},"objects":[
                {{"type":"Artboard","id":1,"name":"A","width":10,"height":10}},
                {{"type":"Shape","id":2,"parentId":1,"name":"S","x":0,"y":0}},
                {{"type":"Animation","id":6,"name":"Move","duration":1.0,"loop":"oneShot"}},
                {{"type":"KeyedProperty","id":8,"parentId":6,"objectId":2,"property":"x"}},
                {{"type":"{interp}","id":20}},
                {{"type":"Keyframe","id":9,"parentId":8,"time":0,"value":0,"interp":20}},
                {{"type":"Keyframe","id":10,"parentId":8,"time":1,"value":100}}]}}"##
            );
            let mut i = Instance::new(
                Arc::new(File::from_json(json.as_bytes()).unwrap()),
                None,
                None,
            )
            .unwrap();
            i.advance(0.5);
            i.floats[0]
        };
        assert!((x_at_half("ElasticInterpolator") - 101.5625).abs() < 1e-3);
        assert!((x_at_half("SpringInterpolator") - 107.4591).abs() < 1e-3);
        assert_eq!(x_at_half("HoldInterpolator"), 0.0);
    }
}
