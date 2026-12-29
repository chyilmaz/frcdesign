//! Moves and mates as the window gives them: by the path of an instance and in the coordinates of the robot. The
//! commands of the document work in the coordinates of one assembly.

use crate::{Answer, App, Reply, arg};
use frc_engine::holes::{self, Rim};
use frc_engine::scene::Origin;
use frc_engine::{Scene, screws};
use frc_geometry::Body;
use frc_model::math::{Frame, Vec3, add, dot, length, perpendicular, scale, sub, unit};
use frc_model::{Assembly, Command, Document, Id, Instance, Joint, Source, Transform};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The assembly that has the last instance of a path, its place in the robot, and the place of the instance in it
pub(crate) fn walk<'a>(document: &'a Document, path: &[Id], values: &HashMap<Id, f64>) -> Result<(&'a Assembly, Transform, Transform), String> {
    let mut assembly = document.assembly(document.root).ok_or("the robot assembly is missing")?;
    let mut at = Transform::default();
    let (last, before) = path.split_last().ok_or("choose an instance first")?;
    let gone = "the instance does not exist any more";
    for id in before {
        let pose = *assembly.poses(values).get(id).ok_or(gone)?;
        at = at.then_local(&pose);
        let source = &assembly.instance(*id).ok_or(gone)?.source;
        let frc_model::Source::Assembly { id } = source else { return Err(gone.into()) };
        assembly = document.assembly(*id).ok_or(gone)?;
    }
    let pose = *assembly.poses(values).get(last).ok_or(gone)?;
    Ok((assembly, at, pose))
}

pub(crate) fn placed(frame: &Frame, by: &Transform) -> Frame {
    Frame { origin: by.point(frame.origin), z: by.direction(frame.z), x: by.direction(frame.x) }
}

pub(crate) fn leaf_rims(scene: &Scene, bodies: &[Option<Arc<Body>>], n: usize) -> Vec<Rim> {
    let leaf = &scene.leaves[n];
    let list = bodies[leaf.shape].as_ref().map(|b| holes::rims(&b.solid)).unwrap_or_default();
    list.iter().map(|r| r.placed(&leaf.transform)).collect()
}

impl App {
    /// Puts the end of a hole on the end of another one. The part turns so that its other holes also meet. The points are on
    /// the walls of the holes and the eyes are the places of the camera, all in the coordinates of the robot.
    pub(crate) fn mate_holes(&self, args: &Value) -> Answer {
        let (path, to_path): (Vec<Id>, Vec<Id>) = (arg(args, "path")?, arg(args, "to_path")?);
        let (point, to_point): (Vec3, Vec3) = (arg(args, "point")?, arg(args, "to_point")?);
        let (scene, bodies) = self.whole(&self.document(), &Self::values(args)?);
        let (eye, to_eye): (Vec3, Vec3) = (arg(args, "eye")?, arg(args, "to_eye")?);
        let of = |path: &[Id], point: Vec3, eye: Vec3| -> Result<(Transform, Vec<Rim>, Rim), String> {
            let n = scene.leaves.iter().position(|l| l.path == path).ok_or("the instance does not exist any more")?;
            let all = leaf_rims(&scene, &bodies, n);
            let rim = holes::rim_at(&all, point, eye).ok_or("this is not a complete round hole")?;
            Ok((scene.leaves[n].transform, all, rim))
        };
        let ((own, moving, a), (other, resting, b)) = (of(&path, point, eye)?, of(&to_path, to_point, to_eye)?);
        // Both frames are in the coordinates of the robot. Their X axes keep the present direction as well as possible.
        let frame = Frame { origin: a.center, z: a.out, x: perpendicular(a.out) };
        let x = sub(frame.x, scale(b.out, dot(frame.x, b.out)));
        let to_frame = Frame { origin: b.center, z: b.out, x: unit(x).unwrap_or_else(|| perpendicular(b.out)) };
        let half = Transform::turn([1.0, 0.0, 0.0], std::f64::consts::PI);
        let by = Transform::from_frame(&to_frame).then_local(&half).then_local(&Transform::from_frame(&frame).inverse());
        let moved: Vec<Rim> = moving.iter().map(|r| r.placed(&by)).collect();
        let turn = holes::best_turn(&b, &moved, &resting);
        let state = self.mate_faces(&json!({
            "path": path, "to_path": to_path, "frame": placed(&frame, &own.inverse()), "to_frame": placed(&to_frame, &other.inverse()), "turn": turn.degrees, "values": args["values"],
        }))?;
        let Reply::Json(mut state) = state else { return Ok(state) };
        state["holes"] = json!(turn.others + 1);
        Ok(Reply::Json(state))
    }

