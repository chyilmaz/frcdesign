//! Undo and redo. Each step keeps the document before it; unchanged entities are shared, so a step is small.

use crate::{Command, Document, Id, Result};

/// Older steps are forgotten
const LIMIT: usize = 500;

#[derive(Debug, Default)]
pub struct History {
    doc: Document,
    /// Label of a step and the document before it
    undo: Vec<(String, Document)>,
    /// Label of a step and the document after it
    redo: Vec<(String, Document)>,
    /// Goes up with every change, also with undo
    revision: u64,
}

impl History {
    pub fn new(doc: Document) -> Self {
        History { doc, ..Default::default() }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Runs a command and returns the items that it made or changed. On an error nothing changes.
    pub fn run(&mut self, command: &Command) -> Result<Vec<Id>> {
        let (next, touched) = command.apply(&self.doc)?;
        self.commit(command.label(), next)?;
        Ok(touched)
    }

    /// Takes a prepared document as one step
    pub fn commit(&mut self, label: String, next: Document) -> Result<()> {
        next.validate()?;
        if next == self.doc {
            return Ok(());
        }
        self.undo.push((label, std::mem::replace(&mut self.doc, next)));
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
        Ok(())
    }

    /// Changes data in every step that is not a change of the design, for example the link to the server of the team
    pub fn relabel(&mut self, change: impl Fn(&mut Document)) {
        let steps = self.undo.iter_mut().chain(&mut self.redo).map(|(_, d)| d);
        steps.chain([&mut self.doc]).for_each(change);
        self.revision += 1;
    }

    /// Goes back one step and returns its label
    pub fn undo(&mut self) -> Option<String> {
        let (label, before) = self.undo.pop()?;
        self.redo.push((label.clone(), std::mem::replace(&mut self.doc, before)));
        self.revision += 1;
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let (label, after) = self.redo.pop()?;
        self.undo.push((label.clone(), std::mem::replace(&mut self.doc, after)));
        self.revision += 1;
        Some(label)
    }

    /// Labels of the steps that can be undone, oldest first, and of those that can be done again, next first
    pub fn labels(&self) -> (Vec<&str>, Vec<&str>) {
        (self.undo.iter().map(|(l, _)| &**l).collect(), self.redo.iter().rev().map(|(l, _)| &**l).collect())
    }
}
