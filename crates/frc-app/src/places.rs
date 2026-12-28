//! Moves and mates as the window gives them: by the path of an instance and in the coordinates of the robot. The
//! commands of the document work in the coordinates of one assembly.

use crate::{Answer, App, arg};
use frc_model::math::Frame;
use frc_model::{Assembly, Command, Document, Id, Transform};
use serde_json::Value;
use std::collections::HashMap;

/// The assembly that has the last instance of a path, its place in the robot, and the place of the instance in it
fn walk<'a>(document: &'a Document, path: &[Id]) -> Result<(&'a Assembly, Transform, Transform), String> {
    let mut assembly = document.assembly(document.root).ok_or("the robot assembly is missing")?;
    let mut at = Transform::default();
    let (last, before) = path.split_last().ok_or("choose an instance first")?;
    let gone = "the instance does not exist any more";
    for id in before {
        let pose = *assembly.poses(&HashMap::new()).get(id).ok_or(gone)?;
        at = at.then_local(&pose);
        let source = &assembly.instance(*id).ok_or(gone)?.source;
        let frc_model::Source::Assembly { id } = source else { return Err(gone.into()) };
        assembly = document.assembly(*id).ok_or(gone)?;
    }
    let pose = *assembly.poses(&HashMap::new()).get(last).ok_or(gone)?;
    Ok((assembly, at, pose))
}

fn placed(frame: &Frame, by: &Transform) -> Frame {
    Frame { origin: by.point(frame.origin), z: by.direction(frame.z), x: by.direction(frame.x) }
}

impl App {
    /// `by` is in the coordinates of the robot. All paths must end in the same assembly.
    pub(crate) fn move_items(&self, args: &Value) -> Answer {
        let (paths, by): (Vec<Vec<Id>>, Transform) = (arg(args, "paths")?, arg(args, "by")?);
        let document = self.document();
        let first = paths.first().ok_or("choose an instance first")?;
        if paths.iter().any(|p| p[..p.len().saturating_sub(1)] != first[..first.len().saturating_sub(1)]) {
            return Err("move the instances of one assembly at a time".into());
        }
        let (assembly, at, _) = walk(&document, first)?;
        let by = at.inverse().then_local(&by).then_local(&at);
        self.run(&Command::Move { assembly: assembly.id, instances: paths.iter().filter_map(|p| p.last().copied()).collect(), by })
    }

    /// `frame` and `to_frame` are faces in the coordinates of their parts
    pub(crate) fn mate_faces(&self, args: &Value) -> Answer {
        let (path, to_path): (Vec<Id>, Vec<Id>) = (arg(args, "path")?, arg(args, "to_path")?);
        let (frame, to_frame): (Frame, Frame) = (arg(args, "frame")?, arg(args, "to_frame")?);
        let document = self.document();
        let shared = path.iter().zip(&to_path).take_while(|(a, b)| a == b).count();
        let (Some(a), Some(b)) = (path.get(..=shared), to_path.get(..=shared)) else { return Err("choose faces of two different parts".into()) };
        let (assembly, at, pose) = walk(&document, a)?;
        let (_, _, to_pose) = walk(&document, b)?;
        // From the coordinates of the part to the ones of the instance in the shared assembly
        let inside = |path: &[Id], pose: &Transform| -> Result<Transform, String> {
            let (_, part_at, part_pose) = walk(&document, path)?;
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
        };
        self.run(&command)
    }
}
