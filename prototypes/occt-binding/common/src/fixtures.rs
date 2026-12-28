use crate::{Boolean, Kernel, Result, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Primitive {
    Box { size: Vec3, at: Vec3 },
    Cylinder { r: f64, h: f64, at: Vec3 },
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Step {
    Edges {
        op: String,
        edges: String,
        value: f64,
    },
    Shape {
        op: Option<String>,
        #[serde(flatten)]
        shape: Primitive,
    },
}

#[derive(Deserialize)]
pub struct Solid {
    pub id: String,
    pub build: Vec<Step>,
    #[serde(default)]
    pub error: bool,
    #[serde(default)]
    pub volume: f64,
    #[serde(default)]
    pub faces: usize,
    #[serde(default)]
    pub edges: usize,
}

#[derive(Deserialize)]
pub struct References {
    pub edges: BTreeMap<String, [String; 2]>,
    pub fillet: Fillet,
    pub variants: Vec<Variant>,
}

#[derive(Deserialize)]
pub struct Fillet {
    pub edge: String,
    pub value: f64,
}

#[derive(Deserialize)]
pub struct Variant {
    pub id: String,
    pub size: Vec3,
    pub hole: Option<Vec3>,
    pub notch: Option<[[f64; 2]; 2]>,
    pub volume: f64,
    pub volume_after_fillet: Option<f64>,
    pub references: BTreeMap<String, Expected>,
}

/// Parts with patterns, mirrored bodies and merged faces
#[derive(Deserialize)]
pub struct Case {
    pub id: String,
    pub edges: BTreeMap<String, [String; 2]>,
    pub variants: Vec<CaseVariant>,
}

#[derive(Deserialize)]
pub struct CaseVariant {
    pub id: String,
    pub steps: Vec<Feature>,
    #[serde(default)]
    pub error: bool,
    #[serde(default)]
    pub volume: f64,
    #[serde(default)]
    pub faces: usize,
    #[serde(default)]
    pub references: BTreeMap<String, Expected>,
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Feature {
    /// The first one starts the body
    Add {
        name: String,
        shape: Primitive,
    },
    Cut {
        name: String,
        shape: Primitive,
    },
    /// Joins the body with its mirrored copy
    Mirror {
        name: String,
        at: Vec3,
        normal: Vec3,
    },
    Merge,
}

#[derive(Deserialize)]
pub struct Expected {
    pub status: String,
    #[serde(default)]
    pub at: Vec<Vec3>,
}

#[derive(Deserialize)]
pub struct Assembly {
    pub root: String,
    pub products: BTreeMap<String, Product>,
    pub expected: ExpectedAssembly,
}

#[derive(Deserialize)]
pub struct Product {
    pub shape: Option<Vec<Step>>,
    #[serde(default)]
    pub children: Vec<Instance>,
}

#[derive(Deserialize, Serialize)]
pub struct Instance {
    pub name: String,
    pub product: String,
    pub at: Vec3,
    pub turn: f64,
}

#[derive(Deserialize)]
pub struct ExpectedAssembly {
    pub instances: usize,
    pub parts: usize,
    pub leaves: Vec<ExpectedLeaf>,
}

#[derive(Deserialize)]
pub struct ExpectedLeaf {
    pub path: Vec<String>,
    pub product: String,
    pub at: Vec3,
    pub turn: f64,
    pub volume: f64,
}

impl ExpectedLeaf {
    /// All parts are symmetric, so the centre of gravity is the centre of the first primitive.
    pub fn center(&self, doc: &Assembly) -> Vec3 {
        let shape = doc.products[&self.product].shape.as_ref().unwrap();
        let c = match &shape[0] {
            Step::Shape { shape: Primitive::Box { size, .. }, .. } => size.map(|v| v / 2.0),
            Step::Shape { shape: Primitive::Cylinder { h, .. }, .. } => [0.0, 0.0, h / 2.0],
            Step::Edges { .. } => unreachable!("a part starts with a primitive"),
        };
        let (s, k) = self.turn.to_radians().sin_cos();
        [self.at[0] + k * c[0] - s * c[1], self.at[1] + s * c[0] + k * c[1], self.at[2] + c[2]]
    }
}

pub fn load<T: serde::de::DeserializeOwned>(path: &Path) -> T {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn primitive<K: Kernel>(p: &Primitive) -> K::Shape {
    match *p {
        Primitive::Box { size, at } => K::cuboid(size, at),
        Primitive::Cylinder { r, h, at } => K::cylinder(r, h, at),
    }
}

pub fn build<K: Kernel>(steps: &[Step]) -> Result<K::Shape> {
    let mut done: Option<K::Shape> = None;
    for step in steps {
        done = Some(match (step, &done) {
            (Step::Shape { shape, .. }, None) => primitive::<K>(shape),
            (Step::Shape { op, shape }, Some(a)) => {
                let op = match op.as_deref() {
                    Some("cut") => Boolean::Cut,
                    Some("union") => Boolean::Union,
                    Some("common") => Boolean::Common,
                    other => return Err(format!("unknown operation {other:?}")),
                };
                K::boolean(op, a, &primitive::<K>(shape))?
            }
            (Step::Edges { op, edges, value }, Some(a)) => {
                assert_eq!(edges, "vertical");
                let mut ids: Vec<u64> = K::faces(a)
                    .iter()
                    .flat_map(|f| &f.edges)
                    .filter(|e| (0..2).all(|i| (e.start[i] - e.end[i]).abs() < 1e-9) && (e.start[2] - e.end[2]).abs() > 1e-9)
                    .map(|e| e.id)
                    .collect();
                ids.sort();
                ids.dedup();
                if op == "fillet" { K::fillet(a, &ids, *value)? } else { K::chamfer(a, &ids, *value)? }
            }
            (Step::Edges { .. }, None) => return Err("no shape before the edge operation".into()),
        });
    }
    done.ok_or("empty build".into())
}

pub fn parts<K: Kernel>(doc: &Assembly) -> Result<Vec<(String, K::Shape)>> {
    doc.products.iter().filter_map(|(n, p)| p.shape.as_ref().map(|s| Ok((n.clone(), build::<K>(s)?)))).collect()
}
