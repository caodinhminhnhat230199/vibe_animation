//! `place` (Call 7): reparents nodes keeping their world transforms.

use crate::command::{Command, Key};
use crate::compound::Expansion;
use crate::doc::float_or_default;
use crate::transform::{IDENTITY, changes, inverse, mul, roots, world};
use crate::{EditDocument, EditError};
use serde_json::json;
use std::collections::HashSet;
use vbie_runtime::NodeView;

/// Moves the normalized `ids`, in file order, contiguously right before the `index`-th
/// child of `parent` that is not placed (on top without one), then sets `L' = Pn⁻¹·Po·L`.
/// Both parent worlds are read before any move; a parent that is not posed or is singular
/// sets nothing.
pub(crate) fn expand(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    parent: u32,
    index: Option<usize>,
) -> Result<Expansion, EditError> {
    let mut ids = roots(doc, ids)?;
    ids.sort_by_key(|&id| doc.position(id));
    let placed: HashSet<u32> = ids.iter().copied().collect();
    // `siblings` tracks the children of `parent` as each move applies.
    let initial = doc.children(Some(parent));
    let mut siblings = initial.clone();
    let mut rest = siblings.iter().filter(|c| !placed.contains(c));
    let anchor = index.and_then(|i| rest.nth(i).copied());
    let pn_inv = world(doc, nodes, Some(parent)).and_then(inverse);
    let (mut cmds, mut sets) = (Vec::new(), Vec::new());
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
        let (Some(pn_inv), Some(po)) = (pn_inv, world(doc, nodes, o.parent_id())) else {
            continue;
        };
        let r = mul(pn_inv, po);
        for (key, v) in changes(o, r, r[..4] == IDENTITY[..4], &float_or_default)? {
            let key = Key::Number(key);
            sets.push(Command::Set {
                id,
                key,
                value: json!(v),
            });
        }
    }
    if siblings == initial {
        // Every id kept its parent and the order is unchanged: nothing to record.
        return Ok(Expansion::default());
    }
    cmds.extend(sets);
    Ok(Expansion {
        cmds,
        roots: Vec::new(),
    })
}
