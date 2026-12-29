//! Bill of materials.

use crate::Library;
use crate::mass::mass_of;
use crate::scene::{Origin, Scene};
use frc_geometry::Body;
use frc_model::Document;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub name: String,
    pub count: usize,
    pub manufacturer: String,
    pub part_number: String,
    pub material: String,
    /// Of one piece
    pub mass_kg: Option<f64>,
    /// Outside dimensions in the coordinates of the part
    pub size_mm: Option<[f64; 3]>,
    /// Made by the team and not bought
    pub made: bool,
    pub url: String,
}

pub fn lines(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>]) -> Vec<Line> {
    let mut count: BTreeMap<usize, usize> = BTreeMap::new();
    for l in &scene.leaves {
        *count.entry(l.shape).or_default() += 1;
    }
    let mut out: Vec<Line> = count
        .into_iter()
        .map(|(shape, count)| {
            let (origin, body) = (&scene.shapes[shape].origin, bodies[shape].as_deref());
            let mass_kg = mass_of(origin, body, document, library);
            let size_mm = body.map(|b| std::array::from_fn(|i| b.solid.high[i] - b.solid.low[i]));
            let empty = Line {
                name: String::new(), count, manufacturer: String::new(), part_number: String::new(), material: String::new(),
                mass_kg, size_mm, made: false, url: String::new(),
            };
            match origin {
                Origin::Part(id) => {
                    let part = document.part(*id).expect("the scene comes from this document");
                    let material = crate::materials::material_of(&part.material).map_or(&*part.material, |m| m.name).into();
                    Line { name: part.name.clone(), material, made: true, ..empty }
                }
                Origin::Component(key) => {
                    let c = library.get(key).expect("the scene comes from this library");
                    Line {
                        name: c.name.clone(), manufacturer: c.manufacturer.clone(), part_number: c.part_number.clone().unwrap_or_default(),
                        url: c.cad_url.clone().unwrap_or_default(), ..empty
                    }
                }
                Origin::Missing(key) => Line { name: format!("{key} (not in the library)"), ..empty },
            }
        })
        .collect();
    for d in &scene.drives {
        let name = d.label();
        if let Some(line) = out.iter_mut().find(|l| l.name == name) {
            line.count += 1;
            continue;
        }
        // A shop is only named for the belt that it has
        let stock = d.stock.as_ref().filter(|s| Some(s.count) == d.count);
        out.push(Line {
            name, count: 1, manufacturer: stock.map_or(String::new(), |s| s.manufacturer.clone()), part_number: String::new(), material: String::new(),
            mass_kg: d.mass_kg, size_mm: None, made: false, url: stock.map_or(String::new(), |s| s.url.clone()),
        });
    }
    out.sort_by(|a, b| (a.made, &a.name).cmp(&(b.made, &b.name)));
    out
}

pub(crate) fn cell(text: &str) -> String {
    // A spreadsheet runs a cell that starts with one of these signs
    let text = if text.starts_with(['=', '+', '-', '@']) { format!("'{text}") } else { text.into() };
    format!("\"{}\"", text.replace('"', "\"\""))
}

pub fn csv(lines: &[Line]) -> String {
    let mut out = String::from("Name,Count,Manufacturer,Part number,Material,Mass each kg,Mass total kg,Size mm,Source,Link\r\n");
    for l in lines {
        let number = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.4}"));
        let size = l.size_mm.map_or(String::new(), |s| s.map(|v| format!("{v:.1}")).join(" x "));
        let row = [
            cell(&l.name), l.count.to_string(), cell(&l.manufacturer), cell(&l.part_number), cell(&l.material), number(l.mass_kg),
            number(l.mass_kg.map(|m| m * l.count as f64)), cell(&size), cell(if l.made { "made" } else { "bought" }), cell(&l.url),
        ];
        out.push_str(&(row.join(",") + "\r\n"));
    }
    out
}
