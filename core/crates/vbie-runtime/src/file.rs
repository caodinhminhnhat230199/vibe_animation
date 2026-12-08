//! Parsed, immutable animation file shared between instances.

use std::collections::HashMap;
use std::sync::Arc;

use vbie_draw::{FillRule, Path};
use vbie_schema::{Easing, FillRule as SchemaFillRule, LoopMode, props, types};

use crate::RuntimeError;
use crate::animation::{
    CubicBezier, Elastic, Hold, Interpolator, KeyValue, KeyedProperty, Keyframe, Spring, Target,
};
use crate::model::artboard::{AnimationDef, ArtboardDef};
use crate::model::shape::{FillDef, ShapeDef};

/// Animatable shape properties, in `ShapeDef::base` / `Target::Float` slot order.
const SLOTS: [u16; 5] = [
    props::X,
    props::Y,
    props::ROTATION,
    props::SCALE_X,
    props::SCALE_Y,
];

type Interp = Arc<dyn Interpolator + Send + Sync>;

pub struct File {
    pub(crate) artboards: Vec<ArtboardDef>,
}

impl File {
    /// Alias of [`File::from_bytes`].
    pub fn from_json(bytes: &[u8]) -> Result<File, RuntimeError> {
        Self::from_bytes(bytes)
    }

