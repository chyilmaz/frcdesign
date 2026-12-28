//! Materials with their usual density. Real stock differs by a few percent; a weighed mass on the part is better.

use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Material {
    pub key: &'static str,
    pub name: &'static str,
    /// kg/m³
    pub density: f64,
    /// Default colour in the viewport
    pub color: &'static str,
}

const fn material(key: &'static str, name: &'static str, density: f64, color: &'static str) -> Material {
    Material { key, name, density, color }
}

pub const MATERIALS: &[Material] = &[
    material("aluminium_6061", "Aluminium 6061", 2700.0, "#c3c8ce"),
    material("aluminium_7075", "Aluminium 7075", 2810.0, "#b9bfc8"),
    material("aluminium_5052", "Aluminium 5052", 2680.0, "#c9cdd2"),
    material("steel", "Steel", 7850.0, "#8d939b"),
    material("titanium", "Titanium 6Al-4V", 4430.0, "#a39f98"),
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
