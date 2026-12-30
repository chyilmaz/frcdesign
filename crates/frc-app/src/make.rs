//! Requests of the window for makers and templates, see [`frc_engine::make`].

use crate::{Answer, App, Reply, arg, text};
use frc_engine::{bom, make, mass, relief};
use frc_model::{Command, Document, Id, JointKind, Placement, Transform};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

fn given(args: &Value) -> Map<String, Value> {
    args["fields"].as_object().cloned().unwrap_or_default()
}

impl App {
    /// The result alone in an empty project. `open` from 0 to 1 moves every joint between its limits.
    fn draft(&self, args: &Value, wires: bool) -> Result<(Document, HashMap<Id, f64>, make::Made), String> {
        let empty = Document::new("Preview");
        let into = Placement { assembly: empty.root, transform: Transform::default() };
        let made = make::make(&empty, &self.library(), args["id"].as_str().unwrap_or_default(), &given(args), into, None)?;
        let command = if wires { self.wired(&empty, &made)? } else { made.command.clone() };
        let (draft, _) = command.apply(&empty).map_err(|e| e.text())?;
        let open = args["open"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
        let joints = draft.assemblies.iter().flat_map(|a| &a.joints).filter(|j| j.kind != JointKind::Fixed && j.follows.is_none());
        let values = joints.filter_map(|j| Some((j.id, j.value, j.limits?))).map(|(id, start, [low, high])| (id, if args["open"].is_null() { start } else { low + (high - low) * open }));
        let values = values.collect();
        Ok((draft, values, made))
    }

    /// The command with the wires of a robot, in one step for the person
    pub(crate) fn wired(&self, document: &Document, made: &make::Made) -> Result<Command, String> {
        if !made.wired {
            return Ok(made.command.clone());
        }
        let (next, _) = made.command.apply(document).map_err(|e| e.text())?;
        let mut commands = vec![made.command.clone()];
        commands.extend(self.proposal(&next).0.command);
        Ok(Command::Batch { label: made.command.label(), commands })
    }

    pub(crate) fn make_request(&self, name: &str, args: &Value) -> Answer {
        let ok = |v: Value| Ok(Reply::Json(v));
        match name {
            "makers" => ok(json!(make::defs(&self.library()))),
            "make_preview" => {
                let (draft, values, made) = self.draft(args, false)?;
                let moves = !values.is_empty();
                ok(json!({ "scene": self.scene_of(&draft, &values), "info": made.info, "notes": made.notes, "moves": moves }))
            }
            "calculate" => {
                let (info, notes) = make::numbers(&self.library(), args["id"].as_str().unwrap_or_default(), &given(args))?;
                ok(json!({ "info": info, "notes": notes }))
            }
            // Needs all exact shapes, so the window asks for it after the picture
            "make_facts" => {
                let (draft, values, _) = self.draft(args, true)?;
                let (scene, bodies) = self.whole(&draft, &values);
                let library = self.library();
                let m = mass::report(&draft, &library, &scene, &bodies);
                let failed: Vec<&str> = scene.leaves.iter().filter(|l| bodies[l.shape].is_none()).map(|l| &*l.name).collect();
                ok(json!({ "mass_kg": m.mass_kg, "unknown": m.unknown.len(), "failed": failed, "bom": bom::lines(&draft, &library, &scene, &bodies) }))
            }
            "make" => {
                let old: Option<Id> = arg(args, "old")?;
                let document = self.document();
                let assembly = arg::<Option<Id>>(args, "assembly")?.unwrap_or(document.root);
                let transform = arg::<Option<Transform>>(args, "at")?.unwrap_or_default();
                let made = make::make(&document, &self.library(), args["id"].as_str().unwrap_or_default(), &given(args), Placement { assembly, transform }, old)?;
                self.run(&self.wired(&document, &made)?)
            }
            _ => {
                let path: PathBuf = arg(args, "path")?;
                let picture: relief::Picture = arg(args, "picture")?;
                let data = relief::stl(&picture)?;
                crate::write_whole(&path, &data).map_err(text)?;
                ok(json!({ "bytes": data.len() }))
            }
        }
    }
}