    /// Parses `.vbie` binary or `.vbie.json` bytes (auto-detected).
    pub fn from_bytes(bytes: &[u8]) -> Result<File, RuntimeError> {
        // The document is validated: ids are unique, references exist and have
        // the right type, so lookups below that miss are simply skipped.
        let objs = vbie_format::from_bytes(bytes)?.0.objects;

        let mut artboards: Vec<ArtboardDef> = Vec::new();
        let mut board_of: HashMap<u32, usize> = HashMap::new(); // artboard id -> index
        let mut shape_of: HashMap<u32, (usize, usize)> = HashMap::new(); // shape id -> (board, shape)
        let mut fill_of: HashMap<u32, (usize, usize, usize)> = HashMap::new();
        let mut interps: HashMap<u32, Interp> = HashMap::new();

        for o in &objs {
            match o.type_key {
                types::ARTBOARD => {
                    board_of.insert(o.id(), artboards.len());
                    artboards.push(ArtboardDef {
                        name: o.string(props::NAME).to_owned(),
                        width: o.float(props::WIDTH),
                        height: o.float(props::HEIGHT),
                        shapes: Vec::new(),
                        animations: Vec::new(),
                    });
                }
                types::CUBIC_INTERPOLATOR => {
                    let b = CubicBezier::new(
                        o.float(props::X1),
                        o.float(props::Y1),
                        o.float(props::X2),
                        o.float(props::Y2),
                    );
                    interps.insert(o.id(), Arc::new(b));
                }
                types::HOLD_INTERPOLATOR => {
                    interps.insert(o.id(), Arc::new(Hold));
                }
                types::ELASTIC_INTERPOLATOR => {
                    let easing = Easing::from_u32(o.uint(props::EASING)).unwrap_or(Easing::EaseOut);
                    let e = Elastic::new(o.float(props::AMPLITUDE), o.float(props::PERIOD), easing);
                    interps.insert(o.id(), Arc::new(e));
                }
                types::SPRING_INTERPOLATOR => {
                    let sp = Spring::new(
                        o.float(props::MASS),
                        o.float(props::STIFFNESS),
                        o.float(props::DAMPING),
                    );
                    interps.insert(o.id(), Arc::new(sp));
                }
                _ => {}
            }
        }
        for o in &objs {
            if o.type_key == types::SHAPE
                && let Some(&b) = o.parent_id().and_then(|p| board_of.get(&p))
            {
                shape_of.insert(o.id(), (b, artboards[b].shapes.len()));
                artboards[b].shapes.push(ShapeDef {
                    base: SLOTS.map(|k| o.float(k)),
                    paths: Vec::new(),
                    fills: Vec::new(),
                });
            }
        }
        let mut next_path_id = vec![1u32; artboards.len()]; // per artboard
        for o in &objs {
            let shape = o.parent_id().and_then(|p| shape_of.get(&p));
            match o.type_key {
                types::RECT => {
                    if let Some(&(b, s)) = shape {
                        let id = next_path_id[b];
                        next_path_id[b] += 1;
                        artboards[b].shapes[s].paths.push((
                            id,
                            Path::rect(o.float(props::WIDTH), o.float(props::HEIGHT)),
                        ));
                    }
                }
                types::FILL => {
                    if let Some(&(b, s)) = shape {
                        let rule = match SchemaFillRule::from_u32(o.uint(props::FILL_RULE)) {
                            Some(SchemaFillRule::Evenodd) => FillRule::EvenOdd,
                            _ => FillRule::NonZero,
                        };
                        let fills = &mut artboards[b].shapes[s].fills;
                        fill_of.insert(o.id(), (b, s, fills.len()));
                        // Transparent until a SolidColor child sets the colour.
                        fills.push(FillDef { argb: 0, rule });
                    }
                }
                _ => {}
            }
        }
        for o in &objs {
            if o.type_key == types::SOLID_COLOR
                && let Some(&(b, s, f)) = o.parent_id().and_then(|p| fill_of.get(&p))
            {
                artboards[b].shapes[s].fills[f].argb = o.color(props::COLOR);
            }
        }

        // Animations belong to the artboard of the shapes they key; an
        // animation that keys nothing goes to the first artboard.
        // Keyed properties targeting other artboards are dropped.
        let mut anim_of: HashMap<u32, usize> = HashMap::new(); // animation id -> index in `anims`
        let mut anims: Vec<(Option<usize>, AnimationDef)> = Vec::new();
        for o in &objs {
            if o.type_key == types::ANIMATION {
                anim_of.insert(o.id(), anims.len());
                anims.push((
                    None,
                    AnimationDef {
                        duration: o.float(props::DURATION),
                        loop_mode: LoopMode::from_u32(o.uint(props::LOOP))
                            .unwrap_or(LoopMode::OneShot),
                        speed: o.float(props::SPEED),
                        props: Vec::new(),
                    },
                ));
            }
        }
        let mut keyed_of: HashMap<u32, (usize, usize, usize, usize)> = HashMap::new(); // keyed id -> (anim, board, shape, slot)
        let mut keyed_frames: HashMap<u32, Vec<Keyframe>> = HashMap::new();
        // Two passes: keyframes may precede their KeyedProperty in the file.
        for o in &objs {
            if o.type_key == types::KEYED_PROPERTY
                && let Some(slot) = SLOTS
                    .iter()
                    .position(|&k| u32::from(k) == o.uint(props::PROPERTY))
                && let (Some(&a), Some(&(b, s))) = (
                    o.parent_id().and_then(|p| anim_of.get(&p)),
                    o.reference(props::OBJECT_ID).and_then(|t| shape_of.get(&t)),
                )
            {
                let owner = anims[a].0.get_or_insert(b);
                if *owner == b {
                    keyed_of.insert(o.id(), (a, b, s, slot));
                    keyed_frames.insert(o.id(), Vec::new());
                }
            }
        }
        for o in &objs {
            if o.type_key == types::KEYFRAME
                && let Some(frames) = o.parent_id().and_then(|p| keyed_frames.get_mut(&p))
            {
                frames.push(Keyframe {
                    time: o.float(props::TIME),
                    value: KeyValue::Float(o.float(props::VALUE)),
                    interp: o
                        .reference(props::INTERP)
                        .and_then(|i| interps.get(&i).cloned()),
                });
            }
        }
        // Rebuild in file order so property order is deterministic.
        for o in &objs {
            if o.type_key == types::KEYED_PROPERTY
                && let (Some(&(a, _, s, slot)), Some(frames)) =
                    (keyed_of.get(&o.id()), keyed_frames.remove(&o.id()))
            {
                anims[a].1.props.push(KeyedProperty::new(
                    Target::Float(s * SLOTS.len() + slot),
                    frames,
                ));
            }
        }
        for (owner, def) in anims {
            if let Some(board) = artboards.get_mut(owner.unwrap_or(0)) {
                board.animations.push(def);
            }
        }

        Ok(File { artboards })
    }

    pub fn artboard_size(&self, index: usize) -> Option<(f32, f32)> {
        self.artboards.get(index).map(|a| (a.width, a.height))
    }

    pub fn artboard_names(&self) -> Vec<&str> {
        self.artboards.iter().map(|a| a.name.as_str()).collect()
    }
}
