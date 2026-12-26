//! The clip format shared by `copy`, `paste` and `duplicate` (Call 9):
//! `{"vbie":"nodes","version":1,"objects":[NewObject…]}`, one tree per normalized root, each
//! object keyed by its original id, without `parentId`, keyframes or animations.

use crate::command::{Command, CopiedKeyframe, CopiedTrack, Key, NewObject};
use crate::compound::Expansion;
use crate::doc::float_or_default;
use crate::keyframe::{interpolation_of, is_keyframe};
use crate::query::{MAX_DEPTH, value_json};
use crate::resolve::existing;
use crate::transform::{IDENTITY, changes, inverse, mul, roots, world};
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use std::collections::{HashMap, HashSet};
use vbie_format::{Object, Property, Value, value_to_json};
use vbie_runtime::NodeView;
use vbie_schema::{Kind, prop_by_name, prop_def, props, type_def, types};

fn collect_tree_ids(trees: &[NewObject], out: &mut HashSet<u32>) {
    for t in trees {
        if let Some(id) = t.id {
            out.insert(id);
        }
        collect_tree_ids(&t.children, out);
    }
}

fn collect_tracks(doc: &EditDocument, target_ids: &HashSet<u32>) -> Vec<CopiedTrack> {
    if target_ids.is_empty() {
        return Vec::new();
    }
    let mut tracks = Vec::new();
    for anim in &doc.document().objects {
        if anim.type_key != types::ANIMATION {
            continue;
        }
        let anim_name = value_json(anim, props::NAME)
            .as_str()
            .unwrap_or("")
            .to_owned();
        for kp_id in doc.children(Some(anim.id())) {
            let Some(kp) = doc.get(kp_id) else { continue };
            if kp.type_key != types::KEYED_PROPERTY {
                continue;
            }
            let Some(obj_id) = kp.reference(props::OBJECT_ID) else {
                continue;
            };
            if !target_ids.contains(&obj_id) {
                continue;
            }
            let Some(prop_num) = kp.get(props::PROPERTY).and_then(|v| match v {
                Value::Uint(n) => u16::try_from(*n).ok(),
                _ => None,
            }) else {
                continue;
            };
            let key_name = prop_def(prop_num)
                .map(|d| d.name.to_owned())
                .unwrap_or_else(|| prop_num.to_string());
            let mut keyframes = Vec::new();
            for kf_id in doc.children(Some(kp_id)) {
                let Some(kf) = doc.get(kf_id) else { continue };
                if !is_keyframe(kf) {
                    continue;
                }
                let val_key = if kf.type_key == types::KEYFRAME_COLOR {
                    props::COLOR_VALUE
                } else {
                    props::VALUE
                };
                keyframes.push(CopiedKeyframe {
                    target_id: obj_id,
                    key: key_name.clone(),
                    offset: float_or_default(kf, props::TIME),
                    value: value_json(kf, val_key),
                    interpolation: interpolation_of(doc, kf),
                });
            }
            if !keyframes.is_empty() {
                tracks.push(CopiedTrack {
                    animation_id: anim.id(),
                    animation_name: anim_name.clone(),
                    object_id: obj_id,
                    key: key_name,
                    keyframes,
                });
            }
        }
    }
    tracks
}

/// Converts a `NewObject`'s stored transform props into a temporary `Object` so `transform::changes`
/// can re-express a copied artboard-space root into a non-artboard target parent.
fn temp_object(o: &NewObject) -> Option<Object> {
    let type_key = match &o.type_name {
        Key::Number(n) => *n,
        Key::Name(name) => type_def_by_name(name)?,
    };
    let mut properties = Vec::new();
    for (name, v) in &o.props {
        let Some(def) = prop_by_name(name) else {
            continue;
        };
        if let Some(f) = v.as_f64() {
            properties.push(Property {
                key: def.key,
                value: Value::Float(f as f32),
            });
        }
    }
    Some(Object {
        type_key,
        properties,
    })
}

fn type_def_by_name(name: &str) -> Option<u16> {
    match name {
        "Group" => Some(types::GROUP),
        "Bone" => Some(types::BONE),
        "Shape" => Some(types::SHAPE),
        "Image" => Some(types::IMAGE),
        "Text" => Some(types::TEXT),
        "ComponentInstance" => Some(types::COMPONENT_INSTANCE),
        _ => None,
    }
}

