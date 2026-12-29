//! Collisions in motion, why something does not move, and joints for shafts.

use crate::fitting::each;
use crate::{Answer, App, Reply, arg, lock, shape_key};
use frc_engine::motion::{self, Hit, Plan};
use frc_engine::works::Robot;
use frc_engine::{checks, season, targets};
use frc_model::Id;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;
use std::time::Instant;

/// Answers of the last run for pairs of items; only what changed is calculated again
pub(crate) type Last = Mutex<HashMap<u64, Option<Hit>>>;

/// More rows help nobody
const SHOWN: usize = 200;

impl App {
    /// Everything that the checks of a robot need, at the positions `values`
    pub(crate) fn with_robot<T>(&self, args: &Value, work: impl FnOnce(&Robot, &HashMap<Id, f64>) -> T) -> Result<T, String> {
        let values = Self::values(args)?;
        let (document, library) = (self.document(), self.library());
        let (scene, bodies) = self.whole(&document, &values);
        let mounts = self.mounts_in(&document, &library, &scene, &bodies);
        Ok(work(&Robot { document: &document, library: &library, scene: &scene, bodies: &bodies, mounts: &mounts }, &values))
    }

    /// Which items hit each other anywhere between the limits of the joints
    pub(crate) fn collisions(&self, args: &Value) -> Answer {
        let started = Instant::now();
        let answer = self.with_robot(args, |robot, values| {
            let plan = Plan::of(robot, values);
            let shapes: Vec<u64> = robot.scene.shapes.iter().map(|s| {
                let mut h = DefaultHasher::new();
                shape_key(&s.steps).hash(&mut h);
                h.finish()
            }).collect();
            let keys: Vec<u64> = plan.pairs.iter().map(|p| plan.key(p, &shapes)).collect();
            let old = std::mem::take(&mut *lock(&self.motion));
            let known = keys.iter().filter(|k| old.contains_key(k)).count();
            let found = each(plan.pairs.len(), |n| old.get(&keys[n]).cloned().unwrap_or_else(|| plan.examine(&plan.pairs[n])));
            let mut hits: Vec<(usize, &Hit)> = found.iter().enumerate().filter_map(|(n, h)| Some((n, h.as_ref()?))).collect();
            hits.sort_by(|a, b| a.1.way.total_cmp(&b.1.way));
            let leaf = |n: usize| &robot.scene.leaves[n];
            let rows: Vec<Value> = hits.iter().take(SHOWN).map(|(n, h)| {
                let p = &plan.pairs[*n];
                let mut v = serde_json::to_value(h).unwrap_or_default();
                (v["names"], v["paths"]) = (json!([leaf(p.a).name, leaf(p.b).name]), json!([leaf(p.a).path, leaf(p.b).path]));
                v
            }).collect();
            let answer = json!({
                "hits": rows, "count": hits.len(), "joints": plan.free, "unlimited": plan.unlimited, "pairs": plan.pairs.len(), "known": known, "positions": plan.positions(),
                "ms": started.elapsed().as_secs_f64() * 1e3,
            });
            *lock(&self.motion) = keys.into_iter().zip(found).collect();
            answer
        })?;
        Ok(Reply::Json(answer))
    }

    /// Places of the field and of the team, with the positions of the joints that reach them. `path` is the tool, or nothing for
    /// every part that moves.
    pub(crate) fn targets(&self, args: &Value) -> Answer {
        let started = Instant::now();
        let tool: Option<Vec<Id>> = if args["path"].is_null() { None } else { Some(arg(args, "path")?) };
        let v = self.with_robot(args, |r, v| {
            let season = r.document.season.and_then(season::season);
            let zone = season.and_then(|s| s.bumper_zone_in).map(|z| z.map(|v| v * 25.4));
            targets::reach(r, v, tool.as_deref(), &checks::extent(r.scene, r.bodies, zone))
        })?;
        Ok(Reply::Json(json!({ "targets": v?, "ms": started.elapsed().as_secs_f64() * 1e3 })))
    }

    /// What holds the item at `path`
    pub(crate) fn why(&self, args: &Value) -> Answer {
        let path: Vec<Id> = arg(args, "path")?;
        Ok(Reply::Json(json!({ "reasons": self.with_robot(args, |r, v| motion::why(r, &path, v))? })))
    }

    /// Joints for shafts that are in bearings and do not turn yet
    pub(crate) fn suggest_joints(&self, _args: &Value) -> Answer {
        Ok(Reply::Json(json!({ "joints": self.with_robot(&json!({}), |r, _| motion::suggest(r))? })))
    }
}
