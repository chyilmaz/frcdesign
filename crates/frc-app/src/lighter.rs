//! Pockets that can be made again: the part keeps the pattern and the face, so new holes or other numbers give new pockets.

use crate::{Answer, App, Reply, arg, shape_key, text};
use frc_engine::lighten::{self, Pattern};
use frc_geometry::{Engine, canonical};
use frc_model::math::Vec3;
use frc_model::{Command, Feature, Id, Part};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const FIELD: &str = "pockets";

/// How one step with pockets was made
#[derive(Clone, Serialize, Deserialize)]
struct Made {
    pattern: Pattern,
    /// Middle and direction of the face
    at: Vec3,
    normal: Vec3,
    /// Name of the shape without these pockets
    of: String,
}

fn made(part: &Part) -> BTreeMap<Id, Made> {
    let all: BTreeMap<Id, Made> = part.extra.get(FIELD).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    all.into_iter().filter(|(id, _)| part.feature(*id).is_some()).collect()
}

fn without(part: &Part, id: Id) -> Vec<Feature> {
    part.features.iter().filter(|f| f.id != id).cloned().collect()
}

/// The step with the pockets that were made last
pub(crate) fn newest(part: &Part) -> Option<Id> {
    let all = made(part);
    part.features.iter().rev().map(|f| f.id).find(|id| all.contains_key(id))
}

/// A part with new or changed pockets
pub(crate) struct Lighter {
    pub part: Part,
    pub feature: Id,
    pub count: usize,
    /// Before and after
    pub volume: [f64; 2],
}

pub(crate) fn lighter(engine: &Engine, part: &Part, args: &Value) -> Result<Lighter, String> {
    let mut all = made(part);
    let old: Option<Id> = arg(args, "feature")?;
    let known = old.map(|id| all.get(&id).cloned().ok_or("these pockets were not made with “Make lighter”")).transpose()?;
    let pattern: Pattern = match (&known, args["pattern"].is_null()) {
        (Some(k), true) => k.pattern,
        _ => arg(args, "pattern")?,
    };
    let others = old.map_or_else(|| part.features.clone(), |id| without(part, id));
    let (steps, _) = canonical(&others);
    let body = engine.body(&steps).map_err(text)?;
    let face: Option<usize> = match &known {
        Some(k) => Some(lighten::face_at(&body, k.at, k.normal).ok_or("the face with the pockets is not there any more")?),
        None => arg(args, "face")?,
    };
    let (at, normal) = lighten::place_of(&body, face).ok_or("the part has no flat face for this")?;
    let (kind, count) = lighten::lighten(&body, face, &pattern)?;
    let mut feature = Feature::new(args["name"].as_str().unwrap_or("Pockets"), kind);
    if let Some(f) = old.and_then(|id| part.feature(id)) {
        (feature.id, feature.name) = (f.id, f.name.clone());
    }
    let mut next = part.clone();
    match next.features.iter_mut().find(|f| f.id == feature.id) {
        Some(f) => *f = feature.clone(),
        None => next.features.push(feature.clone()),
    }
    let (now, _) = canonical(&next.features);
    let lighter = engine.body(&now).map_err(text)?;
    if lighter.solid.bodies != body.solid.bodies {
        return Err("the pockets would cut the part in pieces".into());
    }
    all.insert(feature.id, Made { pattern, at, normal, of: shape_key(&steps) });
    next.extra.insert(FIELD.into(), json!(all));
    Ok(Lighter { part: next, feature: feature.id, count, volume: [body.solid.volume, lighter.solid.volume] })
}

impl App {
    /// New pockets, or with `feature` the same ones again with other numbers or after a change of the part
    pub(crate) fn lighten(&self, args: &Value) -> Answer {
        let document = self.document();
        let part = document.part(arg(args, "part")?).ok_or("the part does not exist")?;
        let l = lighter(&self.engine, part, args)?;
        let touched = self.project().history.run(&Command::PutPart { part: l.part, place: None }).map_err(text)?;
        Ok(Reply::Json(json!({ "touched": touched, "state": self.state(), "feature": l.feature, "count": l.count, "volume": l.volume })))
    }

    /// Steps with pockets of a part. `old` is true if the part changed after them.
    pub(crate) fn pockets(&self, args: &Value) -> Answer {
        let document = self.document();
        let part = document.part(arg(args, "part")?).ok_or("the part does not exist")?;
        let one = |(id, m): (Id, Made)| {
            let (steps, _) = canonical(&without(part, id));
            let volume = |features: &[Feature]| self.engine.body(&canonical(features).0).ok().map(|b| b.solid.volume);
            let saved = volume(&part.features).zip(volume(&without(part, id))).map(|(now, full)| 1.0 - now / full);
            json!({ "feature": id, "pattern": m.pattern, "at": m.at, "normal": m.normal, "old": shape_key(&steps) != m.of, "saved": saved })
        };
        Ok(Reply::Json(made(part).into_iter().map(one).collect()))
    }
}
