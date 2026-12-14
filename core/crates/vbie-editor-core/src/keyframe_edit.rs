//! `moveKeyframe` and `setInterpolation` (P2c Call 6), expanded into primitive commands.
//! Replaced keys and orphaned interpolators go as in `deleteKeyframe`.

use crate::command::{Command, Key};
use crate::compound::Expansion;
use crate::doc::float_or_default as float;
use crate::keyframe::{
    Interpolation, clamp_time, create, delete_all, delete_keyframe, finite, freed_interpolators,
    is_event_key, is_keyframe, same_time,
};
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use vbie_format::Object;
use vbie_schema::{props, types};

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

/// Each key's time becomes `clamp(t + delta, 0, duration)`. A property key at a
/// destination is replaced: an unmoved one, or a moved one earlier in file order.
/// EventKeys never replace or get replaced by another key.
// ponytail: O(objects × moved) scans; index by KeyedProperty if key counts reach thousands
pub(crate) fn move_keyframe(
    doc: &EditDocument,
    ids: &[u32],
    delta: f32,
) -> Result<Expansion, EditError> {
    finite("delta", delta)?;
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
            let to = clamp_time(duration, float(o, props::TIME) + delta);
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
        } => {
            put(&mut p, "mass", *mass)?;
            put(&mut p, "stiffness", *stiffness)?;
            put(&mut p, "damping", *damping)?;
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
