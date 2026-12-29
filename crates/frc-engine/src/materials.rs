//! Materials with their usual density. Real stock differs by a few percent; a weighed mass on the part is better.
//!
//! Stiffness and yield strength are typical published values for the usual temper: 6061-T6, 7075-T6 and 5052-H32 (ASM),
//! ASTM A36, and the minimum of AMS 4928 for titanium. Plastics, prints and laminates differ too much, so they have none.

use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Material {
    pub key: &'static str,
    pub name: &'static str,
    /// kg/m³
    pub density: f64,
    /// Default colour in the viewport
    pub color: &'static str,
    pub stiffness_gpa: Option<f64>,
    pub yield_mpa: Option<f64>,
}

const fn material(key: &'static str, name: &'static str, density: f64, color: &'static str) -> Material {
    Material { key, name, density, color, stiffness_gpa: None, yield_mpa: None }
}

const fn strong(m: Material, stiffness_gpa: f64, yield_mpa: f64) -> Material {
    Material { stiffness_gpa: Some(stiffness_gpa), yield_mpa: Some(yield_mpa), ..m }
}

pub const MATERIALS: &[Material] = &[
    strong(material("aluminium_6061", "Aluminium 6061", 2700.0, "#c3c8ce"), 68.9, 276.0),
    strong(material("aluminium_7075", "Aluminium 7075", 2810.0, "#b9bfc8"), 71.7, 503.0),
    strong(material("aluminium_5052", "Aluminium 5052", 2680.0, "#c9cdd2"), 70.3, 193.0),
    strong(material("steel", "Steel", 7850.0, "#8d939b"), 200.0, 250.0),
    strong(material("titanium", "Titanium 6Al-4V", 4430.0, "#a39f98"), 110.0, 827.0),
    material("polycarbonate", "Polycarbonate", 1200.0, "#a9c8de"),
    material("acetal", "Acetal (Delrin)", 1410.0, "#e9e8e2"),
    material("hdpe", "HDPE", 950.0, "#e4e6e3"),
    material("nylon", "Nylon 6/6", 1140.0, "#e6e1d2"),
    material("pla", "PLA, solid", 1240.0, "#5a6470"),
    material("petg", "PETG, solid", 1270.0, "#4d5b69"),
    material("abs", "ABS, solid", 1040.0, "#4c4f55"),
    material("carbon_plate", "Carbon fibre plate", 1550.0, "#2d3034"),
    material("plywood", "Birch plywood", 680.0, "#cda671"),
    material("rubber", "Rubber", 1200.0, "#33363a"),
];

pub fn material_of(key: &str) -> Option<&'static Material> {
    MATERIALS.iter().find(|m| m.key == key)
}