    /// Puts a screw and a nut in all holes that continue each other. `paths` limits this to holes of these instances.
    pub(crate) fn add_screws(&self, args: &Value) -> Answer {
        let paths: Vec<Vec<Id>> = if args["paths"].is_null() { vec![] } else { arg(args, "paths")? };
        let document = self.document();
        let (library, (scene, bodies)) = (self.library(), self.whole(&document, &HashMap::new()));
        let fastener = |n: usize| match &scene.shapes[scene.leaves[n].shape].origin {
            Origin::Component(key) => library.get(key).is_some_and(|c| c.category == "fastener"),
            _ => false,
        };
        let shown = |n: &usize| !scene.leaves[*n].hidden;
        let (have, others): (Vec<usize>, Vec<usize>) = (0..scene.leaves.len()).filter(shown).partition(|n| fastener(*n));
        let items: Vec<(usize, Vec<Rim>)> = others.into_iter().map(|n| (n, leaf_rims(&scene, &bodies, n))).collect();
        let (mut commands, mut failed, mut added, mut full) = (vec![], BTreeMap::<String, usize>::new(), 0, 0);
        for stack in holes::stacks(&items) {
            let path = |i: usize| &scene.leaves[stack.items[i]].path;
            if !paths.is_empty() && !(0..stack.items.len()).any(|i| paths.iter().any(|p| path(i).starts_with(p))) {
                continue;
            }
            let there = |n: &usize| {
                let v = sub(scene.leaves[*n].transform.at, stack.head);
                let along = dot(v, stack.out);
                length(sub(v, scale(stack.out, along))) < 0.5 && (-stack.grip - 1.0..=1.0).contains(&along)
            };
            if have.iter().any(there) {
                full += 1;
                continue;
            }
            // Beside the axis, because corners of triangles are often on it. Head and nut need about this space.
            let beside = scale(perpendicular(stack.out), 0.23 * stack.diameter);
            let ends = [stack.diameter, -stack.grip - stack.diameter].map(|v| add(add(stack.head, beside), scale(stack.out, v)));
            let closed = |n: &usize| {
                let leaf = &scene.leaves[*n];
                bodies[leaf.shape].as_ref().is_some_and(|b| holes::blocked(b, &leaf.transform, ends[0], ends[1]))
            };
            if stack.items.iter().any(closed) {
                *failed.entry("a hole has a closed end, or no space for the head or the nut".into()).or_default() += 1;
                continue;
            }
            let choice = match screws::choose(&library, &stack) {
                Ok(c) => c,
                Err(e) => {
                    *failed.entry(e).or_default() += 1;
                    continue;
                }
            };
            // The smallest assembly that has all the parts
            let shared = (0..stack.items.len()).map(|i| path(0).iter().zip(path(i)).take_while(|(a, b)| a == b).count()).min().unwrap_or(0).min(path(0).len() - 1);
            let (assembly, at, _) = walk(&document, &path(0)[..=shared], &HashMap::new())?;
            let end = add(stack.head, scale(stack.out, -stack.grip));
            for (c, origin, z) in [(choice.screw, stack.head, stack.out), (choice.nut, end, scale(stack.out, -1.0))] {
                let place = at.inverse().then_local(&Transform::from_frame(&Frame { origin, z, x: perpendicular(z) }));
                let instance = Instance::new(c.name.clone(), Source::Component { key: c.id.clone(), length: None }, place);
                let joint = Joint::fixed(path(0)[shared], instance.id);
                commands.push(Command::PutInstance { assembly: assembly.id, instance });
                commands.push(Command::PutJoint { assembly: assembly.id, joint });
            }
            added += 1;
        }
        let mut state = if added > 0 { self.run(&Command::Batch { label: format!("Add {added} screws"), commands })? } else { Reply::Json(self.state()) };
        if let Reply::Json(state) = &mut state {
            state["screws"] = json!({ "added": added, "already": full, "failed": failed });
        }
        Ok(state)
    }

    /// `by` is in the coordinates of the robot. All paths must end in the same assembly.
    pub(crate) fn move_items(&self, args: &Value) -> Answer {
        let (paths, by): (Vec<Vec<Id>>, Transform) = (arg(args, "paths")?, arg(args, "by")?);
        let (document, values) = (self.document(), Self::values(args)?);
        let first = paths.first().ok_or("choose an instance first")?;
        if paths.iter().any(|p| p[..p.len().saturating_sub(1)] != first[..first.len().saturating_sub(1)]) {
            return Err("move the instances of one assembly at a time".into());
        }
        let (assembly, at, _) = walk(&document, first, &values)?;
        let by = at.inverse().then_local(&by).then_local(&at);
        self.run(&Command::Move { assembly: assembly.id, instances: paths.iter().filter_map(|p| p.last().copied()).collect(), by, values })
    }

    /// `frame` and `to_frame` are faces in the coordinates of their parts
    pub(crate) fn mate_faces(&self, args: &Value) -> Answer {
        let (path, to_path): (Vec<Id>, Vec<Id>) = (arg(args, "path")?, arg(args, "to_path")?);
        let (frame, to_frame): (Frame, Frame) = (arg(args, "frame")?, arg(args, "to_frame")?);
        let (document, values) = (self.document(), Self::values(args)?);
        let shared = path.iter().zip(&to_path).take_while(|(a, b)| a == b).count();
        let (Some(a), Some(b)) = (path.get(..=shared), to_path.get(..=shared)) else { return Err("choose faces of two different parts".into()) };
        let (assembly, at, pose) = walk(&document, a, &values)?;
        let (_, _, to_pose) = walk(&document, b, &values)?;
        // From the coordinates of the part to the ones of the instance in the shared assembly
        let inside = |path: &[Id], pose: &Transform| -> Result<Transform, String> {
            let (_, part_at, part_pose) = walk(&document, path, &values)?;
            Ok(at.then_local(pose).inverse().then_local(&part_at.then_local(&part_pose)))
        };
        let command = Command::Mate {
            assembly: assembly.id,
            instance: a[shared],
            frame: placed(&frame, &inside(&path, &pose)?),
            to: b[shared],
            to_frame: placed(&to_frame, &inside(&to_path, &to_pose)?),
            offset: args["offset"].as_f64().unwrap_or(0.0),
            turn: args["turn"].as_f64().unwrap_or(0.0),
            flip: args["flip"].as_bool().unwrap_or(false),
            join: args["join"].as_bool().unwrap_or(true),
            values: values.clone(),
        };
        self.run(&command)
    }
}
