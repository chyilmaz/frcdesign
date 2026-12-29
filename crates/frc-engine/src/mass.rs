//! Mass and centre of mass of the robot.

use crate::library::{Component, Shape};
use crate::materials::material_of;
use crate::scene::{Aside, Origin, Scene};
use crate::Library;
use frc_geometry::Body;
use frc_model::math::{Vec3, add, scale, sub};
use frc_model::{Document, Id};
use serde::Serialize;
use std::sync::Arc;

#[derive(Clone, Debug, Default, Serialize)]
pub struct MassReport {
    /// Of everything with a known mass, without game pieces and field elements
    pub mass_kg: f64,
    pub center: Vec3,
    /// xx, yy, zz about the centre of mass, in kg m²
    pub inertia: Vec3,
    /// Instances without a mass; the real robot is heavier
    pub unknown: Vec<Id>,
    /// Without batteries and bumpers, which most weight rules do not count
    pub mass_without_battery_kg: f64,
    /// Copper of the wires, without the insulation
    pub wires_kg: f64,
    /// Belts and chains that are not parts of the project
    pub drives_kg: f64,
}

/// kg of one use of a shape
pub fn mass_of(origin: &Origin, body: Option<&Body>, document: &Document, library: &Library) -> Option<f64> {
    let volume = body.map(|b| b.solid.volume * 1e-9);
    match origin {
        Origin::Part(id) => {
            let part = document.part(*id)?;
            part.mass_kg.or_else(|| Some(material_of(&part.material)?.density * volume?))
        }
        Origin::Component(key) => component_mass(library.get(key)?, body),
        Origin::Missing(_) => None,
    }
}

fn component_mass(c: &Component, body: Option<&Body>) -> Option<f64> {
    if !c.has_length() {
        // The shape of a screw or a nut is near the real one, so its documented material gives a mass
        let steel = || matches!(c.shape, Some(Shape::Screw { .. } | Shape::Nut { .. })).then(|| material_of(c.specs.get("material")?.as_str()?)).flatten();
        return c.mass_kg.or_else(|| Some(steel()?.density * body?.solid.volume * 1e-9));
    }
    // Stock is cut to a length. Its documented mass for each metre includes the holes of the stock; without it the
    // documented material and the shape give the mass.
    let solid = &body?.solid;
    if let Some(each_metre) = c.number("linearMassKgPerM") {
        return Some(each_metre * (solid.high[2] - solid.low[2]) / 1000.0);
    }
    let material = c.specs.get("material").and_then(|m| m.as_str())?;
    Some(material_of(material)?.density * solid.volume * 1e-9)
}

pub fn is_battery(origin: &Origin, library: &Library) -> bool {
    matches!(origin, Origin::Component(key) if library.get(key).is_some_and(|c| {
        // Also the names in the parts folder of a team; a plug or a holder of a battery is not one
        let words = c.name.to_lowercase();
        let words: Vec<&str> = words.split(|c: char| !c.is_alphanumeric()).collect();
        let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
        ["power", "electronics"].contains(&&*c.category)
            && has(&["battery", "batarya", "akü"])
            && !has(&["plug", "connector", "cable", "holder", "mount", "strap", "box", "tray", "charger", "fişi", "yuvası", "kablosu", "kayışı", "kutusu", "tutucu"])
    }))
}

pub fn report(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>]) -> MassReport {
    let mut out = MassReport::default();
    let each: Vec<Option<f64>> = scene.shapes.iter().zip(bodies).map(|(s, b)| mass_of(&s.origin, b.as_deref(), document, library)).collect();
    let mut points = vec![];
    for leaf in scene.leaves.iter().filter(|l| l.aside != Some(Aside::Outside)) {
        let Some(m) = each[leaf.shape] else {
            out.unknown.extend(leaf.path.last());
            continue;
        };
        let body = bodies[leaf.shape].as_deref();
        let at = leaf.transform.point(body.map_or([0.0; 3], |b| b.solid.center));
        // Own inertia as the box with the same size, turned with the part; enough for a robot of many parts
        let size = body.map_or([0.0; 3], |b| sub(b.solid.high, b.solid.low));
        let own = [size[1].hypot(size[2]), size[0].hypot(size[2]), size[0].hypot(size[1])].map(|d| m * d * d / 12.0);
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| leaf.transform.direction(a));
        let turned: Vec3 = std::array::from_fn(|k| (0..3).map(|a| axes[a][k].powi(2) * own[a]).sum());
        points.push((m, at, turned));
        out.mass_kg += m;
        if leaf.aside.is_none() && !is_battery(&scene.shapes[leaf.shape].origin, library) {
            out.mass_without_battery_kg += m;
        }
        out.center = add(out.center, scale(at, m));
    }
    for (m, at) in &scene.wires {
        points.push((*m, *at, [0.0; 3]));
        out.mass_kg += m;
        out.mass_without_battery_kg += m;
        out.wires_kg += m;
        out.center = add(out.center, scale(*at, *m));
    }
    for d in &scene.drives {
        let Some(m) = d.mass_kg else { continue };
        points.push((m, d.middle, [0.0; 3]));
        out.mass_kg += m;
        out.mass_without_battery_kg += m;
        out.drives_kg += m;
        out.center = add(out.center, scale(d.middle, m));
    }
    if out.mass_kg > 0.0 {
        out.center = scale(out.center, 1.0 / out.mass_kg);
    }
    for (m, at, own) in points {
        let d = sub(at, out.center);
        let square = d.map(|v| v * v);
        let far = [square[1] + square[2], square[0] + square[2], square[0] + square[1]];
        for k in 0..3 {
            out.inertia[k] += (own[k] + m * far[k]) * 1e-6;
        }
    }
    out
}