/// One tree per root of `ids` (normalized as in `transform`), in file order, optionally collecting
/// animated property tracks targeting any object in the copied subtree(s).
pub(crate) fn copy_with_keyframes(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    to_artboard: bool,
    preserve_keyframes: bool,
) -> Result<(Vec<NewObject>, Vec<CopiedTrack>), EditError> {
    let kids = by_parent(doc);
    let mut ids = roots(doc, ids)?;
    ids.sort_by_key(|&id| doc.position(id)); // file order keeps the z-order on paste
    let mut out = Vec::new();
    for id in ids {
        let o = existing(doc, id)?;
        let mut tree = tree(o, &kids, 0);
        let po = world(doc, nodes, o.parent_id()).filter(|_| to_artboard);
        if let Some(po) = po {
            for (key, v) in changes(o, po, po[..4] == IDENTITY[..4], &float_or_default)? {
                let name = prop_def(key).map_or("", |d| d.name);
                tree.props.insert(name.into(), json!(v));
            }
        }
        out.push(tree);
    }
    let tracks = if preserve_keyframes {
        let mut all_ids = HashSet::new();
        collect_tree_ids(&out, &mut all_ids);
        collect_tracks(doc, &all_ids)
    } else {
        Vec::new()
    };
    Ok((out, tracks))
}

pub(crate) fn copy(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    to_artboard: bool,
) -> Result<Vec<NewObject>, EditError> {
    copy_with_keyframes(doc, nodes, ids, to_artboard, false).map(|(objects, _)| objects)
}

/// The objects of `doc` under each parent, in document order.
fn by_parent(doc: &EditDocument) -> HashMap<u32, Vec<&Object>> {
    let mut kids: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in &doc.document().objects {
        if let Some(p) = o.parent_id() {
            kids.entry(p).or_default().push(o);
        }
    }
    kids
}

/// `id` with everything below it.
pub(crate) fn subtree(doc: &EditDocument, id: u32) -> Option<NewObject> {
    let kids = by_parent(doc);
    doc.get(id).map(|o| tree(o, &kids, 0))
}

/// Deeper objects are dropped, as the runtime never draws them.
fn tree(o: &Object, kids: &HashMap<u32, Vec<&Object>>, depth: usize) -> NewObject {
    let props = o
        .properties
        .iter()
        .filter(|p| p.key != props::ID && p.key != props::PARENT_ID);
    let props = props.filter_map(|p| {
        let def = prop_def(p.key)?;
        let v = serde_json::from_str(&value_to_json(def, &p.value)).ok()?;
        Some((def.name.to_owned(), v))
    });
    let children = match kids.get(&o.id()) {
        Some(list) if depth < MAX_DEPTH => list.iter().map(|c| tree(c, kids, depth + 1)).collect(),
        _ => Vec::new(),
    };
    NewObject {
        type_name: type_def(o.type_key)
            .map_or(Key::Number(o.type_key), |t| Key::Name(t.name.into())),
        id: Some(o.id()),
        parent_id: None,
        props: props.collect(),
        children,
    }
}

