use std::collections::HashMap;
use vbie_format::{Document, Object};

/// A `Document` plus an id -> flat position map, so commands find objects without scanning.
#[derive(Debug, Clone)]
pub struct EditDocument {
    doc: Document,
    index: HashMap<u32, usize>,
}

impl EditDocument {
    pub fn new(doc: Document) -> Self {
        let index = doc
            .objects
            .iter()
            .enumerate()
            .map(|(i, o)| (o.id(), i))
            .collect();
        Self { doc, index }
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    pub fn get(&self, id: u32) -> Option<&Object> {
        self.position(id).map(|i| &self.doc.objects[i])
    }

    pub fn position(&self, id: u32) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// Max id + 1; 1 when empty.
    pub fn next_id(&self) -> u32 {
        self.index.keys().max().map_or(1, |m| m.saturating_add(1))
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

    // ponytail: insert/remove reindex the tail, O(n) per structural edit; fine below ~10^5 objects
    pub(crate) fn insert(&mut self, at: usize, object: Object) {
        let at = at.min(self.doc.objects.len());
        self.doc.objects.insert(at, object);
        self.reindex(at);
    }

    pub(crate) fn remove(&mut self, at: usize) -> Object {
        let object = self.doc.objects.remove(at);
        self.index.remove(&object.id());
        self.reindex(at);
        object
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
}

#[cfg(test)]
#[path = "doc_tests.rs"]
mod tests;
