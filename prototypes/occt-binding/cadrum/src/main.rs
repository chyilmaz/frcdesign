use cadrum::{DVec3, Edge as CEdge, Solid, Step, Tessellation, WriteAssembly};
use common::fixtures::Assembly;
use common::{Boolean, Edge, Face, Kernel, Leaf, Mesh, Result, Vec3};
use std::collections::HashMap;

struct Cadrum;

fn text(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn pick<'a>(s: &'a Solid, ids: &[u64]) -> Vec<&'a CEdge> {
    s.iter_edge().filter(|e| ids.contains(&e.id())).collect()
}

fn edge(e: &CEdge) -> Edge {
    let line = e.approximation_segments(Tessellation { deflection_angular: 0.002, ..Default::default() });
    let (mut sum, mut length) = (DVec3::ZERO, 0.0);
    for p in line.windows(2) {
        let l = (p[1] - p[0]).length();
        sum += (p[0] + p[1]) / 2.0 * l;
        length += l;
    }
    Edge { id: e.id(), center: (sum / length).to_array(), start: e.start_point().to_array(), end: e.end_point().to_array() }
}

impl Kernel for Cadrum {
    type Shape = Solid;
    const NAME: &'static str = "cadrum";

    fn cuboid(size: Vec3, at: Vec3) -> Solid {
        let at = DVec3::from_array(at);
        Solid::cube(at, at + DVec3::from_array(size))
    }

    fn cylinder(r: f64, h: f64, at: Vec3) -> Solid {
        Solid::cylinder(r, DVec3::Z * h).translate(DVec3::from_array(at))
    }

    fn boolean(op: Boolean, a: &Solid, b: &Solid) -> Result<Solid> {
        match op {
            Boolean::Cut => a - b,
            Boolean::Union => a + b,
            Boolean::Common => a * b,
        }
        .build()
        .map_err(text)
    }

    fn fillet(s: &Solid, edges: &[u64], radius: f64) -> Result<Solid> {
        s.fillet_edges(radius, pick(s, edges)).map_err(text)
    }

    fn chamfer(s: &Solid, edges: &[u64], distance: f64) -> Result<Solid> {
        s.chamfer_edges(distance, pick(s, edges)).map_err(text)
    }

    /// cadrum gives no history for a mirrored copy
    fn mirror(s: &Solid, at: Vec3, normal: Vec3) -> Result<Solid> {
        Ok(s.mirror(DVec3::from_array(at), DVec3::from_array(normal)))
    }

    fn merge(s: &Solid) -> Result<Solid> {
        s.clean().map_err(text)
    }

    fn volume(s: &Solid) -> f64 {
        s.volume()
    }

    fn faces(s: &Solid) -> Vec<Face> {
        s.iter_face()
            .map(|f| Face { id: f.id(), center: f.center().to_array(), edges: f.iter_edge().map(edge).collect() })
            .collect()
    }

    fn history(s: &Solid) -> Vec<[u64; 2]> {
        s.iter_history().collect()
    }

    fn mesh(s: &Solid) -> Result<Mesh> {
        let m = Solid::mesh([s], Tessellation { deflection_linear: 0.1, deflection_angular: 0.35, relative_linear: false })
            .map_err(text)?;
        let flat = |v: &[DVec3]| v.iter().flat_map(|p| p.as_vec3().to_array()).collect();
        Ok(Mesh {
            positions: flat(&m.vertices),
            normals: flat(&m.normals),
            indices: m.indices.iter().map(|&i| i as u32).collect(),
        })
    }

    /// Names and the tree cannot be given to cadrum; every instance becomes a direct child.
    fn write_step(doc: &Assembly, parts: &[(String, Solid)]) -> Result<Vec<u8>> {
        let parts: HashMap<&str, &Solid> = parts.iter().map(|(n, s)| (n.as_str(), s)).collect();
        let solids: Vec<Solid> = doc
            .expected
            .leaves
            .iter()
            .map(|l| parts[l.product.as_str()].shallow().rotate_z(l.turn.to_radians()).translate(DVec3::from_array(l.at)))
            .collect();
        let mut out = vec![];
        Solid::write_step(&solids, &mut out, Step { assembly: WriteAssembly::On, ..Default::default() }).map_err(text)?;
        Ok(out)
    }

    fn read_step(mut data: &[u8]) -> Result<Vec<Leaf>> {
        let solids = Solid::read_step(&mut data, Step::default()).map_err(text)?;
        Ok(solids
            .iter()
            .map(|s| Leaf { path: None, volume: s.volume(), center: s.center().to_array(), geometry: s.id() })
            .collect())
    }
}

fn main() {
    common::run::<Cadrum>()
}
