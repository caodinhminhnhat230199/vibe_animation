//! Parsed, immutable animation file shared between instances.

use std::collections::HashMap;
use std::sync::Arc;

use vbie_draw::{FillRule, Path};
use vbie_format::{FillRuleObj, Object, parse_color, parse_json};

use crate::RuntimeError;
use crate::animation::{CubicBezier, Interpolator, KeyedProperty, Keyframe};
use crate::model::artboard::{AnimationDef, ArtboardDef};
use crate::model::shape::{FillDef, ShapeDef};

type Interp = Arc<dyn Interpolator + Send + Sync>;

pub struct File {
    pub(crate) artboards: Vec<ArtboardDef>,
}

impl File {
    pub fn from_json(bytes: &[u8]) -> Result<File, RuntimeError> {
        // The document is validated: ids are unique, references exist and have
        // the right type, so lookups below that miss are simply skipped.
        let objs = parse_json(bytes)?.objects;

        let mut artboards: Vec<ArtboardDef> = Vec::new();
        let mut board_of: HashMap<u32, usize> = HashMap::new(); // artboard id -> index
        let mut shape_of: HashMap<u32, (usize, usize)> = HashMap::new(); // shape id -> (board, shape)
        let mut fill_of: HashMap<u32, (usize, usize, usize)> = HashMap::new();
        let mut interps: HashMap<u32, Interp> = HashMap::new();

        for o in &objs {
            match o {
                Object::Artboard(a) => {
                    board_of.insert(a.id, artboards.len());
                    artboards.push(ArtboardDef {
                        name: a.name.clone(),
                        width: a.width as f32,
                        height: a.height as f32,
                        shapes: Vec::new(),
                        animations: Vec::new(),
                    });
                }
                Object::CubicInterpolator(c) => {
                    let b = CubicBezier::new(c.x1 as f32, c.y1 as f32, c.x2 as f32, c.y2 as f32);
                    interps.insert(c.id, Arc::new(b));
                }
                _ => {}
            }
        }
        for o in &objs {
            if let Object::Shape(s) = o
                && let Some(&b) = board_of.get(&s.parent_id)
            {
                shape_of.insert(s.id, (b, artboards[b].shapes.len()));
                artboards[b].shapes.push(ShapeDef {
                    base: [
                        s.x as f32,
                        s.y as f32,
                        s.rotation as f32,
                        s.scale_x as f32,
                        s.scale_y as f32,
                    ],
                    paths: Vec::new(),
                    fills: Vec::new(),
                });
            }
        }
        for o in &objs {
            match o {
                Object::Rect(r) => {
                    if let Some(&(b, s)) = shape_of.get(&r.parent_id) {
                        let board = &mut artboards[b];
                        let id = board
                            .shapes
                            .iter()
                            .map(|s| s.paths.len() as u32)
                            .sum::<u32>()
                            + 1;
                        board.shapes[s]
                            .paths
                            .push((id, Path::rect(r.width as f32, r.height as f32)));
                    }
                }
                Object::Fill(f) => {
                    if let Some(&(b, s)) = shape_of.get(&f.parent_id) {
                        let rule = match f.fill_rule {
                            Some(FillRuleObj::EvenOdd) => FillRule::EvenOdd,
                            _ => FillRule::NonZero,
                        };
                        let fills = &mut artboards[b].shapes[s].fills;
                        fill_of.insert(f.id, (b, s, fills.len()));
                        // Transparent until a SolidColor child sets the colour.
                        fills.push(FillDef { argb: 0, rule });
                    }
                }
                _ => {}
            }
        }
        for o in &objs {
            if let Object::SolidColor(c) = o
                && let Some(&(b, s, f)) = fill_of.get(&c.parent_id)
            {
                artboards[b].shapes[s].fills[f].argb = parse_color(&c.color)?;
            }
        }

        // Animations belong to the artboard of the shapes they key; an
        // animation that keys nothing goes to the first artboard.
        // Keyed properties targeting other artboards are dropped.
        let mut anim_of: HashMap<u32, usize> = HashMap::new(); // animation id -> index in `anims`
        let mut anims: Vec<(Option<usize>, AnimationDef)> = Vec::new();
        for o in &objs {
            if let Object::Animation(a) = o {
                anim_of.insert(a.id, anims.len());
                anims.push((
                    None,
                    AnimationDef {
                        duration: a.duration as f32,
                        loop_mode: a.loop_mode,
                        props: Vec::new(),
                    },
                ));
            }
        }
        let mut keyed_of: HashMap<u32, (usize, usize, usize, vbie_format::PropertyKey)> =
            HashMap::new(); // keyed id -> (anim, board, shape, key)
        let mut keyed_frames: HashMap<u32, Vec<Keyframe>> = HashMap::new();
        for o in &objs {
            match o {
                Object::KeyedProperty(k) => {
                    if let (Some(&a), Some(&(b, s))) =
                        (anim_of.get(&k.parent_id), shape_of.get(&k.object_id))
                    {
                        let owner = anims[a].0.get_or_insert(b);
                        if *owner == b {
                            keyed_of.insert(k.id, (a, b, s, k.property));
                            keyed_frames.insert(k.id, Vec::new());
                        }
                    }
                }
                Object::Keyframe(k) => {
                    if let Some(frames) = keyed_frames.get_mut(&k.parent_id) {
                        frames.push(Keyframe {
                            time: k.time as f32,
                            value: k.value as f32,
                            interp: k.interp.and_then(|i| interps.get(&i).cloned()),
                        });
                    }
                }
                _ => {}
            }
        }
        // Rebuild in file order so property order is deterministic.
        for o in &objs {
            if let Object::KeyedProperty(k) = o
                && let (Some(&(a, _, s, key)), Some(frames)) =
                    (keyed_of.get(&k.id), keyed_frames.remove(&k.id))
            {
                anims[a].1.props.push(KeyedProperty::new(s, key, frames));
            }
        }
        for (owner, def) in anims {
            if let Some(board) = artboards.get_mut(owner.unwrap_or(0)) {
                board.animations.push(def);
            }
        }

        Ok(File { artboards })
    }

    pub fn artboard_names(&self) -> Vec<&str> {
        self.artboards.iter().map(|a| a.name.as_str()).collect()
    }
}
