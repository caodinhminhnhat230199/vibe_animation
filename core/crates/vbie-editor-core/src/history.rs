//! Transactions and the undo/redo history (Calls 10 and 11).

use crate::EditDocument;
use crate::edit::{Undo, revert_step};
use std::collections::{HashSet, VecDeque};

/// Undo steps kept; the oldest is dropped beyond this.
pub(crate) const MAX_STEPS: usize = 200;

/// The undo records of an open transaction.
#[derive(Debug, Default)]
pub(crate) struct Transaction {
    records: Vec<Undo>,
    touched: HashSet<(u32, u16)>,
}

impl Transaction {
    /// Drops an in-place `Prop` record for an `(id, key)` already recorded in place, so
    /// undo restores the value from before the transaction.
    pub(crate) fn push(&mut self, u: Undo) {
        if let Some(k) = u.prop_key()
            && !self.touched.insert(k)
        {
            return;
        }
        self.records.push(u);
    }

    pub(crate) fn into_records(self) -> Vec<Undo> {
        self.records
    }
}

#[derive(Debug, Default)]
pub(crate) struct History {
    undo: VecDeque<Vec<Undo>>,
    redo: Vec<Vec<Undo>>,
}

impl History {
    /// Records a new step: clears redo; an empty step is ignored.
    pub(crate) fn push(&mut self, step: Vec<Undo>) {
        if step.is_empty() {
            return;
        }
        self.redo.clear();
        self.keep(step);
    }

    pub(crate) fn undo_records(&mut self, doc: &mut EditDocument) -> Option<&[Undo]> {
        let step = self.undo.pop_back()?;
        self.redo.push(revert_step(doc, step));
        self.redo.last().map(Vec::as_slice)
    }

    pub(crate) fn redo_records(&mut self, doc: &mut EditDocument) -> Option<&[Undo]> {
        let step = self.redo.pop()?;
        let step = revert_step(doc, step);
        self.keep(step);
        self.undo.back().map(Vec::as_slice)
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn keep(&mut self, step: Vec<Undo>) {
        if self.undo.len() == MAX_STEPS {
            self.undo.pop_front();
        }
        self.undo.push_back(step);
    }
}
