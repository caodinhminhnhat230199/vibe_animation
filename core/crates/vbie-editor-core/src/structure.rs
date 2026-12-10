//! `group`, `ungroup` (Call 8) and `duplicate` (Call 9). Group and ungroup expand into
//! `create`/`place`/`delete`, which `Editor::apply` runs against the live document, so each
//! `place` reads worlds from a preview that holds the commands before it.

use crate::clip;
use crate::command::{Command, Key, NewObject, existing};
use crate::compound::{Expansion, next_name};
use crate::transform::roots;
use crate::{EditDocument, EditError};
use serde_json::{Map, json};
use std::collections::HashSet;
use vbie_schema::types;

/// A new Group named `Group N` in the topmost node's parent, at that node's slot, then the
/// nodes `place`d into it.
pub(crate) fn group(doc: &EditDocument, ids: &[u32]) -> Result<Expansion, EditError> {
    let ids = roots(doc, ids)?;
    let top = ids.iter().copied().max_by_key(|&id| doc.position(id));
    let Some(top) = top else {
        return Err(EditError::BadCommand(
            "group needs at least one node".into(),
        ));
    };
    let parent = existing(doc, top)?.parent_id();
    let index = doc.children(parent).iter().position(|&c| c == top);
    let id = doc.next_id();
    let mut props = Map::new();
    props.insert("name".into(), json!(next_name(doc, "Group")));
    let object = NewObject {
        type_name: Key::Name("Group".into()),
        id: Some(id),
        parent_id: parent,
        props,
        children: Vec::new(),
    };
    Ok(Expansion {
        cmds: vec![
            Command::Create { object, index },
            Command::Place {
                ids,
                parent_id: id,
                index: None,
            },
        ],
        roots: vec![id],
    })
}

/// One `ungroup` per distinct id; for a single Group, its nodes are `place`d right before
/// it in its parent and it is deleted (with its ClipPath and keyframes). Other ids: nothing.
pub(crate) fn ungroup(doc: &EditDocument, ids: &[u32]) -> Result<Expansion, EditError> {
    let mut seen = HashSet::new();
    let mut cmds = Vec::new();
    if let [id] = ids {
        let o = existing(doc, *id)?;
        if o.type_key == types::GROUP {
            if let Some(parent) = o.parent_id() {
                let nodes = doc.children(Some(*id)).into_iter().filter(|&c| {
                    doc.get(c).is_some_and(|c| {
                        matches!(c.type_key, types::GROUP | types::SHAPE | types::IMAGE)
                    })
                });
                cmds.push(Command::Place {
                    ids: nodes.collect(),
                    parent_id: parent,
                    index: doc.children(Some(parent)).iter().position(|c| c == id),
                });
            }
            cmds.push(Command::Delete { id: *id });
        }
    } else {
        // Expanded one at a time: an earlier ungroup may have lifted a later group.
        for &id in ids.iter().filter(|&&id| seen.insert(id)) {
            existing(doc, id)?;
            cmds.push(Command::Ungroup { ids: vec![id] });
        }
    }
    Ok(Expansion {
        cmds,
        roots: Vec::new(),
    })
}

/// Each normalized root, copied without re-expression and pasted into its own parent right
/// above it (sibling index + 1), with fresh ids shared across the roots.
pub(crate) fn duplicate(doc: &EditDocument, ids: &[u32]) -> Result<Expansion, EditError> {
    let objects = clip::copy(doc, &[], ids, false)?;
    let mut next = doc.next_id();
    let mut done: Vec<(u32, usize)> = Vec::new();
    let mut out = Expansion::default();
    for o in &objects {
        let parent = o.id.and_then(|id| doc.get(id)).and_then(|o| o.parent_id());
        let Some(parent) = parent else { continue };
        let siblings = doc.children(Some(parent));
        let at = siblings.iter().position(|&c| Some(c) == o.id).unwrap_or(0);
        // Each copy made earlier below this root in the same parent shifts its slot by one.
        let shift = done.iter().filter(|&&(p, i)| p == parent && i < at).count();
        done.push((parent, at));
        let one = std::slice::from_ref(o);
        let x = clip::paste_from(doc, parent, one, Some(at + shift + 1), &mut next)?;
        out.cmds.extend(x.cmds);
        out.roots.extend(x.roots);
    }
    Ok(out)
}
