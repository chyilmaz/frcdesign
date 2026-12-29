//! Strength of plates with holes, of frames, and of shafts.

use crate::{Answer, App, Reply, arg, text};
use frc_engine::frame::{self, Loads};
use frc_engine::materials::material_of;
use frc_engine::plate::{self, Side};
use frc_geometry::canonical;
use frc_model::Id;
use serde_json::{Value, json};
use std::time::Instant;

impl App {
    /// Side of a plate with its holes, for the person to choose; with `held`, `loaded` and `force` also the stress
    pub(crate) fn plate_strength(&self, args: &Value) -> Answer {
        let started = Instant::now();
        let id: Id = arg(args, "part")?;
        let document = self.document();
        let part = document.part(id).ok_or("the part does not exist")?;
        let body = self.engine.body(&canonical(&part.features).0).map_err(text)?;
        let side = Side::of(&body)?;
        let mut out = json!({
            "loops": side.loops, "holes": side.holes, "thickness": side.thickness,
            // Of the drawing: the place of the side in the part
            "matrix": [side.x, frc_model::math::cross(side.normal, side.x), side.normal, side.origin],
        });
        if !args["held"].is_null() {
            let material = material_of(&part.material).ok_or("choose a material first")?;
            let (held, loaded): (Vec<usize>, Vec<usize>) = (arg(args, "held")?, arg(args, "loaded")?);
            out["result"] = json!(plate::check(&side, material, &held, &loaded, arg(args, "force")?)?);
        }
        out["ms"] = json!(started.elapsed().as_secs_f64() * 1e3);
        Ok(Reply::Json(out))
    }

    /// Stress in every tube, bar and shaft, with the held parts and the forces of the project
    pub(crate) fn frame_strength(&self, args: &Value) -> Answer {
        let started = Instant::now();
        let loads: Loads = match self.document().extra.get(frame::KEY) {
            Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("loads: {e}"))?,
            None => Loads::default(),
        };
        let mut v = json!(self.with_robot(args, |r, _| frame::check(r, &loads))??);
        v["ms"] = json!(started.elapsed().as_secs_f64() * 1e3);
        Ok(Reply::Json(v))
    }

    /// A shaft with its bearings and gears under a torque in Nm
    pub(crate) fn shaft_strength(&self, args: &Value) -> Answer {
        let path: Vec<Id> = arg(args, "path")?;
        let (torque, key): (f64, String) = (arg(args, "torque_nm")?, arg(args, "material")?);
        let material = material_of(&key).ok_or("choose a material first")?;
        Ok(Reply::Json(json!(self.with_robot(args, |r, _| frame::shaft(r, &path, torque, material))??)))
    }
}