/// Creates the clip's objects with fresh ids, depth-first from `doc.next_id()`, and returns
/// the root ids. `slot(k, n)` places the root `objects[k]`, the `n`-th kept root: its parent
/// and sibling index. An id reference into the clip is remapped. One to an outside object
/// is kept when `outside` (the clip comes from this document) and that object exists.
/// Otherwise it is dropped when optional, and its holder is skipped with its subtree when
/// required.
// ponytail: within one session, an outside id reused after a delete still binds (accepted).
pub(crate) fn paste_with_options(
    doc: &EditDocument,
    nodes: Option<&[NodeView]>,
    objects: &[NewObject],
    outside: bool,
    keyframes: &[CopiedTrack],
    preserve_keyframes: bool,
    slot: impl Fn(usize, usize) -> (u32, Option<usize>),
) -> Result<Expansion, EditError> {
    let bound = |t: u32| outside && doc.get(t).is_some();
    let live = survivors(objects, &bound)?;
    let mut next = doc.next_id();
    let mut map = HashMap::new();
    let mut list = Vec::new();
    for (k, root) in objects.iter().enumerate() {
        walk(std::slice::from_ref(root), None, &mut |o, up| {
            if !keeps(o, |t| live.contains(&t) || bound(t)) {
                return Ok(None);
            }
            let id = next;
            next = next.saturating_add(1);
            if let Some(local) = o.id {
                map.insert(local, id);
            }
            list.push((o, id, up, k));
            Ok(Some(id))
        })?;
    }
    let mut out = Expansion::default();
    let mut root_parents: HashMap<u32, u32> = HashMap::new();
    for (o, id, up, k) in list {
        let mut props = Map::new();
        for (name, v) in &o.props {
            let v = match reference(name, v) {
                None => v.clone(),
                Some(t) => match map.get(&t) {
                    Some(&new) => json!(new),
                    None if bound(t) => v.clone(),
                    None => continue,
                },
            };
            props.insert(name.clone(), v);
        }
        let (parent_id, index) = match up {
            Some(up) => (up, None),
            None => {
                out.roots.push(id);
                let s = slot(k, out.roots.len() - 1);
                root_parents.insert(id, s.0);
                s
            }
        };
        if up.is_none()
            && let Some(nodes) = nodes
            && let Some(parent_world) = world(doc, nodes, Some(parent_id))
            && parent_world != IDENTITY
            && let Some(pn_inv) = inverse(parent_world)
            && let Some(tmp) = temp_object(o)
        {
            for (key, v) in changes(
                &tmp,
                pn_inv,
                pn_inv[..4] == IDENTITY[..4],
                &float_or_default,
            )? {
                if let Some(def) = prop_def(key) {
                    props.insert(def.name.into(), json!(v));
                }
            }
        }
        let object = NewObject {
            type_name: o.type_name.clone(),
            id: Some(id),
            parent_id: Some(parent_id),
            props,
            children: Vec::new(),
        };
        out.cmds.push(Command::Create { object, index });
    }
    if preserve_keyframes && !keyframes.is_empty() {
        let mut by_anim: HashMap<u32, Vec<CopiedKeyframe>> = HashMap::new();
        let mut earliest: HashMap<u32, f32> = HashMap::new();
        for track in keyframes {
            let Some(&new_id) = map.get(&track.object_id) else {
                continue;
            };
            let target_anim = doc
                .get(track.animation_id)
                .filter(|o| o.type_key == types::ANIMATION)
                .map(|o| o.id())
                .or_else(|| {
                    doc.document()
                        .objects
                        .iter()
                        .find(|o| {
                            o.type_key == types::ANIMATION
                                && value_json(o, props::NAME).as_str()
                                    == Some(&track.animation_name)
                        })
                        .map(Object::id)
                });
            let Some(anim_id) = target_anim else {
                continue;
            };
            for k in &track.keyframes {
                let entry_start = earliest.entry(anim_id).or_insert(k.offset);
                if k.offset < *entry_start {
                    *entry_start = k.offset;
                }
                let mut value = k.value.clone();
                if let Some(nodes) = nodes
                    && root_parents.contains_key(&new_id)
                    && matches!(
                        track.key.as_str(),
                        "x" | "y" | "rotation" | "scaleX" | "scaleY"
                    )
                    && let Some(pid) = root_parents.get(&new_id).copied()
                    && let Some(parent_world) = world(doc, nodes, Some(pid))
                    && parent_world != IDENTITY
                    && let Some(pn_inv) = inverse(parent_world)
                    && let Some(f) = value.as_f64()
                {
                    let val_f32 = match track.key.as_str() {
                        "x" => Some((pn_inv[0] * f + pn_inv[4]) as f32),
                        "y" => Some((pn_inv[1] * f + pn_inv[5]) as f32),
                        _ => None,
                    };
                    if let Some(adjusted) = val_f32 {
                        value = json!(adjusted);
                    }
                    let _ = mul;
                }
                by_anim.entry(anim_id).or_default().push(CopiedKeyframe {
                    target_id: new_id,
                    key: track.key.clone(),
                    offset: k.offset,
                    value,
                    interpolation: k.interpolation.clone(),
                });
            }
        }
        let mut anim_ids: Vec<u32> = by_anim.keys().copied().collect();
        anim_ids.sort_unstable();
        for anim_id in anim_ids {
            let start = earliest.get(&anim_id).copied().unwrap_or(0.0);
            let mut kfs = by_anim.remove(&anim_id).unwrap_or_default();
            for k in &mut kfs {
                k.offset = (f64::from(k.offset) - f64::from(start)) as f32 + 0.0;
            }
            out.cmds.push(Command::PasteKeyframes {
                animation_id: anim_id,
                time: start,
                keyframes: kfs,
            });
        }
    }
    Ok(out)
}

