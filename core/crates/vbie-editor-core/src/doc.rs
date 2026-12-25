use std::collections::HashMap;
use vbie_format::{Document, Object, Value};
use vbie_schema::{DefaultValue, prop_def};

/// A `Document` plus an id -> flat position map, so commands find objects without scanning.
#[derive(Debug, Clone)]
pub struct EditDocument {
    doc: Document,
    index: HashMap<u32, usize>,
    /// The artboard being edited (`Editor::set_active_artboard`); `None` or a deleted one means the first.
    active: Option<u32>,
}

impl EditDocument {
    pub fn new(doc: Document) -> Self {
        let index = doc
            .objects
            .iter()
            .enumerate()
            .map(|(i, o)| (o.id(), i))
            .collect();
        Self {
            doc,
            index,
            active: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub(crate) fn active(&self) -> Option<u32> {
        self.active
    }

    pub(crate) fn set_active(&mut self, id: Option<u32>) {
        self.active = id;
    }

    pub fn get(&self, id: u32) -> Option<&Object> {
        self.position(id).map(|i| &self.doc.objects[i])
    }

    pub fn position(&self, id: u32) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// Max id + 1; 1 when empty. A deleted active artboard keeps its id, which undo makes active again: a new
    /// artboard must not take it over.
    pub fn next_id(&self) -> u32 {
        let ids = self.index.keys().chain(&self.active);
        ids.max().map_or(1, |m| m.saturating_add(1))
    }

    /// Children of `parent` in file order; `None` lists the parentless objects.
    pub fn children(&self, parent: Option<u32>) -> Vec<u32> {
        let objects = &self.doc.objects;
        objects
            .iter()
            .filter(|o| o.parent_id() == parent)
            .map(Object::id)
            .collect()
    }

    /// Ancestors of `id` that exist, nearest first. At most one per object, so a (never
    /// expected) cyclic document cannot loop forever.
    pub fn ancestors(&self, id: u32) -> impl Iterator<Item = &Object> + '_ {
        let mut at = self.get(id);
        std::iter::from_fn(move || {
            at = self.get(at?.parent_id()?);
            at
        })
        .take(self.doc.objects.len())
    }

    // ponytail: insert/remove reindex the tail, O(n) per structural edit; fine below ~10^5 objects
    pub(crate) fn insert(&mut self, at: usize, object: Object) {
        let at = at.min(self.doc.objects.len());
        self.doc.objects.insert(at, object);
        self.reindex(at);
    }

    /// `None` (no change) when `at` is out of range.
    // ponytail: only a wrong inverse record reaches out of range; debug builds stop there,
    // release builds skip the record instead of trapping the WASM editor.
    pub(crate) fn remove(&mut self, at: usize) -> Option<Object> {
        debug_assert!(at < self.doc.objects.len(), "remove {at} out of range");
        if at >= self.doc.objects.len() {
            return None;
        }
        let object = self.doc.objects.remove(at);
        self.index.remove(&object.id());
        self.reindex(at);
        Some(object)
    }

    /// Remove many flat positions in one pass, retaining their original positions for undo.
    pub(crate) fn remove_positions(&mut self, positions: &[usize]) -> Vec<(usize, Object)> {
        let mut selected = vec![false; self.doc.objects.len()];
        for &at in positions {
            if let Some(slot) = selected.get_mut(at) {
                *slot = true;
            }
        }
        let mut removed = Vec::with_capacity(positions.len());
        let mut kept = Vec::with_capacity(self.doc.objects.len().saturating_sub(positions.len()));
        for (at, object) in std::mem::take(&mut self.doc.objects)
            .into_iter()
            .enumerate()
        {
            if selected[at] {
                removed.push((at, object));
            } else {
                kept.push(object);
            }
        }
        self.doc.objects = kept;
        self.rebuild_index();
        removed
    }

    /// Restore objects at their original flat positions in one pass.
    pub(crate) fn insert_positions(&mut self, mut objects: Vec<(usize, Object)>) {
        objects.sort_by_key(|(at, _)| *at);
        let total = self.doc.objects.len() + objects.len();
        let mut old = std::mem::take(&mut self.doc.objects).into_iter();
        let mut incoming = objects.into_iter().peekable();
        let mut merged = Vec::with_capacity(total);
        for at in 0..total {
            if incoming.peek().is_some_and(|(position, _)| *position == at) {
                if let Some((_, object)) = incoming.next() {
                    merged.push(object);
                }
            } else if let Some(object) = old.next() {
                merged.push(object);
            }
        }
        merged.extend(old);
        merged.extend(incoming.map(|(_, object)| object));
        self.doc.objects = merged;
        self.rebuild_index();
    }

    pub(crate) fn object_mut(&mut self, id: u32) -> Option<&mut Object> {
        let i = self.position(id)?;
        self.doc.objects.get_mut(i)
    }

    fn reindex(&mut self, from: usize) {
        for (i, o) in self.doc.objects.iter().enumerate().skip(from) {
            self.index.insert(o.id(), i);
        }
    }

    fn rebuild_index(&mut self) {
        self.index = self
            .doc
            .objects
            .iter()
            .enumerate()
            .map(|(i, object)| (object.id(), i))
            .collect();
    }
}

/// The stored float, else the registry default, else 0.
pub(crate) fn float_or_default(o: &Object, key: u16) -> f32 {
    match (o.get(key), prop_def(key).map(|d| &d.default)) {
        (Some(Value::Float(v)), _) => *v,
        (_, Some(DefaultValue::Float(v))) => *v,
        _ => 0.0,
    }
}

#[cfg(test)]
#[path = "doc_tests.rs"]
mod tests;
