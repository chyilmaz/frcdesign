//! Wires of the robot for the window.

use crate::{Answer, App, Reply};
use frc_engine::checks::Finding;
use frc_engine::season::{self, Season};
use frc_engine::wires::{self, Length};
use frc_engine::wiring::{self, check, devices, list, routes::holes::feature};
use frc_engine::Scene;
use frc_geometry::Body;
use frc_model::{Command, Document};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

type Bodies = [Option<Arc<Body>>];

impl App {
    pub(crate) fn wire_lengths(&self, document: &Document, bodies: &Bodies) -> Vec<Length> {
        let library = self.library();
        wires::lengths(document, &library, &self.routes.routes(document, &library, bodies))
    }

    /// Copper of the wires for the mass of the robot
    pub(crate) fn add_wires(&self, document: &Document, scene: &mut Scene, bodies: &Bodies) {
        if !document.wires.is_empty() {
            let routes = self.routes.routes(document, &self.library(), bodies);
            scene.wires = list::masses(document, &self.wire_lengths(document, bodies), |w| routes.middle(w));
        }
    }

    pub(crate) fn wire_checks(&self, document: &Document, scene: &Scene, bodies: &Bodies, season: Option<&Season>) -> (Vec<Length>, Vec<Finding>) {
        if document.wires.is_empty() {
            return (vec![], vec![]);
        }
        let library = self.library();
        let routes = self.routes.routes(document, &library, bodies);
        let lengths = wires::lengths(document, &library, &routes);
        let found = devices::find(document, &library, scene, bodies);
        let missing = wiring::propose(document, &found, season).missing;
        let findings = check::check(document, &found, &routes, &lengths, &missing, season.map(|s| s.year));
        (lengths, findings)
    }

    /// The lines of all wires with the joints at `values`
    pub(crate) fn wires(&self, args: &Value) -> Answer {
        let document = self.document();
        let values = Self::values(args)?;
        let library = self.library();
        let bodies = if document.wires.is_empty() { vec![] } else { Scene::of(&document, &library, &HashMap::new()).bodies(&self.engine) };
        let routes = self.routes.routes(&document, &library, &bodies);
        let (clips, grommets) = routes.marks(&document, &values);
        Ok(Reply::Json(json!({ "wires": routes.drawn(&document, &values), "clips": clips, "grommets": grommets, "lost": routes.lost, "ms": routes.ms, "spots": routes.spots,
            "why": routes.why })))
    }

    /// Holes in the plates of the team that make the wires shorter, and the command that cuts them
    pub(crate) fn wire_holes(&self, args: &Value) -> Answer {
        let wall = args["wall"].as_f64().filter(|w| (0.0..=10.0).contains(w)).ok_or("the wall of the grommet must be from 0 to 10 mm")?;
        let document = self.document();
        let library = self.library();
        let bodies = Scene::of(&document, &library, &HashMap::new()).bodies(&self.engine);
        let found = self.routes.holes(&document, &library, &bodies, wall);
        let commands: Vec<Command> = found.holes.iter().map(|h| Command::PutFeature { part: h.part, feature: feature(h), at: None }).collect();
        let command = (!commands.is_empty()).then(|| Command::Batch { label: "Cut holes for cables".into(), commands });
        Ok(Reply::Json(json!({ "found": found, "command": command })))
    }

    pub(crate) fn proposal(&self, document: &Document) -> (wiring::Proposal, Vec<devices::Device>) {
        let library = self.library();
        let scene = Scene::of(document, &library, &HashMap::new());
        let bodies = scene.bodies(&self.engine);
        let found = devices::find(document, &library, &scene, &bodies);
        let season = document.season.and_then(season::season);
        (wiring::propose(document, &found, season.as_ref()), found)
    }

    /// The person accepts the command of the proposal with `run`
    pub(crate) fn propose_wires(&self) -> Answer {
        let (proposal, found) = self.proposal(&self.document());
        Ok(Reply::Json(json!({ "proposal": proposal, "found": found })))
    }
}
