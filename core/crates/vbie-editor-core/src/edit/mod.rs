//! Applies resolved commands to the document and records their exact inverses
//! as flat-list records (Call 9), so undo restores the `Document` exactly.

use crate::EditDocument;
use crate::resolve::Resolved;
use std::collections::HashSet;
use vbie_format::{Object, Property, Value};
use vbie_schema::{Kind, prop_def, props, types};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Undo {
    /// Re-insert a removed object.
    Insert {
        at: usize,
        object: Object,
    },
    /// Remove an inserted object.
    Remove {
        at: usize,
    },
    /// A structural edit affecting many objects, stored in original flat order.
    InsertMany {
        objects: Vec<(usize, Object)>,
    },
    RemoveMany {
        positions: Vec<usize>,
    },
    /// Put the old property back at its index, or remove the key when `None`.
    /// `in_place`: the edit replaced a value without moving the key.
    Prop {
        id: u32,
        key: u16,
        old: Option<(usize, Value)>,
        in_place: bool,
    },
}

impl Undo {
    /// The `(id, key)` of an in-place `Prop` record, the only kind coalescing may drop:
    /// a removal or an append moves the key, which other records' indices depend on.
    pub(crate) fn prop_key(&self) -> Option<(u32, u16)> {
        match self {
            Undo::Prop {
                id,
                key,
                in_place: true,
                ..
            } => Some((*id, *key)),
            _ => None,
        }
    }
}

/// Applies a resolved command; returns its inverse records in application order.
pub(crate) fn apply(doc: &mut EditDocument, r: Resolved, created: &mut Vec<u32>) -> Vec<Undo> {
    match r {
        Resolved::Create { object, index } => {
            let at = place(doc, object.parent_id(), index);
            created.push(object.id());
            doc.insert(at, object);
            vec![Undo::Remove { at }]
        }
        Resolved::Delete { ids } => delete(doc, ids),
        Resolved::Put { id, key, value } => vec![put(doc, id, key, value)],
        Resolved::Move { id, parent, index } => {
            let Some(from) = doc.position(id) else {
                return Vec::new();
            };
            let Some(original) = doc.remove(from) else {
                return Vec::new();
            };
            let mut moved = original.clone();
            set_parent(&mut moved, parent);
            let to = place(doc, parent, index);
            doc.insert(to, moved);
            vec![
                Undo::Insert {
                    at: from,
                    object: original,
                },
                Undo::Remove { at: to },
            ]
        }
    }
}

/// Reverts one record; returns the record that re-applies it.
pub(crate) fn revert(doc: &mut EditDocument, u: Undo) -> Undo {
    match u {
        Undo::Insert { at, object } => {
            doc.insert(at, object);
            Undo::Remove { at }
        }
        Undo::Remove { at } => match doc.remove(at) {
            Some(object) => Undo::Insert { at, object },
            None => Undo::Remove { at },
        },
        Undo::InsertMany { objects } => {
            let positions = objects.iter().map(|(at, _)| *at).collect();
            doc.insert_positions(objects);
            Undo::RemoveMany { positions }
        }
        Undo::RemoveMany { positions } => Undo::InsertMany {
            objects: doc.remove_positions(&positions),
        },
        Undo::Prop {
            id,
            key,
            old,
            in_place,
        } => {
            debug_assert!(doc.get(id).is_some(), "Prop record for missing object {id}");
            let Some(o) = doc.object_mut(id) else {
                return Undo::Prop {
                    id,
                    key,
                    old: None,
                    in_place,
                };
            };
            let current = o
                .properties
                .iter()
                .position(|p| p.key == key)
                .map(|i| (i, o.properties.remove(i).value));
            if let Some((i, value)) = old {
                let i = i.min(o.properties.len());
                o.properties.insert(i, Property { key, value });
            }
            Undo::Prop {
                id,
                key,
                old: current,
                in_place,
            }
        }
    }
}

/// Reverts a step back to front; the result is the opposite step.
pub(crate) fn revert_step(doc: &mut EditDocument, step: Vec<Undo>) -> Vec<Undo> {
    step.into_iter().rev().map(|u| revert(doc, u)).collect()
}

/// Flat position for a new child of `parent` at sibling `index` (Call 6).
fn place(doc: &EditDocument, parent: Option<u32>, index: Option<usize>) -> usize {
    index
        .and_then(|i| doc.children(parent).get(i).copied())
        .and_then(|sibling| doc.position(sibling))
        .unwrap_or(doc.document().objects.len())
}

fn set_parent(o: &mut Object, parent: Option<u32>) {
    let at = o.properties.iter().position(|p| p.key == props::PARENT_ID);
    match (at, parent) {
        (Some(i), Some(p)) => o.properties[i].value = Value::Id(p),
        (Some(i), None) => {
            o.properties.remove(i);
        }
        (None, Some(p)) => {
            let i = usize::from(!o.properties.is_empty()); // after `id`, as `create` does
            o.properties.insert(
                i,
                Property {
                    key: props::PARENT_ID,
                    value: Value::Id(p),
                },
            );
        }
        (None, None) => {}
    }
}

