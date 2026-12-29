//! The proposal of an MCP client in the mode "ask me": a draft that goes into the project when the person accepts it.

use crate::{Answer, App, Reply, lock};
use frc_model::Document;
use serde_json::{Value, json};

pub(crate) struct Proposal {
    pub draft: Document,
    /// The project must not have changed since the draft started
    pub base: u64,
    pub changes: Vec<String>,
    /// The client that made it
    pub by: String,
    /// The draft before each change
    pub before: Vec<Document>,
}

#[derive(Default)]
pub struct Assistant {
    pub(crate) proposal: Option<Proposal>,
    /// What the person decided about the last proposal, until the client knows it
    pub(crate) news: Option<&'static str>,
}

impl Assistant {
    pub fn draft(&self) -> Option<Document> {
        self.proposal.as_ref().map(|p| p.draft.clone())
    }

    fn decide(&mut self, decision: &'static str) {
        if self.proposal.take().is_some() {
            self.news = Some(decision);
        }
    }

    pub fn reject(&mut self) {
        self.decide("rejected");
    }

    /// For another project
    pub fn forget(&mut self) {
        (self.proposal, self.news) = (None, None);
    }
}

impl App {
    pub(crate) fn assistant_state(&self) -> Value {
        json!({ "proposal": lock(&self.assistant).proposal.as_ref().map(|p| json!({ "changes": p.changes, "base": p.base, "by": p.by })) })
    }

    /// Takes the proposal into the project as one step
    pub(crate) fn accept(&self) -> Answer {
        let mut a = lock(&self.assistant);
        let p = a.proposal.as_ref().ok_or("there is no proposal")?;
        let mut project = self.project();
        if project.history.revision() != p.base {
            return Err("the project changed after the request; ask again".into());
        }
        let label = format!("{}: {}", p.by, if p.changes.len() == 1 { p.changes[0].clone() } else { format!("{} changes", p.changes.len()) });
        project.history.commit(label, p.draft.clone()).map_err(|e| e.to_string())?;
        drop(project);
        a.decide("accepted");
        drop(a);
        Ok(Reply::Json(self.state()))
    }
}
