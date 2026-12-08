//! A playable copy of one artboard: animated values plus draw-list emission.

use std::sync::Arc;

use vbie_draw::Encoder;

use crate::animation::{AnimationPlayer, KeyValue, Target};
use crate::emit::draw_scene;
use crate::fit::{Viewport, fit_matrix};
use crate::path_cache::PathCache;
use crate::{File, RuntimeError};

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
}

impl Instance {
    /// `artboard`/`state_machine` of `None` pick the first artboard and its first animation.
    pub fn new(
        file: Arc<File>,
        artboard: Option<&str>,
        state_machine: Option<&str>,
    ) -> Result<Instance, RuntimeError> {
        if state_machine.is_some() {
            return Err(RuntimeError::NotSupported("state machine"));
        }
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
        let animation = (!board.animations.is_empty()).then_some(0);
        let player = animation
            .and_then(|i| board.animations.get(i))
            .map(|a| AnimationPlayer::new(a.duration, a.loop_mode));
        let floats = board.slots.floats.clone();
        let props = animation.map_or(&[][..], |a| &board.animations[a].props);
        let paths = PathCache::new(&board.paths, &floats, props);
        let mut inst = Instance {
            file: file.clone(),
            artboard: idx,
            animation,
            player,
            colors: board.slots.colors.clone(),
            floats,
            paths,
            images_sent: false,
        };
        inst.apply_animation();
        Ok(inst)
    }

    /// Advances the animation clock; returns true if the pose changed.
    /// A non-positive speed means no playback.
    pub fn advance(&mut self, dt: f32) -> bool {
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

    fn apply_animation(&mut self) {
        let (Some(a), Some(p)) = (self.animation, &self.player) else {
            return;
        };
        let t = p.time();
        let board = &self.file.artboards[self.artboard];
        for prop in &board.animations[a].props {
            match (prop.target, prop.sample(t)) {
                // Extreme overshoot can leave f32 range; keep the last finite value.
                (Target::Float(i), Some(KeyValue::Float(v))) if v.is_finite() => {
                    self.floats[i] = v;
                }
                (Target::Color(i), Some(KeyValue::Color(v))) => self.colors[i] = v,
                _ => {}
            }
        }
        self.paths.regenerate(&board.paths, &self.floats);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fit;
    use vbie_draw::{Command, decode};

    const FIXTURE: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/bounce.vbie.json"
    ));
    const VIEW: Viewport = Viewport {
        width: 200.0,
        height: 200.0,
        fit: Fit::Contain,
    };

    fn instance() -> Instance {
        Instance::new(Arc::new(File::from_json(FIXTURE).unwrap()), None, None).unwrap()
    }

    fn draw(i: &mut Instance, view: Viewport) -> Vec<Command> {
        let mut e = Encoder::new();
        i.draw(view, &mut e);
        decode(e.as_bytes()).unwrap()
    }

    fn defines(c: &[Command]) -> usize {
        c.iter()
            .filter(|c| matches!(c, Command::DefinePath { .. }))
            .count()
    }

    #[test]
    fn instance_is_send() {
        fn send<T: Send>() {}
        send::<Instance>();
    }

    #[test]
    fn first_draw_defines_paths_then_not() {
        let mut i = instance();
        assert_eq!(defines(&draw(&mut i, VIEW)), 1);
        assert_eq!(defines(&draw(&mut i, VIEW)), 0);
    }

    #[test]
    fn invalidate_resends_paths() {
        let mut i = instance();
        draw(&mut i, VIEW);
        i.invalidate_paths();
        assert_eq!(defines(&draw(&mut i, VIEW)), 1);
    }

    #[test]
    fn zero_view_draws_nothing() {
        let mut i = instance();
        let zero = Viewport {
            width: 0.0,
            height: 0.0,
            ..VIEW
        };
        let mut e = Encoder::new();
        i.draw(zero, &mut e);
        assert!(e.as_bytes().is_empty());
        assert_eq!(defines(&draw(&mut i, VIEW)), 1);
    }

    #[test]
    fn draw_clears_the_encoder() {
        let mut i = instance();
        let mut e = Encoder::new();
        i.draw(VIEW, &mut e);
        let first = e.as_bytes().len();
        i.draw(VIEW, &mut e);
        assert!(e.as_bytes().len() < first);
    }

