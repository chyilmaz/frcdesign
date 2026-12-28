//! Commands, change sets and the transaction boundary.
//!
//! A [`Command`] is a user-intended change. It is validated against the current document **before** any mutation, and it
//! produces a [`ChangeSet`]: a list of reversible [`Edit`]s. A command either produces a complete, valid change set or it
//! returns an error and the document is left unchanged. There is no partial apply. Undo applies the inverse change set;
//! redo re-applies the forward one, so a created part keeps the same ID through undo and redo.

use crate::{Document, Error, Id, Part, Plate, Result};

/// One reversible edit to the part list. Positions are valid against the document the change set was planned on.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Insert { at: usize, part: Part },
    Remove { at: usize, part: Part },
    Replace { at: usize, before: Part, after: Part },
}

impl Edit {
    fn apply(&self, doc: &mut Document) {
        match self {
            Edit::Insert { at, part } => doc.parts.insert(*at, part.clone()),
            Edit::Remove { at, .. } => {
                doc.parts.remove(*at);
            }
            Edit::Replace { at, after, .. } => doc.parts[*at] = after.clone(),
        }
    }

    fn invert(&self) -> Edit {
        match self {
            Edit::Insert { at, part } => Edit::Remove { at: *at, part: part.clone() },
            Edit::Remove { at, part } => Edit::Insert { at: *at, part: part.clone() },
            Edit::Replace { at, before, after } => Edit::Replace { at: *at, before: after.clone(), after: before.clone() },
        }
    }
}

/// A complete, reversible unit of change. It is the single unit used by undo, redo and (later) autosave and AI preview.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChangeSet {
    pub edits: Vec<Edit>,
}

impl ChangeSet {
    /// Applies every edit in order. Infallible: a change set is only built by [`Command::plan`] against the same document.
    pub fn apply(&self, doc: &mut Document) {
        for edit in &self.edits {
            edit.apply(doc);
        }
    }

    /// The inverse change set: the edits reversed in order, each inverted.
    pub fn invert(&self) -> ChangeSet {
        ChangeSet { edits: self.edits.iter().rev().map(Edit::invert).collect() }
    }

    /// True for a change set that changes nothing.
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }
}

/// A user-intended change to the document.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Add a new plate part at the end of the list.
    CreatePlate { name: String, plate: Plate },
    /// Replace the dimensions of an existing plate. Unknown fields of the plate stay.
    UpdatePlate { id: Id, plate: Plate },
    /// Change the name of a part.
    Rename { id: Id, name: String },
    /// Remove a part.
    DeletePart { id: Id },
}

impl Command {
    /// Validates the command against `doc` and returns the change set it would make. Does **not** mutate `doc`. On any
    /// error the document is unchanged.
    pub fn plan(&self, doc: &Document) -> Result<ChangeSet> {
        let edits = match self {
            Command::CreatePlate { name, plate } => {
                plate.validate()?;
                let part = Part::plate(name.clone(), plate.clone());
                part.validate()?;
                vec![Edit::Insert { at: doc.parts.len(), part }]
            }
            Command::UpdatePlate { id, plate } => {
                plate.validate()?;
                let at = doc.index_of(*id).ok_or(Error::NotFound(*id))?;
                let before = doc.parts[at].clone();
                let mut after = before.clone();
                after.plate = plate.clone();
                after.plate.extra = before.plate.extra.clone();
                after.plate.extra.extend(plate.extra.clone());
                after.validate()?;
                vec![Edit::Replace { at, before, after }]
            }
            Command::Rename { id, name } => {
                let at = doc.index_of(*id).ok_or(Error::NotFound(*id))?;
                let before = doc.parts[at].clone();
                let mut after = before.clone();
                after.name = name.clone();
                after.validate()?;
                vec![Edit::Replace { at, before, after }]
            }
            Command::DeletePart { id } => {
                let at = doc.index_of(*id).ok_or(Error::NotFound(*id))?;
                let part = doc.parts[at].clone();
                vec![Edit::Remove { at, part }]
            }
        };
        Ok(ChangeSet { edits })
    }
}