fn put(doc: &mut EditDocument, id: u32, key: u16, value: Option<Value>) -> Undo {
    debug_assert!(doc.get(id).is_some(), "put on missing object {id}");
    let Some(o) = doc.object_mut(id) else {
        return Undo::Prop {
            id,
            key,
            old: None,
            in_place: false,
        };
    };
    let at = o.properties.iter().position(|p| p.key == key);
    let in_place = at.is_some() && value.is_some();
    let old = match (at, value) {
        (Some(i), Some(v)) => Some((i, std::mem::replace(&mut o.properties[i].value, v))),
        (Some(i), None) => Some((i, o.properties.remove(i).value)),
        (None, Some(v)) => {
            o.properties.push(Property { key, value: v });
            None
        }
        (None, None) => None,
    };
    Undo::Prop {
        id,
        key,
        old,
        in_place,
    }
}

/// Deletes `ids`, their descendants, every object that requires a deleted one (Call 7) and
/// the interpolators only deleted objects used.
fn delete(doc: &mut EditDocument, ids: Vec<u32>) -> Vec<Undo> {
    let objects = &doc.document().objects;
    let mut gone = vec![false; objects.len()];
    let mut deleted: HashSet<u32> = ids.into_iter().collect();
    // ponytail: passes until stable, O(n * chain length); file order usually settles it in one
    let mut changed = true;
    while changed {
        changed = false;
        for (i, o) in objects.iter().enumerate() {
            if gone[i] {
                continue;
            }
            // `id` and `parentId` are required id properties too: this catches the object
            // itself, its descendants and objects holding a required reference.
            let hit = o.properties.iter().any(|p| {
                matches!(p.value, Value::Id(t) if deleted.contains(&t))
                    && prop_def(p.key).is_some_and(|d| d.required)
            });
            if hit {
                gone[i] = true;
                deleted.insert(o.id());
                changed = true;
            }
        }
        // Skin is a sibling of its bound vertices. Deleting only Skin must also remove their
        // weights inside the fixed-point loop so any KeyedProperty/Keyframe targeting those
        // VertexWeight objects also cascades cleanly.
        let skin_paths: HashSet<u32> = objects
            .iter()
            .zip(&gone)
            .filter(|(o, g)| **g && o.type_key == types::SKIN)
            .filter_map(|(o, _)| o.parent_id())
            .collect();
        if !skin_paths.is_empty() {
            let vertices: HashSet<u32> = objects
                .iter()
                .filter(|o| {
                    o.type_key == types::VERTEX
                        && o.parent_id().is_some_and(|p| skin_paths.contains(&p))
                })
                .map(Object::id)
                .collect();
            for (i, o) in objects.iter().enumerate() {
                if !gone[i]
                    && o.type_key == types::VERTEX_WEIGHT
                    && o.parent_id().is_some_and(|p| vertices.contains(&p))
                {
                    gone[i] = true;
                    deleted.insert(o.id());
                    changed = true;
                }
            }
        }
    }
    // Interpolators (parentless) that only deleted keyframes used go with them.
    let used_by = |deleted: bool| -> HashSet<u32> {
        let on = objects.iter().zip(&gone).filter(|(_, g)| **g == deleted);
        on.filter_map(|(o, _)| o.reference(props::INTERP)).collect()
    };
    let (mut freed, kept) = (used_by(true), used_by(false));
    freed.retain(|i| !kept.contains(i));
    for (i, o) in objects.iter().enumerate() {
        if freed.contains(&o.id()) && !gone[i] {
            gone[i] = true;
            deleted.insert(o.id());
        }
    }
    // Optional references held by survivors are unset first.
    let mut unsets = Vec::new();
    for (_, o) in objects.iter().enumerate().filter(|(i, _)| !gone[*i]) {
        for p in &o.properties {
            let optional_ref = prop_def(p.key).is_some_and(|d| d.kind == Kind::Id && !d.required);
            if optional_ref && matches!(p.value, Value::Id(t) if deleted.contains(&t)) {
                unsets.push((o.id(), p.key));
            }
        }
    }
    let mut undo: Vec<Undo> = unsets
        .into_iter()
        .map(|(oid, key)| put(doc, oid, key, None))
        .collect();
    let positions: Vec<usize> = (0..gone.len()).filter(|&at| gone[at]).collect();
    if !positions.is_empty() {
        undo.push(Undo::InsertMany {
            objects: doc.remove_positions(&positions),
        });
    }
    undo
}

#[cfg(test)]
mod tests;
