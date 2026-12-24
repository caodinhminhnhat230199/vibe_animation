//! Animation compound commands (Calls 5, 6): `addAnimation`, `deleteAnimation`,
//! `setKeyframe`, `deleteKeyframe`, each expanded into primitive commands, and the
//! keyframe helpers they, `keyframe_edit.rs` and the `animations` query share.

use crate::command::{Command, Key, NewObject};
use crate::compound::{Expansion, next_name};
use crate::doc::float_or_default as float;
use crate::query::{active_artboard, value_json};
use crate::resolve::{existing, prop_of};
use crate::value::parse_value;
use crate::{EditDocument, EditError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json, json};
use std::collections::HashSet;
use vbie_format::Object;
use vbie_schema::{Kind, prop_def, props, type_def, types};

/// Two keyframe times closer than this are the same time (s), far below a 60 fps frame.
pub(crate) const KEY_EPSILON: f32 = 1e-4;

/// `a` and `b` are the same keyframe time (Call 5).
pub(crate) fn same_time(a: f32, b: f32) -> bool {
    (a - b).abs() <= KEY_EPSILON
}

/// How the segment that starts at a keyframe eases.
// Linear = no `interp` reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Interpolation {
    Linear,
    Hold,
    Cubic {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Elastic {
        #[serde(default)]
        amplitude: Option<f32>,
        #[serde(default)]
        period: Option<f32>,
        #[serde(default)]
        easing: Option<String>,
    },
    Spring {
        #[serde(default)]
        mass: Option<f32>,
        #[serde(default)]
        stiffness: Option<f32>,
        #[serde(default)]
        damping: Option<f32>,
        /// Format 1.9: stretch time so the spring has settled at the segment end (no jump).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settle: Option<bool>,
    },
    /// A named cubic easing, stored as its cubic: easeIn, easeOut, easeInOut, easeInBack
    /// (anticipate), easeOutBack (overshoot), easeInOutBack.
    Preset {
        name: EasingPreset,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::enum_variant_names,
    reason = "the names are the CSS easing names agents know"
)]
pub enum EasingPreset {
    EaseIn,
    EaseOut,
    EaseInOut,
    #[serde(alias = "anticipate")]
    EaseInBack,
    #[serde(alias = "overshoot")]
    EaseOutBack,
    EaseInOutBack,
}

impl EasingPreset {
    pub fn cubic(self) -> Interpolation {
        let [x1, y1, x2, y2] = match self {
            EasingPreset::EaseIn => [0.42, 0.0, 1.0, 1.0],
            EasingPreset::EaseOut => [0.0, 0.0, 0.58, 1.0],
            EasingPreset::EaseInOut => [0.42, 0.0, 0.58, 1.0],
            EasingPreset::EaseInBack => [0.36, 0.0, 0.66, -0.56],
            EasingPreset::EaseOutBack => [0.34, 1.56, 0.64, 1.0],
            EasingPreset::EaseInOutBack => [0.68, -0.6, 0.32, 1.6],
        };
        Interpolation::Cubic { x1, y1, x2, y2 }
    }
}

/// `(type, key)` is one of the runtime's animated slots: a Float or Color property the
/// type owns, on a type `objectId` may target.
pub(crate) fn animatable(type_key: u16, key: u16) -> bool {
    let targets = prop_def(props::OBJECT_ID).map_or(&[][..], |d| d.targets);
    targets.contains(&type_key)
        && prop_def(key)
            .is_some_and(|d| matches!(d.kind, Kind::Float | Kind::Color) && d.owned_by(type_key))
}

pub(crate) fn is_keyframe(o: &Object) -> bool {
    matches!(o.type_key, types::KEYFRAME | types::KEYFRAME_COLOR)
}

pub(crate) fn is_event_key(o: &Object) -> bool {
    o.type_key == types::EVENT_KEY
}

/// The keyframe's interpolation, every parameter filled with its default.
pub(crate) fn interpolation_of(doc: &EditDocument, keyframe: &Object) -> Interpolation {
    let Some(i) = keyframe.reference(props::INTERP).and_then(|i| doc.get(i)) else {
        return Interpolation::Linear;
    };
    let f = |key| float(i, key);
    match i.type_key {
        types::HOLD_INTERPOLATOR => Interpolation::Hold,
        types::CUBIC_INTERPOLATOR => Interpolation::Cubic {
            x1: f(props::X1),
            y1: f(props::Y1),
            x2: f(props::X2),
            y2: f(props::Y2),
        },
        types::ELASTIC_INTERPOLATOR => Interpolation::Elastic {
            amplitude: Some(f(props::AMPLITUDE)),
            period: Some(f(props::PERIOD)),
            easing: value_json(i, props::EASING).as_str().map(str::to_owned),
        },
        types::SPRING_INTERPOLATOR => Interpolation::Spring {
            mass: Some(f(props::MASS)),
            stiffness: Some(f(props::STIFFNESS)),
            damping: Some(f(props::DAMPING)),
            settle: matches!(i.get(props::SETTLE), Some(vbie_format::Value::Bool(true)))
                .then_some(true),
        },
        _ => Interpolation::Linear,
    }
}

