//! Undo and redo over change sets.
//!
//! `History` holds a stack of applied [`ChangeSet`]s and a stack of undone ones. A new command clears the redo stack.
//! Undo restores the exact prior document; redo re-applies the same forward change set, so IDs are stable across both.

use crate::{ChangeSet, Command, Document, Result};

/// The undo/redo stacks for one document.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<ChangeSet>,
    redo: Vec<ChangeSet>,
}

impl History {
    pub fn new() -> Self {
        History::default()
    }

    /// Plans the command, applies it and records it for undo. On a validation error the document is unchanged and nothing
    /// is recorded. An empty change set is not recorded.
    pub fn apply(&mut self, doc: &mut Document, command: Command) -> Result<()> {
        let change = command.plan(doc)?;
        if change.is_empty() {
            return Ok(());
        }
        change.apply(doc);
        self.undo.push(change);
        self.redo.clear();
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the last applied change set. Returns false if there is nothing to undo.
    pub fn undo(&mut self, doc: &mut Document) -> bool {
        match self.undo.pop() {
            Some(change) => {
                change.invert().apply(doc);
                self.redo.push(change);
                true
            }
            None => false,
        }
    }

    /// Re-applies the last undone change set. Returns false if there is nothing to redo.
    pub fn redo(&mut self, doc: &mut Document) -> bool {
        match self.redo.pop() {
            Some(change) => {
                change.apply(doc);
                self.undo.push(change);
                true
            }
            None => false,
        }
    }
}
