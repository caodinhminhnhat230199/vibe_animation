//! `moveKeyframe` and `setInterpolation` (P2c Call 6), expanded into primitive commands.
//! Replaced keys and orphaned interpolators go as in `deleteKeyframe`.

use crate::command::{Command, CopiedKeyframe, Key};
use crate::compound::Expansion;
use crate::doc::float_or_default as float;
use crate::keyframe::{
    Interpolation, check_time, clamp_time, create, delete_all, delete_keyframe, finite,
    freed_interpolators, interpolation_of, is_event_key, is_keyframe, same_time,
};
use crate::query::value_json;
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use vbie_format::Object;
use vbie_schema::{prop_def, props, types};

/// `ids` without repeats, in order; `notKeyframe` for any object not matching `ok`.
fn checked_ids(
    doc: &EditDocument,
    ids: &[u32],
    ok: fn(&Object) -> bool,
) -> Result<Vec<u32>, EditError> {
    let mut out = Vec::new();
    for &id in ids {
        if !ok(existing(doc, id)?) {
            return Err(EditError::NotKeyframe(id));
        }
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn retime_keyframes(
    doc: &EditDocument,
    ids: &[u32],
    compute_to: impl Fn(f32, f32) -> f32,
) -> Result<Expansion, EditError> {
    let moved = checked_ids(doc, ids, |o| is_keyframe(o) || is_event_key(o))?;
    let objects = &doc.document().objects;
    // (id, parent, destination, is_event) in file order.
    let dest: Vec<(u32, Option<u32>, f32, bool)> = objects
        .iter()
        .filter(|o| moved.contains(&o.id()))
        .map(|o| {
            let mut up = doc.ancestors(o.id());
            let animation = up.find(|a| a.type_key == types::ANIMATION);
            // ponytail: a keyframe with no Animation ancestor (a hand-built file) clamps
            // to 0 as if its duration were 0; reject it instead if such files show up.
            let duration = animation.map_or(0.0, |a| float(a, props::DURATION));
            let to = clamp_time(duration, compute_to(duration, float(o, props::TIME)));
            (o.id(), o.parent_id(), to, is_event_key(o))
        })
        .collect();
    let mut doomed = Vec::new();
    for (i, &(id, kp, to, is_ev)) in dest.iter().enumerate() {
        if !is_ev
            && dest[i + 1..]
                .iter()
                .any(|&(_, k, t, ev2)| !ev2 && k == kp && same_time(t, to))
        {
            doomed.push(id);
        }
    }
    let unmoved = objects
        .iter()
        .filter(|o| is_keyframe(o) && !moved.contains(&o.id()));
    for o in unmoved {
        let t = float(o, props::TIME);
        if dest
            .iter()
            .any(|&(_, k, to, is_ev)| !is_ev && k == o.parent_id() && same_time(t, to))
        {
            doomed.push(o.id());
        }
    }
    let mut cmds: Vec<Command> = dest
        .iter()
        .filter(|(id, ..)| !doomed.contains(id))
        .map(|&(id, _, to, _)| Command::Set {
            id,
            key: Key::Name("time".into()),
            value: json!(to),
        })
        .collect();
    cmds.extend(delete_keyframe(doc, &doomed)?.cmds);
    Ok(Expansion {
        cmds,
        roots: Vec::new(),
    })
}

/// Each key's time becomes `clamp(t + delta, 0, duration)`. A property key at a
/// destination is replaced: an unmoved one, or a moved one earlier in file order.
/// EventKeys never replace or get replaced by another key.
pub(crate) fn move_keyframe(
    doc: &EditDocument,
    ids: &[u32],
    delta: f32,
) -> Result<Expansion, EditError> {
    finite("delta", delta)?;
    retime_keyframes(doc, ids, |_dur, t| t + delta)
}

/// Scales each key's time around `anchor` by `factor`, clamped to `[0, duration]`.
pub(crate) fn scale_keyframes(
    doc: &EditDocument,
    ids: &[u32],
    anchor: f32,
    factor: f32,
) -> Result<Expansion, EditError> {
    finite("anchor", anchor)?;
    finite("factor", factor)?;
    if factor < 0.0 {
        return Err(EditError::BadCommand(
            "scaleKeyframes factor must be non-negative".into(),
        ));
    }
    let anchor64 = f64::from(anchor);
    let factor64 = f64::from(factor);
    retime_keyframes(doc, ids, |_dur, t| {
        (anchor64 + (f64::from(t) - anchor64) * factor64) as f32
    })
}

/// Serializes the selected property keyframes relative to the earliest key time.
pub(crate) fn copy_keyframes(doc: &EditDocument, ids: &[u32]) -> Result<Json, EditError> {
    let copied = checked_ids(doc, ids, is_keyframe)?;
    if copied.is_empty() {
        return Ok(json!({ "vbie": "keyframes", "version": 1, "keyframes": [] }));
    }
    let mut rows: Vec<(f32, CopiedKeyframe)> = Vec::new();
    let mut min_time = f32::INFINITY;
    for &id in &copied {
        let kf = existing(doc, id)?;
        let Some(kp) = kf.parent_id().and_then(|pid| doc.get(pid)) else {
            return Err(EditError::NotKeyframe(id));
        };
        let Some(target_id) = kp.reference(props::OBJECT_ID) else {
            return Err(EditError::NotKeyframe(id));
        };
        let prop_num = kp
            .get(props::PROPERTY)
            .and_then(|v| match v {
                vbie_format::Value::Uint(n) => u16::try_from(*n).ok(),
                _ => None,
            })
            .ok_or(EditError::NotKeyframe(id))?;
        let key_name = prop_def(prop_num)
            .map(|d| d.name.to_owned())
            .unwrap_or_else(|| prop_num.to_string());
        let val_key = if kf.type_key == types::KEYFRAME_COLOR {
            props::COLOR_VALUE
        } else {
            props::VALUE
        };
        let t = float(kf, props::TIME);
        min_time = min_time.min(t);
        rows.push((
            t,
            CopiedKeyframe {
                target_id,
                key: key_name,
                offset: 0.0,
                value: value_json(kf, val_key),
                interpolation: interpolation_of(doc, kf),
            },
        ));
    }
    let keyframes: Vec<CopiedKeyframe> = rows
        .into_iter()
        .map(|(t, mut k)| {
            k.offset = (f64::from(t) - f64::from(min_time)) as f32 + 0.0;
            k
        })
        .collect();
    Ok(json!({ "vbie": "keyframes", "version": 1, "keyframes": keyframes }))
}

/// Validates target animation and paste start time for `PasteKeyframes`.
pub(crate) fn paste_keyframes_check(
    doc: &EditDocument,
    animation_id: u32,
    time: f32,
) -> Result<(f32, f32), EditError> {
    let anim = crate::keyframe::animation(doc, animation_id)?;
    let duration = float(anim, props::DURATION);
    let clamped = check_time(duration, time)?;
    Ok((duration, clamped))
}

fn put(p: &mut Map<String, Json>, key: &'static str, v: Option<f32>) -> Result<(), EditError> {
    if let Some(v) = v {
        p.insert(key.into(), finite(key, v)?);
    }
    Ok(())
}

/// The interpolator type and the given parameters only; `None` for linear.
fn interpolator(i: &Interpolation) -> Result<Option<(&'static str, Json)>, EditError> {
    let mut p = Map::new();
    let type_name = match i {
        Interpolation::Linear => return Ok(None),
        Interpolation::Preset { name } => return interpolator(&name.cubic()),
        Interpolation::Hold => "HoldInterpolator",
        Interpolation::Cubic { x1, y1, x2, y2 } => {
            for (key, v) in [("x1", x1), ("y1", y1), ("x2", x2), ("y2", y2)] {
                put(&mut p, key, Some(*v))?;
            }
            if ![x1, x2].iter().all(|x| (0.0..=1.0).contains(*x)) {
                return Err(EditError::BadCommand(
                    "cubic x1 and x2 must be within 0 and 1".into(),
                ));
            }
            "CubicInterpolator"
        }
        Interpolation::Elastic {
            amplitude,
            period,
            easing,
        } => {
            put(&mut p, "amplitude", *amplitude)?;
            put(&mut p, "period", *period)?;
            if let Some(e) = easing {
                p.insert("easing".into(), json!(e)); // checked by `create`: wrongKind
            }
            "ElasticInterpolator"
        }
        Interpolation::Spring {
            mass,
            stiffness,
            damping,
            settle,
        } => {
            put(&mut p, "mass", *mass)?;
            put(&mut p, "stiffness", *stiffness)?;
            put(&mut p, "damping", *damping)?;
            if *settle == Some(true) {
                p.insert("settle".into(), json!(true));
            }
            "SpringInterpolator"
        }
    };
    Ok(Some((type_name, Json::Object(p))))
}

/// A new parentless interpolator per keyframe (or `interp` unset for linear), then the
/// replaced interpolators nothing references any more.
pub(crate) fn set_interpolation(
    doc: &EditDocument,
    ids: &[u32],
    interpolation: &Interpolation,
) -> Result<Expansion, EditError> {
    let keys = checked_ids(doc, ids, |o| {
        is_keyframe(o) || o.type_key == types::STATE_TRANSITION
    })?;
    let made = interpolator(interpolation)?;
    let mut next = doc.next_id();
    let mut cmds = Vec::new();
    for &id in &keys {
        let key = Key::Name("interp".into());
        match &made {
            None => cmds.push(Command::Unset { id, key }),
            Some((type_name, p)) => {
                cmds.push(create(type_name, next, None, p.clone()));
                cmds.push(Command::Set {
                    id,
                    key,
                    value: json!(next),
                });
                next = next.saturating_add(1);
            }
        }
    }
    cmds.extend(delete_all(freed_interpolators(
        doc,
        &keys.into_iter().collect(),
    )));
    Ok(Expansion {
        cmds,
        roots: Vec::new(),
    })
}

/// Every keyframe `object_id` has in `animation_id`, any property, for `StaggerKeyframes`.
pub(crate) fn object_keyframes(
    doc: &EditDocument,
    animation_id: u32,
    object_id: u32,
) -> Result<Vec<u32>, EditError> {
    crate::keyframe::animation(doc, animation_id)?;
    existing(doc, object_id)?;
    let keyed = doc.children(Some(animation_id)).into_iter().filter(|&kp| {
        doc.get(kp).is_some_and(|o| {
            o.type_key == types::KEYED_PROPERTY && o.reference(props::OBJECT_ID) == Some(object_id)
        })
    });
    Ok(keyed
        .flat_map(|kp| doc.children(Some(kp)))
        .filter(|&k| doc.get(k).is_some_and(is_keyframe))
        .collect())
}