/// The Animation `id`; `notAnimation` for any other object.
pub(crate) fn animation(doc: &EditDocument, id: u32) -> Result<&Object, EditError> {
    let o = existing(doc, id)?;
    match o.type_key {
        types::ANIMATION => Ok(o),
        _ => Err(EditError::NotAnimation(id)),
    }
}

/// `time` clamped to `[0, duration]`; never panics, even on a stored non-positive duration.
pub(crate) fn clamp_time(duration: f32, time: f32) -> f32 {
    time.max(0.0).min(duration)
}

/// `time` clamped to `[0, duration]`; within `KEY_EPSILON` of either end counts as on it
/// (Call 5). Anything else, a non-finite time included, is `badCommand`.
pub(crate) fn check_time(duration: f32, time: f32) -> Result<f32, EditError> {
    match time.is_finite() && (-KEY_EPSILON..=duration + KEY_EPSILON).contains(&time) {
        true => Ok(clamp_time(duration, time)),
        false => Err(EditError::BadCommand(
            "keyframe time is outside the animation".into(),
        )),
    }
}

/// `badCommand` unless `id` is under the active artboard: the runtime drops keys that
/// resolve elsewhere, or moves the whole animation to that artboard.
fn in_active_artboard(doc: &EditDocument, id: u32) -> Result<(), EditError> {
    let board = active_artboard(doc).map(Object::id);
    match doc.ancestors(id).any(|a| Some(a.id()) == board) {
        true => Ok(()),
        false => Err(EditError::BadCommand(format!(
            "object {id} is not in the active artboard"
        ))),
    }
}

pub(crate) fn create(type_name: &str, id: u32, parent_id: Option<u32>, props: Json) -> Command {
    let props = match props {
        Json::Object(m) => m,
        _ => Map::new(),
    };
    let object = NewObject {
        type_name: Key::Name(type_name.into()),
        id: Some(id),
        parent_id,
        props,
        children: Vec::new(),
    };
    Command::Create {
        object,
        index: None,
    }
}

pub(crate) fn finite(key: &'static str, v: f32) -> Result<Json, EditError> {
    match v.is_finite() {
        true => Ok(json!(v)),
        false => Err(EditError::NonFinite { key }),
    }
}

pub(crate) fn add_animation(
    doc: &EditDocument,
    name: Option<&str>,
    duration: f32,
    loop_mode: Option<&str>,
    speed: Option<f32>,
) -> Result<Expansion, EditError> {
    let mut p = Map::new();
    p.insert("duration".into(), finite("duration", duration)?);
    if duration <= 0.0 {
        return Err(EditError::BadCommand("duration must be positive".into()));
    }
    let name = name.map_or_else(|| next_name(doc, "Animation"), str::to_owned);
    p.insert("name".into(), json!(name));
    if let Some(l) = loop_mode {
        p.insert("loop".into(), json!(l));
    }
    if let Some(s) = speed {
        p.insert("speed".into(), finite("speed", s)?);
    }
    let id = doc.next_id();
    Ok(Expansion {
        cmds: vec![create("Animation", id, None, Json::Object(p))],
        roots: vec![id],
    })
}

/// The interpolators that objects in `gone` reference and nothing else does, in order.
// ponytail: O(gone × objects) scan; index interp references if key counts reach thousands
pub(crate) fn freed_interpolators(doc: &EditDocument, gone: &HashSet<u32>) -> Vec<u32> {
    let objects = &doc.document().objects;
    let mut out = Vec::new();
    for o in objects.iter().filter(|o| gone.contains(&o.id())) {
        let Some(i) = o.reference(props::INTERP) else {
            continue;
        };
        let shared = objects
            .iter()
            .any(|k| !gone.contains(&k.id()) && k.reference(props::INTERP) == Some(i));
        if !shared && !out.contains(&i) && doc.get(i).is_some() {
            out.push(i);
        }
    }
    out
}