/// The local ids that survive paste: a holder of a required reference to an id that is neither
/// `bound` nor surviving is skipped with its subtree, which can orphan more holders. A worklist
/// over `dependents` settles this in O(n), even for a crafted chain (untrusted clip text).
fn survivors(
    objects: &[NewObject],
    bound: &impl Fn(u32) -> bool,
) -> Result<HashSet<u32>, EditError> {
    // Pre-order: the subtree of `flat[i]` is `i..end[i]`.
    let mut flat: Vec<(&NewObject, Option<usize>)> = Vec::new();
    walk(objects, None, &mut |o, up| {
        flat.push((o, up.map(|u| u as usize)));
        Ok(Some((flat.len() - 1) as u32))
    })?;
    let mut end: Vec<usize> = (1..=flat.len()).collect();
    for i in (0..flat.len()).rev() {
        if let Some(p) = flat[i].1 {
            end[p] = end[p].max(end[i]);
        }
    }
    // An id dies when every object holding it is dead (a clip may repeat an id).
    let mut holders: HashMap<u32, usize> = HashMap::new();
    for (o, _) in &flat {
        if let Some(id) = o.id {
            *holders.entry(id).or_default() += 1;
        }
    }
    let mut dependents: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut queue = Vec::new();
    for (i, (o, _)) in flat.iter().enumerate() {
        for (name, v) in &o.props {
            let required = prop_by_name(name).is_some_and(|d| d.required);
            match reference(name, v) {
                Some(t) if required && !bound(t) && holders.contains_key(&t) => {
                    dependents.entry(t).or_default().push(i)
                }
                Some(t) if required && !bound(t) => queue.push(i),
                _ => {}
            }
        }
    }
    let mut dead = vec![false; flat.len()];
    while let Some(i) = queue.pop() {
        let mut j = i;
        while j < end[i] {
            if dead[j] {
                j = end[j]; // its subtree is already dead
                continue;
            }
            dead[j] = true;
            if let Some(id) = flat[j].0.id {
                let n = holders.entry(id).or_default();
                *n -= 1;
                if *n == 0 {
                    queue.extend(dependents.remove(&id).unwrap_or_default());
                }
            }
            j += 1;
        }
    }
    Ok(holders
        .into_iter()
        .filter(|&(_, n)| n > 0)
        .map(|(id, _)| id)
        .collect())
}

/// Depth-first over the clip; `f(object, parent's new id)` returns the object's new id to
/// descend into it, or `None` to skip its subtree. Clip objects take their parent from the
/// tree.
fn walk<'a>(
    objects: &'a [NewObject],
    up: Option<u32>,
    f: &mut impl FnMut(&'a NewObject, Option<u32>) -> Result<Option<u32>, EditError>,
) -> Result<(), EditError> {
    for o in objects {
        if o.parent_id.is_some() {
            return Err(EditError::BadCommand(
                "a child object takes its parent from the tree".into(),
            ));
        }
        if let Some(id) = f(o, up)? {
            walk(&o.children, Some(id), f)?;
        }
    }
    Ok(())
}

/// The id an `id`-kind property (other than `id`/`parentId`) points to.
fn reference(name: &str, v: &Json) -> Option<u32> {
    let def = prop_by_name(name)?;
    let is_ref = def.kind == Kind::Id && def.key != props::ID && def.key != props::PARENT_ID;
    is_ref.then(|| v.as_u64().and_then(|t| u32::try_from(t).ok()))?
}

/// True when every required reference of `o` is `bound`.
fn keeps(o: &NewObject, bound: impl Fn(u32) -> bool) -> bool {
    o.props.iter().all(|(name, v)| {
        let required = prop_by_name(name).is_some_and(|d| d.required);
        match reference(name, v) {
            Some(t) if required => bound(t),
            _ => true,
        }
    })
}
