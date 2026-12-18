//! Registry-driven structural validation shared by both readers.

use std::collections::{HashMap, HashSet};

use vbie_schema::{Kind, PROPS, prop_def, props, type_def};

use crate::error::FormatError;
use crate::model::{Document, LoadReport, MAX_OBJECTS, Object, Value};

/// Id-valued properties other than the object's own `id`: `parentId` and references.
fn refs(o: &Object) -> impl Iterator<Item = (u16, u32)> + '_ {
    o.properties.iter().filter_map(|p| match p.value {
        Value::Id(t) if p.key != props::ID => Some((p.key, t)),
        _ => None,
    })
}

fn is_required(key: u16) -> bool {
    prop_def(key).is_some_and(|d| d.required)
}

/// Validates a document built in memory (editors never pass through a reader):
/// object count, float finiteness, then the structural checks of the readers.
pub fn validate(doc: &mut Document) -> Result<LoadReport, FormatError> {
    validate_header(doc)?;
    let mut report = LoadReport::default();
    check(doc, &mut report, &[])?;
    Ok(report)
}

/// Validates a document without cloning or mutating it (editors never pass skipped objects).
pub fn validate_ref(doc: &Document) -> Result<(), FormatError> {
    validate_header(doc)?;
    check_structure(doc)
}

fn validate_header(doc: &Document) -> Result<(), FormatError> {
    if doc.objects.len() > MAX_OBJECTS {
        return Err(FormatError::TooManyObjects(doc.objects.len()));
    }
    for o in &doc.objects {
        for p in &o.properties {
            if matches!(p.value, Value::Float(f) if !f.is_finite()) {
                return Err(FormatError::InvalidNumber {
                    id: o.id(),
                    field: prop_def(p.key).map_or("", |d| d.name),
                });
            }
        }
    }
    Ok(())
}

/// Order: duplicate ids, drop orphans, missing parents/references, cycles, required
/// properties, parent/reference types. Afterwards `doc` is valid.
pub(crate) fn check(
    doc: &mut Document,
    report: &mut LoadReport,
    skipped_ids: &[u32],
) -> Result<(), FormatError> {
    let mut seen = HashSet::with_capacity(doc.objects.len());
    for o in &doc.objects {
        if !seen.insert(o.id()) {
            return Err(FormatError::DuplicateId(o.id()));
        }
    }
    drop_orphans(doc, report, skipped_ids);
    check_structure_inner(doc, !skipped_ids.is_empty())
}

fn check_structure(doc: &Document) -> Result<(), FormatError> {
    let mut seen = HashSet::with_capacity(doc.objects.len());
    for o in &doc.objects {
        if !seen.insert(o.id()) {
            return Err(FormatError::DuplicateId(o.id()));
        }
    }
    check_structure_inner(doc, false)
}

fn check_structure_inner(doc: &Document, _orphans_dropped: bool) -> Result<(), FormatError> {
    let index: HashMap<u32, usize> = doc
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.id(), i))
        .collect();
    let objs = &doc.objects;
    for o in objs {
        if let Some((_, parent_id)) = refs(o).find(|(_, t)| !index.contains_key(t)) {
            return Err(FormatError::MissingParent {
                id: o.id(),
                parent_id,
            });
        }
    }
    check_cycles(objs, &index)?;
    for o in objs {
        for p in PROPS
            .iter()
            .filter(|p| p.required && p.owned_by(o.type_key))
        {
            if o.get(p.key).is_none() {
                return Err(FormatError::MissingProperty {
                    id: o.id(),
                    field: p.name,
                });
            }
        }
    }
    for o in objs {
        check_types(o, objs, &index)?;
    }
    Ok(())
}

fn check_types(
    o: &Object,
    objs: &[Object],
    index: &HashMap<u32, usize>,
) -> Result<(), FormatError> {
    for (key, target) in refs(o) {
        let Some(target_type) = index.get(&target).map(|&i| objs[i].type_key) else {
            continue;
        };
        let (allowed, expected) = if key == props::PARENT_ID {
            match type_def(o.type_key) {
                Some(t) => (t.parents, t.parents_text),
                None => continue,
            }
        } else {
            match prop_def(key) {
                Some(d) => (d.targets, d.targets_text),
                None => continue,
            }
        };
        // A reference with no declared targets accepts any type.
        if (key == props::PARENT_ID || !allowed.is_empty()) && !allowed.contains(&target_type) {
            return Err(FormatError::WrongParentType {
                id: o.id(),
                expected,
            });
        }
    }
    Ok(())
}

/// Drops, transitively and in linear time, objects whose parent or required reference
/// points at a skipped or dropped object; clears optional references to them.
fn drop_orphans(doc: &mut Document, report: &mut LoadReport, skipped_ids: &[u32]) {
    if skipped_ids.is_empty() {
        return;
    }
    // A skipped object's id may collide with a live one; the live object wins.
    let live: HashSet<u32> = doc.objects.iter().map(Object::id).collect();
    let skipped_ids: Vec<u32> = skipped_ids
        .iter()
        .copied()
        .filter(|id| !live.contains(id))
        .collect();
    if skipped_ids.is_empty() {
        return;
    }
    let mut holders: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, o) in doc.objects.iter().enumerate() {
        for (_, target) in refs(o).filter(|(k, _)| is_required(*k)) {
            holders.entry(target).or_default().push(i);
        }
    }
    let mut dead: HashSet<u32> = skipped_ids.iter().copied().collect();
    let mut dropped = vec![false; doc.objects.len()];
    let mut queue = skipped_ids;
    while let Some(id) = queue.pop() {
        for &i in holders.get(&id).map_or(&[][..], Vec::as_slice) {
            if !dropped[i] {
                dropped[i] = true;
                report.dropped_objects += 1;
                let own = doc.objects[i].id();
                dead.insert(own);
                queue.push(own);
            }
        }
    }
    let mut it = dropped.iter();
    doc.objects.retain(|_| !it.next().copied().unwrap_or(false));
    for o in &mut doc.objects {
        o.properties.retain(|p| {
            !(matches!(p.value, Value::Id(t) if dead.contains(&t))
                && prop_def(p.key).is_some_and(|d| d.kind == Kind::Id && !d.required))
        });
    }
}

/// Linear-time cycle detection (every object has at most one parent).
fn check_cycles(objs: &[Object], index: &HashMap<u32, usize>) -> Result<(), FormatError> {
    // 0 = unvisited, 1 = on the current walk, 2 = known acyclic.
    let mut state = vec![0u8; objs.len()];
    for start in 0..objs.len() {
        let mut path = Vec::new();
        let mut cur = Some(start);
        while let Some(i) = cur {
            match state[i] {
                1 => return Err(FormatError::ParentCycle(objs[i].id())),
                2 => break,
                _ => {}
            }
            state[i] = 1;
            path.push(i);
            cur = objs[i].parent_id().and_then(|p| index.get(&p).copied());
        }
        for i in path {
            state[i] = 2;
        }
    }
    Ok(())
}
