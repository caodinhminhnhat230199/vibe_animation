//! `place` (Call 7): reparents nodes keeping their world transforms (base and keyframes).

use crate::command::{Command, Key};
use crate::compound::Expansion;
use crate::doc::float_or_default;
use crate::keyed::{self, KeyAt};
use crate::keyframe::{KEY_EPSILON, is_keyframe};
use crate::preview::Preview;
use crate::transform::{IDENTITY, changes, inverse, mul, roots, world};
use crate::{EditDocument, EditError};
use serde_json::json;
use std::collections::HashSet;
use vbie_format::{Object, Value};
use vbie_runtime::Instance;
use vbie_schema::{props, types};

fn is_transform_prop(prop: u16) -> bool {
    matches!(
        prop,
        props::X | props::Y | props::ROTATION | props::SCALE_X | props::SCALE_Y
    )
}

fn push_unique_time(times: &mut Vec<f32>, t: f32) {
    if !t.is_finite() {
        return;
    }
    if !times
        .iter()
        .any(|&existing| (existing - t).abs() <= KEY_EPSILON)
    {
        times.push(t);
    }
}

fn collect_transform_times(
    doc: &EditDocument,
    anim_id: u32,
    targets: &[u32],
    times: &mut Vec<f32>,
) -> bool {
    let mut found = false;
    for kp_id in doc.children(Some(anim_id)) {
        let Some(kp) = doc.get(kp_id) else { continue };
        if kp.type_key != types::KEYED_PROPERTY {
            continue;
        }
        let Some(obj_id) = kp.reference(props::OBJECT_ID) else {
            continue;
        };
        if !targets.contains(&obj_id) {
            continue;
        }
        let Some(Value::Uint(prop)) = kp.get(props::PROPERTY) else {
            continue;
        };
        if u16::try_from(*prop)
            .ok()
            .is_none_or(|p| !is_transform_prop(p))
        {
            continue;
        }
        found = true;
        for kf_id in doc.children(Some(kp_id)) {
            if let Some(kf) = doc.get(kf_id).filter(|k| is_keyframe(k)) {
                push_unique_time(times, float_or_default(kf, props::TIME));
            }
        }
    }
    found
}

fn chain_ids(doc: &EditDocument, start: Option<u32>) -> Vec<u32> {
    let mut out = Vec::new();
    let Some(s) = start else {
        return out;
    };
    out.push(s);
    for a in doc.ancestors(s) {
        out.push(a.id());
    }
    out
}

/// Moves the normalized `ids`, in file order, contiguously right before the `index`-th
/// layer of `parent` that is not placed (on top without one; effects, layouts and clips
/// among its children do not count), then sets `L' = Pn⁻¹·Po·L`
/// at base pose and compensates transform keyframes on animated moved nodes.
pub(crate) fn expand_with_preview(
    doc: &EditDocument,
    preview: &mut Preview,
    ids: &[u32],
    parent: u32,
    index: Option<usize>,
    key: Option<KeyAt>,
) -> Result<Expansion, EditError> {
    let mut ids = roots(doc, ids)?;
    ids.sort_by_key(|&id| doc.position(id));
    let placed: HashSet<u32> = ids.iter().copied().collect();
    // `siblings` tracks the children of `parent` as each move applies.
    let initial = doc.children(Some(parent));
    let mut siblings = initial.clone();
    let layer = |c: u32| doc.get(c).is_some_and(crate::query::is_node);
    let mut rest = siblings
        .iter()
        .filter(|&&c| !placed.contains(&c) && layer(c));
    let anchor = index.and_then(|i| rest.nth(i).copied());
    let (mut cmds, mut sets) = (Vec::new(), Vec::new());
    let mut moved_roots: Vec<u32> = Vec::new();
    {
        let base_inst = preview.instance(doc.document(), crate::preview::Pose::BASE);
        let base_nodes = base_inst
            .as_deref()
            .map(Instance::nodes)
            .unwrap_or_default();
        let pn_inv = world(doc, &base_nodes, Some(parent)).and_then(inverse);
        for &id in &ids {
            let was = siblings.iter().position(|&c| c == id);
            siblings.retain(|&c| c != id);
            let at = anchor.and_then(|a| siblings.iter().position(|&c| c == a));
            let to = at.unwrap_or(siblings.len());
            siblings.insert(to, id);
            // Already in its slot: no move, so dropping a layer in place makes no undo step.
            if was != Some(to) {
                cmds.push(Command::Move {
                    id,
                    parent_id: Some(parent),
                    index: at,
                });
            }
            let Some(o) = doc.get(id).filter(|o| o.parent_id() != Some(parent)) else {
                continue;
            };
            moved_roots.push(id);
            let (Some(pn_inv), Some(po)) = (pn_inv, world(doc, &base_nodes, o.parent_id())) else {
                continue;
            };
            let r = mul(pn_inv, po);
            for (prop_key, v) in changes(o, r, r[..4] == IDENTITY[..4], &float_or_default)? {
                let key = Key::Number(prop_key);
                sets.push(Command::Set {
                    id,
                    key,
                    value: json!(v),
                });
            }
        }
    }
    if siblings == initial {
        // Every id kept its parent and the order is unchanged: nothing to record.
        return Ok(Expansion::default());
    }

    // Compensate transform keyframes on moved nodes whose own transforms or posed parent changed.
    let anim_ids: Vec<u32> = doc
        .document()
        .objects
        .iter()
        .filter(|o| o.type_key == types::ANIMATION)
        .map(Object::id)
        .collect();
    let new_chain = chain_ids(doc, Some(parent));
    for anim_id in anim_ids {
        if preview.pose(doc, Some(anim_id), 0.0).is_err() {
            continue;
        }
        for &id in &moved_roots {
            let Some(o) = doc.get(id) else { continue };
            let mut times = Vec::new();
            let has_own_keys = collect_transform_times(doc, anim_id, &[id], &mut times);
            let old_chain = chain_ids(doc, o.parent_id());
            let in_keyed_anim = key.is_some_and(|at| at.animation == anim_id);
            if !has_own_keys && !in_keyed_anim {
                continue;
            }
            if has_own_keys {
                collect_transform_times(doc, anim_id, &old_chain, &mut times);
                collect_transform_times(doc, anim_id, &new_chain, &mut times);
            }
            if let Some(at) = key.filter(|at| at.animation == anim_id) {
                push_unique_time(&mut times, at.time);
            }
            for t in times {
                let Ok(pose_t) = preview.pose(doc, Some(anim_id), t) else {
                    continue;
                };
                let Some(inst_t) = preview.instance(doc.document(), pose_t) else {
                    continue;
                };
                let nodes_t = Instance::nodes(inst_t);
                let (Some(pn_inv_t), Some(po_t)) = (
                    world(doc, &nodes_t, Some(parent)).and_then(inverse),
                    world(doc, &nodes_t, o.parent_id()),
                ) else {
                    continue;
                };
                let r_t = mul(pn_inv_t, po_t);
                let base_t = |obj: &Object, prop: u16| keyed::posed(Some(inst_t), obj, prop);
                for (prop_key, v) in changes(o, r_t, r_t[..4] == IDENTITY[..4], &base_t)? {
                    sets.push(Command::SetKeyframe {
                        animation_id: anim_id,
                        id,
                        key: Key::Number(prop_key),
                        time: t,
                        value: json!(v),
                        interpolation: None,
                    });
                }
            }
        }
    }

    cmds.extend(sets);
    Ok(Expansion {
        cmds,
        roots: Vec::new(),
    })
}
