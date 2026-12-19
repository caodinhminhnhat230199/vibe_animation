//! Animations: keyed properties resolve to the slots of the artboard they key.

use std::collections::HashMap;
use std::sync::Arc;

use vbie_format::Object;
use vbie_schema::{Easing, LoopMode, props, types};

use crate::animation::{
    CubicBezier, Elastic, Hold, Interpolator, KeyValue, KeyedProperty, Keyframe, Spring,
};
use crate::model::artboard::{AnimationDef, ArtboardDef};

pub(super) type Interp = Arc<dyn Interpolator + Send + Sync>;

pub(super) fn interpolators(objs: &[Object]) -> HashMap<u32, Interp> {
    let mut out: HashMap<u32, Interp> = HashMap::new();
    for o in objs {
        let f = |k| o.float(k);
        let i: Interp = match o.type_key {
            types::CUBIC_INTERPOLATOR => Arc::new(CubicBezier::new(
                f(props::X1),
                f(props::Y1),
                f(props::X2),
                f(props::Y2),
            )),
            types::HOLD_INTERPOLATOR => Arc::new(Hold),
            types::ELASTIC_INTERPOLATOR => {
                let easing = Easing::from_u32(o.uint(props::EASING)).unwrap_or(Easing::EaseOut);
                Arc::new(Elastic::new(f(props::AMPLITUDE), f(props::PERIOD), easing))
            }
            types::SPRING_INTERPOLATOR => {
                let spring = Spring::new(f(props::MASS), f(props::STIFFNESS), f(props::DAMPING));
                let settle = matches!(o.get(props::SETTLE), Some(vbie_format::Value::Bool(true)));
                Arc::new(if settle { spring.settling() } else { spring })
            }
            _ => continue,
        };
        out.insert(o.id(), i);
    }
    out
}

/// Adds every Animation to the artboard whose slots it keys; one that keys
/// nothing goes to the first artboard. Keyed properties that resolve to no
/// slot, or to another artboard than the first one resolved, are dropped.
pub(crate) fn add_animations(
    objs: &[Object],
    boards: &mut [ArtboardDef],
    events: &HashMap<u32, usize>,
    interps: &HashMap<u32, Interp>,
) {
    let mut anim_of: HashMap<u32, usize> = HashMap::new(); // animation id -> index in `anims`
    let mut anims: Vec<(Option<usize>, AnimationDef)> = Vec::new();
    for o in objs.iter().filter(|o| o.type_key == types::ANIMATION) {
        anim_of.insert(o.id(), anims.len());
        anims.push((
            None,
            AnimationDef {
                id: o.id(),
                duration: o.float(props::DURATION),
                loop_mode: LoopMode::from_u32(o.uint(props::LOOP)).unwrap_or(LoopMode::OneShot),
                speed: o.float(props::SPEED),
                props: Vec::new(),
                event_times: Vec::new(),
                events: Vec::new(),
            },
        ));
    }
    // object id -> artboard; ids are unique, so each id has one board.
    let board_of: HashMap<u32, usize> = boards
        .iter()
        .enumerate()
        .flat_map(|(b, board)| board.slots.object_ids().map(move |id| (id, b)))
        .collect();
    // keyed id -> (animation, target); keyframes may precede their KeyedProperty.
    let mut keyed = HashMap::new();
    for o in objs.iter().filter(|o| o.type_key == types::KEYED_PROPERTY) {
        let (Some(&a), Some(id)) = (
            o.parent_id().and_then(|p| anim_of.get(&p)),
            o.reference(props::OBJECT_ID),
        ) else {
            continue;
        };
        let key = o.uint(props::PROPERTY);
        let Some((b, target)) = board_of
            .get(&id)
            .and_then(|&b| Some((b, boards[b].slots.target(id, key)?)))
        else {
            continue;
        };
        if *anims[a].0.get_or_insert(b) == b {
            keyed.insert(o.id(), (a, target, Vec::new()));
        }
    }
    for o in objs {
        let value = match o.type_key {
            types::KEYFRAME => KeyValue::Float(o.float(props::VALUE)),
            types::KEYFRAME_COLOR => KeyValue::Color(o.color(props::COLOR_VALUE)),
            _ => continue,
        };
        if let Some((_, _, frames)) = o.parent_id().and_then(|p| keyed.get_mut(&p)) {
            frames.push(Keyframe {
                time: o.float(props::TIME),
                value,
                interp: o
                    .reference(props::INTERP)
                    .and_then(|i| interps.get(&i).cloned()),
            });
        }
    }
    // File order, so property order is deterministic. Wrong-kind keyframes are dropped.
    for o in objs.iter().filter(|o| o.type_key == types::KEYED_PROPERTY) {
        if let Some((a, target, frames)) = keyed.remove(&o.id()) {
            anims[a].1.props.push(KeyedProperty::new(target, frames));
        }
    }
    let mut keys: Vec<Vec<(f32, usize)>> = vec![Vec::new(); anims.len()];
    for o in objs.iter().filter(|o| o.type_key == types::EVENT_KEY) {
        let a = o.parent_id().and_then(|p| anim_of.get(&p));
        let e = o.reference(props::EVENT_ID).and_then(|e| events.get(&e));
        if let (Some(&a), Some(&e)) = (a, e) {
            // `+ 0.0` turns -0 into +0, so the two tie under `total_cmp`.
            keys[a].push((o.float(props::TIME) + 0.0, e));
        }
    }
    for ((owner, mut def), mut keys) in anims.into_iter().zip(keys) {
        keys.sort_by(|x, y| x.0.total_cmp(&y.0));
        (def.event_times, def.events) = keys.into_iter().unzip();
        if let Some(board) = boards.get_mut(owner.unwrap_or(0)) {
            board.animations.push(def);
        }
    }
}
