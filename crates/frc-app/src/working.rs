//! "Will it work" for the window.

use crate::{Answer, App, Reply};
use frc_engine::works::{self, LIMITS, Limits, Robot};
use serde_json::{Value, json};
use std::time::Instant;

impl App {
    /// All checks for the robot as it is in the document. The numbers can be changed with `set_data`.
    pub(crate) fn works(&self, _args: &Value) -> Answer {
        let started = Instant::now();
        let (document, library) = (self.document(), self.library());
        let (scene, bodies) = self.whole(&document, &Default::default());
        let mounts = self.mounts_in(&document, &library, &scene, &bodies);
        let report = works::check(&Robot { document: &document, library: &library, scene: &scene, bodies: &bodies, mounts: &mounts });
        let own = Limits::of(&document);
        let limits: Vec<Value> = LIMITS
            .iter()
            .map(|l| {
                let mut v = serde_json::to_value(l).unwrap_or_default();
                (v["standard"], v["value"]) = (json!(l.value), json!(own.get(l.key)));
                v
            })
            .collect();
        Ok(Reply::Json(json!({ "issues": report.issues, "checked": report.checked, "limits": limits, "ms": started.elapsed().as_secs_f64() * 1e3 })))
    }
}