pub(crate) fn delete_all(ids: impl IntoIterator<Item = u32>) -> impl Iterator<Item = Command> {
    ids.into_iter().map(|id| Command::Delete { id })
}

/// The Animation; `delete` cascades its keys and their unshared interpolators.
pub(crate) fn delete_animation(doc: &EditDocument, id: u32) -> Result<Expansion, EditError> {
    animation(doc, id)?;
    Ok(Expansion {
        cmds: vec![Command::Delete { id }],
        roots: Vec::new(),
    })
}

pub(crate) fn set_keyframe(
    doc: &EditDocument,
    animation_id: u32,
    id: u32,
    key: &Key,
    time: f32,
    value: &Json,
) -> Result<Expansion, EditError> {
    let duration = float(animation(doc, animation_id)?, props::DURATION);
    let target = existing(doc, id)?;
    let def = prop_of(key)?;
    if !animatable(target.type_key, def.key) {
        let type_name = type_def(target.type_key).map_or("", |t| t.name);
        return Err(EditError::NotAnimatable {
            type_name,
            key: def.name,
        });
    }
    in_active_artboard(doc, id)?;
    // The runtime puts an animation on the artboard its keys resolve to.
    let targets = doc.children(Some(animation_id)).into_iter();
    let targets = targets.filter_map(|kp| doc.get(kp)?.reference(props::OBJECT_ID));
    if targets
        .filter(|&t| doc.get(t).is_some())
        .any(|t| in_active_artboard(doc, t).is_err())
    {
        return Err(EditError::BadCommand(format!(
            "object {animation_id} is not in the active artboard"
        )));
    }
    let time = check_time(duration, time)?;
    parse_value(def, value)?;
    let value_key = match def.kind {
        Kind::Color => "colorValue",
        _ => "value",
    };
    let keyed = doc.children(Some(animation_id)).into_iter().find(|&k| {
        doc.get(k).is_some_and(|o| {
            o.type_key == types::KEYED_PROPERTY
                && o.reference(props::OBJECT_ID) == Some(id)
                && o.get(props::PROPERTY) == Some(&vbie_format::Value::Uint(def.key.into()))
        })
    });
    let at = |k: &u32| {
        doc.get(*k)
            .is_some_and(|o| is_keyframe(o) && same_time(float(o, props::TIME), time))
    };
    if let Some(kf) = keyed.and_then(|kp| doc.children(Some(kp)).into_iter().find(at)) {
        let set = Command::Set {
            id: kf,
            key: Key::Name(value_key.into()),
            value: value.clone(),
        };
        return Ok(Expansion {
            cmds: vec![set],
            roots: vec![kf],
        });
    }
    let mut next = doc.next_id();
    let mut cmds = Vec::new();
    let kp = match keyed {
        Some(kp) => kp,
        None => {
            let p = json!({"objectId": id, "property": def.name});
            cmds.push(create("KeyedProperty", next, Some(animation_id), p));
            let kp = next;
            next = next.saturating_add(1);
            kp
        }
    };
    let type_name = match def.kind {
        Kind::Color => "KeyframeColor",
        _ => "Keyframe",
    };
    let mut p = Map::new();
    p.insert("time".into(), json!(time));
    p.insert(value_key.into(), value.clone());
    cmds.push(create(type_name, next, Some(kp), Json::Object(p)));
    Ok(Expansion {
        cmds,
        roots: vec![next],
    })
}

/// The keyframes (`delete` takes their unshared interpolators), then emptied
/// KeyedProperties.
pub(crate) fn delete_keyframe(doc: &EditDocument, ids: &[u32]) -> Result<Expansion, EditError> {
    let (mut keys, mut gone) = (Vec::new(), HashSet::new());
    for &id in ids {
        let o = existing(doc, id)?;
        if !is_keyframe(o) && !is_event_key(o) {
            return Err(EditError::NotKeyframe(id));
        }
        if gone.insert(id) {
            keys.push(id);
        }
    }
    let mut parents: Vec<u32> = Vec::new();
    for p in keys.iter().filter_map(|&k| {
        let o = doc.get(k)?;
        is_keyframe(o).then(|| o.parent_id()).flatten()
    }) {
        if doc
            .get(p)
            .is_some_and(|o| o.type_key == types::KEYED_PROPERTY)
            && !parents.contains(&p)
            && doc.children(Some(p)).iter().all(|c| gone.contains(c))
        {
            parents.push(p);
        }
    }
    let cmds = delete_all(keys).chain(delete_all(parents));
    Ok(Expansion {
        cmds: cmds.collect(),
        roots: Vec::new(),
    })
}