    #[test]
    fn state_machine_not_supported() {
        let f = Arc::new(File::from_json(FIXTURE).unwrap());
        assert!(matches!(
            Instance::new(f, None, Some("sm")),
            Err(RuntimeError::NotSupported("state machine"))
        ));
    }

    #[test]
    fn artboard_not_found() {
        let f = Arc::new(File::from_json(FIXTURE).unwrap());
        assert!(matches!(
            Instance::new(f.clone(), Some("Nope"), None),
            Err(RuntimeError::ArtboardNotFound(n)) if n == "Nope"
        ));
        assert!(Instance::new(f, Some("Main"), None).is_ok());
    }

    #[test]
    fn no_artboard_and_bad_json() {
        let empty = br#"{"format":"vbie","version":{"major":0,"minor":1},"objects":[]}"#;
        let f = Arc::new(File::from_json(empty).unwrap());
        assert!(matches!(
            Instance::new(f, None, None),
            Err(RuntimeError::NoArtboard)
        ));
        assert!(matches!(
            File::from_json(b"nope"),
            Err(RuntimeError::Format(_))
        ));
    }

    #[test]
    fn artboard_names_lists_all() {
        assert_eq!(File::from_json(FIXTURE).unwrap().artboard_names(), ["Main"]);
    }

    #[test]
    fn advance_moves_box() {
        let mut i = instance();
        assert!(i.advance(0.5));
        let t = draw(&mut i, VIEW)
            .into_iter()
            .filter_map(|c| match c {
                Command::Transform(m) => Some(m),
                _ => None,
            })
            .nth(1)
            .unwrap();
        assert!((t.0[5] - 100.0).abs() < 1e-3);
        assert!(t.0[0].abs() < 1e-3 && (t.0[1] - 1.0).abs() < 1e-3);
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
    fn keyed_rect_width_changes_path() {
        let base = std::str::from_utf8(FIXTURE).unwrap();
        let extra = r#",
            {"type":"KeyedProperty","id":20,"parentId":6,"objectId":3,"property":"width"},
            {"type":"Keyframe","id":21,"parentId":20,"time":0,"value":1},
            {"type":"Keyframe","id":22,"parentId":20,"time":1,"value":99}
          ]
        }"#;
        let tail = base.rfind(']').unwrap();
        let json = format!("{}{extra}", base[..tail].trim_end());
        let frame = |bytes: &[u8]| {
            let mut i =
                Instance::new(Arc::new(File::from_json(bytes).unwrap()), None, None).unwrap();
            i.advance(0.5);
            vbie_draw::debug_dump(&draw(&mut i, VIEW))
        };
        let keyed = frame(json.as_bytes());
        assert!(keyed.contains("DEFINE_PATH 1 M -25.000 -25.000"), "{keyed}");
        assert_ne!(keyed, frame(FIXTURE));
    }

    #[test]
    fn artboard_size_reports_first_artboard() {
        let f = File::from_json(FIXTURE).unwrap();
        assert_eq!(f.artboard_size(0), Some((200.0, 200.0)));
        assert_eq!(f.artboard_size(1), None);
    }

    fn frame_bytes(i: &mut Instance) -> Vec<u8> {
        let mut e = Encoder::new();
        i.draw(VIEW, &mut e);
        e.as_bytes().to_vec()
    }

    #[test]
    fn speed_scales_time() {
        let base = std::str::from_utf8(FIXTURE).unwrap();
        let fast = base.replacen(
            r#""type": "Animation""#,
            r#""type": "Animation", "speed": 2"#,
            1,
        );
        assert_ne!(fast, base);
        let mut a = Instance::new(
            Arc::new(File::from_json(fast.as_bytes()).unwrap()),
            None,
            None,
        )
        .unwrap();
        a.advance(0.25);
        let mut b = instance();
        b.advance(0.5);
        assert_eq!(frame_bytes(&mut a), frame_bytes(&mut b));
    }

    #[test]
    fn non_positive_speed_means_no_playback() {
        let base = std::str::from_utf8(FIXTURE).unwrap();
        for speed in ["0", "-1"] {
            let json = base.replacen(
                r#""type": "Animation""#,
                &format!(r#""type": "Animation", "speed": {speed}"#),
                1,
            );
            let f = Arc::new(File::from_json(json.as_bytes()).unwrap());
            let mut i = Instance::new(f, None, None).unwrap();
            assert!(!i.advance(0.5));
            assert_eq!(i.player.as_ref().unwrap().time(), 0.0);
        }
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
