//! Animate-mode routing (P2c Call 7): `keyed { animationId, time, commands }` applies its
//! commands at that pose. `Editor::apply_one` drives it: a `set` on an animatable key
//! becomes `setKeyframe`, `transform` and `setSize` read the posed preview and key every
//! float they write, and everything else applies as in Design mode.

use crate::command::{Command, Key};
use crate::doc::float_or_default;
use crate::keyframe::{animatable, animation, check_time};
use crate::preview::Preview;
use crate::resolve::{Resolved, prop_of};
use crate::{EditDocument, EditError};
use serde_json::json;
use vbie_format::{Object, Value};
use vbie_runtime::Instance;
use vbie_runtime::animation::KeyValue;
use vbie_schema::props;

/// Where the commands of a `keyed` write their keys. The pose is resolved from
/// `animation` at each use, as earlier commands of the batch may renumber animations.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeyAt {
    pub animation: u32,
    pub time: f32,
}

/// Checks the animation as a pose does (`unknownId`, `notAnimation` for anything but an
/// animation of the active artboard) and the time (`badCommand`, clamped within
/// `KEY_EPSILON` of either end).
pub(crate) fn key_at(
    doc: &EditDocument,
    preview: &mut Preview,
    id: u32,
    time: f32,
) -> Result<KeyAt, EditError> {
    preview.pose(doc, Some(id), time)?;
    let duration = float_or_default(animation(doc, id)?, props::DURATION);
    let time = check_time(duration, time)?;
    Ok(KeyAt {
        animation: id,
        time,
    })
}

pub(crate) fn nested() -> EditError {
    EditError::BadCommand("keyed commands cannot nest".into())
}

/// The `setKeyframe` a `set` on an animatable key becomes; `None` for any other command
/// (an unknown id or key then fails in `resolve`, as in Design mode).
pub(crate) fn routed(doc: &EditDocument, cmd: &Command, at: KeyAt) -> Option<Command> {
    let Command::Set { id, key, value } = cmd else {
        return None;
    };
    let def = prop_of(key).ok()?;
    animatable(doc.get(*id)?.type_key, def.key).then(|| Command::SetKeyframe {
        animation_id: at.animation,
        id: *id,
        key: key.clone(),
        time: at.time,
        value: value.clone(),
        interpolation: None,
    })
}

/// The `setKeyframe`s for the float `Put`s that `transform::expand` returns.
pub(crate) fn keys(at: KeyAt, puts: Vec<Resolved>) -> Vec<Command> {
    let float = |r| match r {
        Resolved::Put {
            id,
            key,
            value: Some(Value::Float(v)),
        } => Some((id, key, v)),
        _ => None, // `transform` writes only floats
    };
    let key = |(id, key, v)| Command::SetKeyframe {
        animation_id: at.animation,
        id,
        key: Key::Number(key),
        time: at.time,
        value: json!(v),
        interpolation: None,
    };
    puts.into_iter().filter_map(float).map(key).collect()
}

/// `o`'s float `key` at the pose of `inst`, else its stored value (the `Base` of
/// `transform` and `setSize`).
pub(crate) fn posed(inst: Option<&Instance>, o: &Object, key: u16) -> f32 {
    match inst.and_then(|i| i.value(o.id(), key)) {
        Some(KeyValue::Float(v)) => v,
        _ => float_or_default(o, key),
    }
}
