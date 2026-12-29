//! Collisions in motion, why something does not move, and joints for shafts.

use crate::fitting::each;
use crate::{Answer, App, Reply, arg, lock, shape_key};
use frc_engine::drives::{self, Drives, Kind};
use frc_engine::motion::{self, Hit, Plan};
use frc_engine::mounts::Mount;
use frc_engine::pull::{self, Guard, Ray};
use frc_engine::works::Robot;
use frc_engine::{Library, Scene, checks, season, targets};
use frc_geometry::Body;
use frc_model::{Document, Id, JointKind, Transform};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Answers of the last run for pairs of items; only what changed is calculated again
pub(crate) type Last = Mutex<HashMap<u64, Option<Hit>>>;

/// The robot when a movement began, with the project, its revision and the positions
#[derive(Default)]
pub(crate) struct Kept(Mutex<Option<(u64, u64, HashMap<Id, f64>, Arc<Guard>)>>);

/// Belts, chains and ropes with the scene that they are for
pub(crate) type Drawn = Mutex<Option<(u64, u64, Arc<Library>, Arc<Drives>)>>;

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
                "hits": rows, "count": hits.len(), "joints": plan.free(), "unlimited": plan.unlimited, "pairs": plan.pairs.len(), "known": known, "positions": plan.positions(),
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

    /// The robot at `values`, to find what hits when it moves from there
    fn guard(&self, values: HashMap<Id, f64>) -> Arc<Guard> {
        let (document, number, revision) = {
            let p = self.project();
            (p.history.doc().clone(), p.number, p.history.revision())
        };
        if let Some((n, r, v, g)) = &*lock(&self.guard.0) && (*n, *r) == (number, revision) && *v == values {
            return g.clone();
        }
        let (scene, bodies) = self.whole(&document, &values);
        let guard = Arc::new(Guard::new(document, scene, bodies, values.clone()));
        *lock(&self.guard.0) = Some((number, revision, values, guard.clone()));
        guard
    }

    /// Positions of the joints where the item at `path` is as near as possible to the mouse. `point` is on it, and `ray` goes
    /// from the eye through the mouse. With `base`, the positions when the movement began, it stops at the first collision.
    pub(crate) fn pull(&self, args: &Value) -> Answer {
        let (path, point, ray, values): (Vec<Id>, [f64; 3], Ray, _) = (arg(args, "path")?, arg(args, "point")?, arg(args, "ray")?, Self::values(args)?);
        let Some(found) = pull::pull(&self.document(), &path, point, ray, &values) else { return Ok(Reply::Json(Value::Null)) };
        let mut answer = json!(found);
        if !args["base"].is_null() {
            let mut to = values.clone();
            to.extend(&found.values);
            let (reached, stop) = self.guard(arg(args, "base")?).go(&values, &to);
            answer["values"] = json!(found.values.iter().map(|(id, v)| (*id, reached.get(id).copied().unwrap_or(*v))).collect::<HashMap<Id, f64>>());
            answer["stop"] = json!(stop);
        }
        Ok(Reply::Json(answer))
    }

    /// Goes from `values` to `to` and stops at the first collision that is not there at `base`
    pub(crate) fn advance(&self, args: &Value) -> Answer {
        let (values, to): (_, HashMap<Id, f64>) = (Self::values(args)?, arg(args, "to")?);
        let all: HashMap<Id, f64> = values.iter().chain(&to).map(|(id, v)| (*id, *v)).collect();
        let (reached, stop) = self.guard(arg(args, "base")?).go(&values, &all);
        let values: HashMap<Id, f64> = to.iter().map(|(id, v)| (*id, reached.get(id).copied().unwrap_or(*v))).collect();
        Ok(Reply::Json(json!({ "values": values, "stop": stop })))
    }

    /// The positions of all joints that move, also of the ones that a closed chain moves or stops
    pub(crate) fn joint_values(&self, args: &Value) -> Answer {
        let (document, values) = (self.document(), Self::values(args)?);
        let one = |a: &frc_model::Assembly| {
            let settled = a.settled(&values);
            a.joints.iter().filter(|j| j.kind != JointKind::Fixed).map(|j| { let (m, ratio) = a.master(j); (j.id, ratio * settled.get(&m.id).copied().unwrap_or(m.value)) }).collect::<Vec<_>>()
        };
        Ok(Reply::Json(json!({ "values": document.assemblies.iter().flat_map(|a| one(a)).collect::<HashMap<Id, f64>>() })))
    }

    /// What hits at each pose and not in the drawing, and the distance to the field there
    pub(crate) fn check_poses(&self, _args: &Value) -> Answer {
        let (document, guard) = (self.document(), self.guard(HashMap::new()));
        let rows: Vec<Value> = document.poses().into_iter().map(|p| {
            let values: HashMap<Id, f64> = p.values.into_iter().collect();
            let (scene, bodies) = self.whole(&document, &values);
            json!({ "id": p.id, "hits": guard.at(&values), "field": pull::field(&scene, &bodies) })
        }).collect();
        Ok(Reply::Json(json!({ "poses": rows })))
    }

    pub(crate) fn field_distance(&self, args: &Value) -> Answer {
        let (scene, bodies) = self.whole(&self.document(), &Self::values(args)?);
        Ok(Reply::Json(json!(pull::field(&scene, &bodies))))
    }

    /// Belts, chains and ropes for the mass and the parts list; what a part of the project shows is not there twice
    pub(crate) fn add_drives(&self, document: &Document, scene: &mut Scene, bodies: &[Option<Arc<Body>>], values: &HashMap<Id, f64>) {
        if values.is_empty() {
            scene.drives = drives::find(document, &self.library(), scene, bodies, values).all.into_iter().filter(|d| !d.drawn).collect();
        }
    }

    /// Names of the movements of a new project whose belt, chain or rope is not found
    pub(crate) fn lost_bands(&self, document: &Document) -> Vec<String> {
        let (library, values) = (self.library(), HashMap::new());
        let scene = Scene::of(document, &library, &values);
        drives::find(document, &library, &scene, &[], &values).missing.into_iter().map(|m| m.1).collect()
    }

    fn drives_now(&self) -> Arc<Drives> {
        let library = self.library();
        let (document, number, revision) = {
            let p = self.project();
            (p.history.doc().clone(), p.number, p.history.revision())
        };
        if let Some((n, r, l, d)) = &*lock(&self.drives) && (*n, *r) == (number, revision) && Arc::ptr_eq(l, &library) {
            return d.clone();
        }
        let values = HashMap::new();
        let scene = Scene::of(&document, &library, &values);
        let found = Arc::new(drives::find(&document, &library, &scene, &scene.bodies(&self.engine), &values));
        *lock(&self.drives) = Some((number, revision, library, found.clone()));
        found
    }

    /// Belts, chains and ropes with their lines at `values`. With `lines` only the lines, for a movement.
    pub(crate) fn drives(&self, args: &Value) -> Answer {
        let (found, values) = (self.drives_now(), Self::values(args)?);
        let places = if found.all.is_empty() { vec![] } else { Scene::places(&self.document(), &values) };
        let lines: Vec<Value> = found.all.iter().filter(|d| !d.drawn).map(|d| {
            let line = d.line(&places);
            let flat: Vec<f64> = line.points.iter().flatten().map(|v| (v * 1e3).round() / 1e3).collect();
            json!({ "points": flat, "axis": line.axis, "closed": line.closed, "kind": d.kind, "width": if d.kind == Kind::Chain { 3.0 } else { d.width } })
        }).collect();
        let mut answer = json!({ "lines": lines });
        if args["lines"] != true {
            (answer["all"], answer["missing"]) = (json!(found.all), json!(found.missing.iter().map(|m| &m.1).collect::<Vec<_>>()));
        }
        Ok(Reply::Json(answer))
    }

    /// Lines through holes and shafts that two items share: places for the connection that closes a chain. In the coordinates of
    /// `a` in the drawn position, the largest holes first.
    pub(crate) fn shared_axes(&self, args: &Value) -> Answer {
        let ends: [Vec<Id>; 2] = [arg(args, "a")?, arg(args, "b")?];
        let axes = self.with_robot(&json!({}), |r, _| {
            let of = |path: &[Id]| -> Vec<Mount> {
                let leaves = (0..r.scene.leaves.len()).filter(|n| r.scene.leaves[*n].path.starts_with(path));
                leaves.flat_map(|n| r.mounts[n].iter().map(move |m| m.placed(&r.scene.leaves[n].transform))).collect()
            };
            let (a, b) = (of(&ends[0]), of(&ends[1]));
            let mut out: Vec<Mount> = vec![];
            for m in a.iter().filter(|m| b.iter().any(|o| m.same_axis(o, 0.2))) {
                if !out.iter().any(|o| o.same_axis(m, 0.2)) {
                    out.push(*m);
                }
            }
            out.sort_by(|a, b| b.size.total_cmp(&a.size));
            let poses: HashMap<Id, Transform> = r.document.assemblies.iter().flat_map(|a| a.poses(&HashMap::new())).collect();
            let place = ends[0].iter().filter_map(|id| poses.get(id)).fold(Transform::default(), |t, p| t.then_local(p)).inverse();
            out.into_iter().take(20).map(|m| json!({ "origin": place.point(m.middle()), "axis": place.direction(m.frame.z), "size": m.size })).collect::<Vec<_>>()
        })?;
        Ok(Reply::Json(json!({ "axes": axes })))
    }
}
