//! Bumpers that fit the frame, for the rules of the season.

use crate::{Answer, App};
use frc_engine::{checks, make, season};
use frc_model::{Command, Document, Id, Placement, Source, Transform};
use serde_json::{Map, Value, json};

/// The assembly of the maker of bumpers and its instance in the robot
fn made(d: &Document) -> Option<(Id, &frc_model::Instance)> {
    let root = d.assembly(d.root)?;
    root.instances.iter().find_map(|i| match i.source {
        Source::Assembly { id } if make::record_of(d, id).is_some_and(|r| r["id"] == "bumper") => Some((id, &**i)),
        _ => None,
    })
}

impl App {
    /// Draws bumpers around the frame, or changes the ones that are there. `team` is the number on them.
    pub(crate) fn fit_bumpers(&self, args: &Value) -> Answer {
        let document = self.document();
        let (scene, bodies) = self.whole(&document, &Default::default());
        let zone = season::chosen(&document).and_then(|s| s.zone()).unwrap_or([63.5, 146.05]);
        let extent = checks::extent(&scene, &bodies, Some(zone));
        if extent.frame.len() < 3 {
            return Err("nothing is in the bumper zone, so there is no frame for the bumpers".into());
        }
        let range = |k: usize| extent.frame.iter().map(|p| p[k]).fold([f64::MAX, f64::MIN], |[l, h], v| [l.min(v), h.max(v)]);
        let ([x0, x1], [y0, y1]) = (range(0), range(1));
        let old = made(&document);
        let mut fields: Map<String, Value> = old.and_then(|(id, _)| make::record_of(&document, id)?["values"].as_object().cloned()).unwrap_or_default();
        // A tenth of a millimetre is enough for plywood
        let size = |v: f64| json!((v * 10.0).round() / 10.0);
        fields.extend([("l".to_owned(), size(x1 - x0)), ("w".into(), size(y1 - y0))]);
        let height = fields.get("h").and_then(Value::as_f64).unwrap_or(114.3).max(zone[1] - zone[0]);
        // The bumper fills the zone with the same rest above and below
        fields.extend([("h".to_owned(), json!(height)), ("low".into(), size((zone[0] + zone[1] - height) / 2.0))]);
        if let Some(team) = args["team"].as_str().filter(|t| !t.is_empty()) {
            fields.insert("team".into(), json!(team));
        }
        let transform = Transform::translation([(x0 + x1) / 2.0, (y0 + y1) / 2.0, extent.low[2]]);
        let made = make::make(&document, &self.library(), "bumper", &fields, Placement { assembly: document.root, transform }, old.map(|o| o.0))?;
        let mut commands = vec![made.command];
        if let Some((_, i)) = old {
            commands.push(Command::PutInstance { assembly: document.root, instance: frc_model::Instance { transform, ..i.clone() } });
        }
        self.run(&Command::Batch { label: "Fit bumpers".into(), commands })
    }
}
