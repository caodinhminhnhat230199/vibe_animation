//! The clip format shared by `copy`, `paste` and `duplicate` (Call 9):
//! `{"vbie":"nodes","version":1,"objects":[NewObject…]}`, one tree per normalized root, each
//! object keyed by its original id, without `parentId`, keyframes or animations.

use crate::command::{Command, Key, NewObject, existing};
use crate::compound::Expansion;
use crate::query::MAX_DEPTH;
use crate::transform::{IDENTITY, changes, roots, world};
use crate::{EditDocument, EditError};
use serde_json::{Map, Value as Json, json};
use std::collections::{HashMap, HashSet};
use vbie_format::{Object, value_to_json};
use vbie_runtime::NodeView;
use vbie_schema::{Kind, prop_by_name, prop_def, props, type_def};

/// One tree per root of `ids` (normalized as in `transform`). `to_artboard`: each root's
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
    let mut out = Vec::new();
    for id in roots(doc, ids)? {
        let o = existing(doc, id)?;
        let mut tree = tree(o, &kids, 0);
        let po = world(doc, nodes, o.parent_id()).filter(|_| to_artboard);
        if let Some(po) = po {
            for (key, v) in changes(o, po, po[..4] == IDENTITY[..4])? {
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

pub(crate) fn paste(
    doc: &EditDocument,
    parent: u32,
    objects: &[NewObject],
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    paste_from(doc, parent, objects, index, &mut doc.next_id())
}

/// Creates the objects under `parent` (roots at `index`, `index + 1`, …, else on top) with
/// fresh ids from `next`, depth-first. An id reference into the clip is remapped, one to an
/// object of the document is kept; otherwise it is dropped when optional, and its holder
/// is skipped with its subtree when required.
pub(crate) fn paste_from(
    doc: &EditDocument,
    parent: u32,
    objects: &[NewObject],
    index: Option<usize>,
    next: &mut u32,
) -> Result<Expansion, EditError> {
    // Local ids that survive; skipping a holder can orphan references to it, so repeat.
    // ponytail: passes until stable, O(n * chain length); clips usually settle in one
    let mut live: HashSet<u32> = HashSet::new();
    walk(objects, None, &mut |o, _| {
        live.extend(o.id);
        Ok(Some(0))
    })?;
    loop {
        let mut kept = HashSet::new();
        walk(objects, None, &mut |o, _| {
            let keep = keeps(doc, &live, o);
            if keep {
                kept.extend(o.id);
            }
            Ok(keep.then_some(0))
        })?;
        if kept.len() == live.len() {
            break;
        }
        live = kept;
    }
    let mut map = HashMap::new();
    let mut list = Vec::new();
    walk(objects, None, &mut |o, up| {
        if !keeps(doc, &live, o) {
            return Ok(None);
        }
        let id = *next;
        *next = next.saturating_add(1);
        if let Some(local) = o.id {
            map.insert(local, id);
        }
        list.push((o, id, up));
        Ok(Some(id))
    })?;
    let mut out = Expansion::default();
    for (o, id, up) in list {
        let mut props = Map::new();
        for (name, v) in &o.props {
            let target = reference(name, v);
            let v = match target {
                None => v.clone(),
                Some(t) => match map.get(&t) {
                    Some(&new) => json!(new),
                    None if doc.get(t).is_some() => v.clone(),
                    None => continue,
                },
            };
            props.insert(name.clone(), v);
        }
        let object = NewObject {
            type_name: o.type_name.clone(),
            id: Some(id),
            parent_id: Some(up.unwrap_or(parent)),
            props,
            children: Vec::new(),
        };
        let index = match up {
            None => index.map(|i| i.saturating_add(out.roots.len())),
            Some(_) => None,
        };
        if up.is_none() {
            out.roots.push(id);
        }
        out.cmds.push(Command::Create { object, index });
    }
    Ok(out)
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

/// True when every required reference of `o` points into the live clip or the document.
fn keeps(doc: &EditDocument, live: &HashSet<u32>, o: &NewObject) -> bool {
    o.props.iter().all(|(name, v)| {
        let required = prop_by_name(name).is_some_and(|d| d.required);
        match reference(name, v) {
            Some(t) if required => live.contains(&t) || doc.get(t).is_some(),
            _ => true,
        }
    })
}
