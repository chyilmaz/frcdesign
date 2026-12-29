//! The conversation with the assistant and its proposal.

use crate::{Answer, App, Reply, lock, secrets};
use frc_ai::{Event, Outcome, Task};
use frc_model::Document;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub(crate) struct Proposal {
    pub draft: Document,
    /// The project must not have changed since the assistant started
    pub base: u64,
    pub changes: Vec<String>,
    pub problems: Vec<String>,
    /// The MCP client that made it; nothing for the assistant of the window
    pub by: Option<String>,
    /// The draft before each change of an MCP client
    pub before: Vec<Document>,
}

#[derive(Default)]
pub struct Assistant {
    pub(crate) busy: bool,
    /// Requests and answers, for the next request and for the window
    talk: Vec<Value>,
    /// Steps of the present request
    events: Vec<Event>,
    pub(crate) proposal: Option<Proposal>,
    /// What the person decided about the proposal of an MCP client, until the client knows it
    pub(crate) news: Option<&'static str>,
}

impl Assistant {
    pub fn draft(&self) -> Option<Document> {
        self.proposal.as_ref().map(|p| p.draft.clone())
    }

    fn decide(&mut self, decision: &'static str) {
        if self.proposal.take().is_some_and(|p| p.by.is_some()) {
            self.news = Some(decision);
        } else if let Some(last) = self.talk.last_mut() {
            last["decision"] = json!(decision);
        }
    }

    pub fn reject(&mut self) {
        if self.proposal.is_some() {
            self.decide("rejected");
        }
    }

    /// For another project
    pub fn forget(&mut self) {
        (self.talk, self.events, self.proposal, self.news) = (vec![], vec![], None, None);
    }
}

impl App {
    pub(crate) fn assistant_state(&self) -> Value {
        let a = lock(&self.assistant);
        json!({
            "busy": a.busy, "talk": a.talk, "events": a.events,
            "proposal": a.proposal.as_ref().map(|p| json!({ "changes": p.changes, "problems": p.problems, "base": p.base, "by": p.by })),
        })
    }

    /// Starts a request on its own thread; the window follows it with `assistant`
    pub(crate) fn ask(self: &Arc<Self>, args: &Value) -> Answer {
        let request = args["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or("write a request")?.to_owned();
        let settings = lock(&self.settings).clone();
        let usable = settings.providers.iter().filter(|p| p.enabled && !p.model.is_empty() && (p.local || !settings.local_only));
        let providers: Vec<_> = usable.map(|p| (p.clone(), secrets::get(&p.id))).collect();
        if providers.is_empty() {
            return Err("switch on a model provider in the settings first".into());
        }
        let (document, base, number) = {
            let p = self.project();
            (p.history.doc().clone(), p.history.revision(), p.number)
        };
        let mut a = lock(&self.assistant);
        if a.busy {
            return Err("the assistant is still working".into());
        }
        let history = a.talk.iter().rev().take(6).rev();
        let history = history.filter_map(|t| Some((t["request"].as_str()?.into(), t["answer"].as_str().filter(|a| !a.is_empty())?.into()))).collect();
        a.reject();
        (a.busy, a.events) = (true, vec![]);
        a.talk.push(json!({ "request": request }));
        drop(a);
        self.cancel.store(false, Ordering::Relaxed);
        let task = Task {
            request,
            history,
            specialist: args["specialist"].as_str().filter(|s| !s.is_empty()).map(str::to_owned),
            selection: args["selection"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
            memory: settings.memory,
            steps: settings.task_steps,
            tokens: settings.task_tokens,
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let tell = |e: Event| lock(&app.assistant).events.push(e);
            // A fault in this thread must not leave the assistant busy for ever
            let work = || frc_ai::work(&task, &document, &app.library(), &app.engine, &providers, &app.cancel, &tell);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err("internal error of the assistant".into()));
            app.finish(result, base, number);
        });
        Ok(Reply::Json(self.assistant_state()))
    }

    fn finish(&self, result: Result<Outcome, String>, base: u64, number: u64) {
        let error = result.as_ref().err().cloned();
        let here = self.project().number == number;
        let mut a = lock(&self.assistant);
        a.busy = false;
        let events = json!(a.events);
        // Another project was opened during the request, so nobody waits for the answer
        let Some(last) = a.talk.last_mut().filter(|_| here) else { return a.events.clear() };
        last["events"] = events;
        match result {
            Ok(o) => {
                last["answer"] = json!(o.text);
                last["tokens"] = json!(o.tokens);
                last["model"] = json!(o.model);
                last["changes"] = json!(o.changes);
                a.proposal = o.draft.map(|draft| Proposal { draft, base, changes: o.changes, problems: o.new_problems, by: None, before: vec![] });
            }
            Err(e) => last["error"] = json!(e),
        }
        a.events.clear();
        drop(a);
        if let Some(e) = error {
            self.note("error", format!("assistant: {e}"));
        }
    }

    /// Takes the proposal into the project as one step
    pub(crate) fn accept(&self) -> Answer {
        let mut a = lock(&self.assistant);
        let p = a.proposal.as_ref().ok_or("there is no proposal")?;
        let mut project = self.project();
        if project.history.revision() != p.base {
            return Err("the project changed after the request; ask again".into());
        }
        let label = format!("{}: {}", p.by.as_deref().unwrap_or("Assistant"), if p.changes.len() == 1 { p.changes[0].clone() } else { format!("{} changes", p.changes.len()) });
        project.history.commit(label, p.draft.clone()).map_err(|e| e.to_string())?;
        drop(project);
        a.decide("accepted");
        drop(a);
        Ok(Reply::Json(self.state()))
    }
}
