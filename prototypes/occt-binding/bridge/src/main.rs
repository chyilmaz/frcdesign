use common::fixtures::Assembly;
use common::{Boolean, Edge, Face, Kernel, Leaf, Mesh, Result, Vec3};
use cxx::UniquePtr;
use std::collections::HashMap;

#[cxx::bridge(namespace = "frc")]
mod ffi {
    struct EdgeInfo {
        face: u64,
        face_center: [f64; 3],
        id: u64,
        center: [f64; 3],
        start: [f64; 3],
        end: [f64; 3],
    }

    struct LeafInfo {
        /// Instance names, separated by U+001F
        path: String,
        product: String,
        volume: f64,
        center: [f64; 3],
        geometry: u64,
    }

    struct MeshData {
        positions: Vec<f32>,
        normals: Vec<f32>,
        indices: Vec<u32>,
    }

    unsafe extern "C++" {
        include!("bridge.h");

        type Shape;
        fn cuboid(size: [f64; 3], at: [f64; 3]) -> Result<UniquePtr<Shape>>;
        fn cylinder(r: f64, h: f64, at: [f64; 3]) -> Result<UniquePtr<Shape>>;
        fn boolean(op: u8, a: &Shape, b: &Shape) -> Result<UniquePtr<Shape>>;
        fn fillet(s: &Shape, edges: &[u64], radius: f64) -> Result<UniquePtr<Shape>>;
        fn chamfer(s: &Shape, edges: &[u64], distance: f64) -> Result<UniquePtr<Shape>>;
        fn mirror(s: &Shape, at: [f64; 3], normal: [f64; 3]) -> Result<UniquePtr<Shape>>;
        fn merge(s: &Shape) -> Result<UniquePtr<Shape>>;
        fn volume(s: &Shape) -> f64;
        fn edges(s: &Shape) -> Vec<EdgeInfo>;
        fn history(s: &Shape) -> Vec<u64>;
        fn mesh(s: &Shape, linear: f64, angular: f64) -> Result<MeshData>;

        type Document;
        fn document() -> Result<UniquePtr<Document>>;
        fn add_part(self: Pin<&mut Document>, name: &str, s: &Shape) -> Result<usize>;
        fn add_assembly(self: Pin<&mut Document>, name: &str) -> Result<usize>;
        fn add_child(self: Pin<&mut Document>, parent: usize, child: usize, name: &str, at: [f64; 3], turn: f64) -> Result<()>;
        fn write_step(self: Pin<&mut Document>) -> Result<Vec<u8>>;
        fn read_step(self: Pin<&mut Document>, data: &[u8]) -> Result<()>;
        fn leaves(self: &Document) -> Result<Vec<LeafInfo>>;
    }
}

struct Bridge;

fn text(e: cxx::Exception) -> String {
    e.what().to_owned()
}

impl Kernel for Bridge {
    type Shape = UniquePtr<ffi::Shape>;
    const NAME: &'static str = "bridge";

    fn cuboid(size: Vec3, at: Vec3) -> Self::Shape {
        ffi::cuboid(size, at).unwrap()
    }

    fn cylinder(r: f64, h: f64, at: Vec3) -> Self::Shape {
        ffi::cylinder(r, h, at).unwrap()
    }

    fn boolean(op: Boolean, a: &Self::Shape, b: &Self::Shape) -> Result<Self::Shape> {
        ffi::boolean(op as u8, a, b).map_err(text)
    }

    fn fillet(s: &Self::Shape, edges: &[u64], radius: f64) -> Result<Self::Shape> {
        ffi::fillet(s, edges, radius).map_err(text)
    }

    fn chamfer(s: &Self::Shape, edges: &[u64], distance: f64) -> Result<Self::Shape> {
        ffi::chamfer(s, edges, distance).map_err(text)
    }

    fn mirror(s: &Self::Shape, at: Vec3, normal: Vec3) -> Result<Self::Shape> {
        ffi::mirror(s, at, normal).map_err(text)
    }

    fn merge(s: &Self::Shape) -> Result<Self::Shape> {
        ffi::merge(s).map_err(text)
    }

    fn volume(s: &Self::Shape) -> f64 {
        ffi::volume(s)
    }

    fn faces(s: &Self::Shape) -> Vec<Face> {
        let mut out: Vec<Face> = vec![];
        for e in ffi::edges(s) {
            if out.last().is_none_or(|f| f.id != e.face) {
                out.push(Face { id: e.face, center: e.face_center, edges: vec![] });
            }
            out.last_mut().unwrap().edges.push(Edge { id: e.id, center: e.center, start: e.start, end: e.end });
        }
        out
    }

    fn history(s: &Self::Shape) -> Vec<[u64; 2]> {
        ffi::history(s).as_chunks().0.to_vec()
    }

    fn mesh(s: &Self::Shape) -> Result<Mesh> {
        let m = ffi::mesh(s, 0.1, 0.35).map_err(text)?;
        Ok(Mesh { positions: m.positions, normals: m.normals, indices: m.indices })
    }

    fn write_step(doc: &Assembly, parts: &[(String, Self::Shape)]) -> Result<Vec<u8>> {
        let mut out = ffi::document().map_err(text)?;
        let mut ids = HashMap::new();
        for (name, shape) in parts {
            ids.insert(name.as_str(), out.pin_mut().add_part(name, shape).map_err(text)?);
        }
        for name in doc.products.keys().filter(|n| doc.products[*n].shape.is_none()) {
            ids.insert(name, out.pin_mut().add_assembly(name).map_err(text)?);
        }
        for (name, p) in &doc.products {
            for c in &p.children {
                let (parent, child) = (ids[name.as_str()], ids[c.product.as_str()]);
                out.pin_mut().add_child(parent, child, &c.name, c.at, c.turn.to_radians()).map_err(text)?;
            }
        }
        out.pin_mut().write_step().map_err(text)
    }

    fn read_step(data: &[u8]) -> Result<Vec<Leaf>> {
        let mut doc = ffi::document().map_err(text)?;
        doc.pin_mut().read_step(data).map_err(text)?;
        let leaves = doc.leaves().map_err(text)?;
        let path = |p: &str| p.split('\u{1f}').map(str::to_owned).collect();
        Ok(leaves
            .into_iter()
            .map(|l| Leaf { path: Some(path(&l.path)), volume: l.volume, center: l.center, geometry: l.geometry })
            .collect())
    }
}

fn main() {
    common::run::<Bridge>()
}
