//! The clip format shared by `copy`, `paste` and `duplicate` (Call 9):
//! `{"vbie":"nodes","version":1,"objects":[NewObject…]}`, one tree per normalized root, each
//! object keyed by its original id, without `parentId`, keyframes or animations.

use crate::command::{Command, Key, NewObject};
use crate::compound::Expansion;
use crate::doc::float_or_default;
use crate::query::MAX_DEPTH;
use crate::resolve::existing;
use crate::transform::{IDENTITY, changes, roots, world};
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use std::collections::{HashMap, HashSet};
use vbie_format::{Object, value_to_json};
use vbie_runtime::NodeView;
use vbie_schema::{Kind, prop_by_name, prop_def, props, type_def};

/// One tree per root of `ids` (normalized as in `transform`), in file order. `to_artboard`: each root's
/// transform is re-expressed in artboard space, as `place` into the first artboard sets it.
pub(crate) fn copy(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    to_artboard: bool,
) -> Result<Vec<NewObject>, EditError> {
    let mut kids: HashMap<u32, Vec<&Object>> = HashMap::new();
    for o in &doc.document().objects {
        if let Some(p) = o.parent_id() {
            kids.entry(p).or_default().push(o);
        }
    }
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
    Ok(out)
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
pub(crate) fn paste(
    doc: &EditDocument,
    objects: &[NewObject],
    outside: bool,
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
                slot(k, out.roots.len() - 1)
            }
        };
        let object = NewObject {
            type_name: o.type_name.clone(),
            id: Some(id),
            parent_id: Some(parent_id),
            props,
            children: Vec::new(),
        };
        out.cmds.push(Command::Create { object, index });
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
