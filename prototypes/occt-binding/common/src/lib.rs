//! Checks that are the same for both OCCT bindings. Each binding implements [`Kernel`] and calls [`run`].

pub mod checks;
pub mod fixtures;
pub mod process;
pub mod protocol;
pub mod rebuild;

pub type Vec3 = [f64; 3];
pub type Result<T> = std::result::Result<T, String>;

pub struct Edge {
    pub id: u64,
    /// Centre of gravity of the curve
    pub center: Vec3,
    pub start: Vec3,
    pub end: Vec3,
}

pub struct Face {
    pub id: u64,
    pub center: Vec3,
    pub edges: Vec<Edge>,
}

#[derive(Default)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
}

impl Mesh {
    /// Positions, normals, indices; little-endian, 4 bytes each
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.positions.iter().chain(&self.normals).flat_map(|v| v.to_le_bytes()));
        out.extend(self.indices.iter().flat_map(|v| v.to_le_bytes()));
    }

    /// Reverse of [`write`](Mesh::write); `None` if the length does not agree
    pub fn read(data: &[u8], size: protocol::MeshSize) -> Option<Mesh> {
        let (words, rest) = data.as_chunks::<4>();
        let floats = size.vertices.checked_mul(6)?;
        let total = size.triangles.checked_mul(3)?.checked_add(floats)?;
        if !rest.is_empty() || words.len() != total {
            return None;
        }
        let (positions, rest) = words.split_at(floats / 2);
        let (normals, indices) = rest.split_at(floats / 2);
        let float = |w: &[[u8; 4]]| w.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let indices = indices.iter().map(|b| u32::from_le_bytes(*b)).collect();
        Some(Mesh { positions: float(positions), normals: float(normals), indices })
    }
}

/// One part in a STEP file
pub struct Leaf {
    /// Instance names from the root, or `None` when the binding cannot read them
    pub path: Option<Vec<String>>,
    pub volume: f64,
    pub center: Vec3,
    /// Equal for instances that share their geometry
    pub geometry: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Boolean {
    Cut,
    Union,
    Common,
}

pub trait Kernel {
    type Shape;
    const NAME: &'static str;

    fn cuboid(size: Vec3, at: Vec3) -> Self::Shape;
    fn cylinder(r: f64, h: f64, at: Vec3) -> Self::Shape;
    /// Box from `at` along the axes, with checks of the input and of the result
    fn build_box(_size: Vec3, _at: Vec3) -> Result<Self::Shape> {
        Err("this binding has no build_box".into())
    }
    /// Exact measures; the faces are in the order of the triangles of [`mesh`](Kernel::mesh), which must run first
    fn inspect(_shape: &Self::Shape) -> Result<protocol::Solid> {
        Err("this binding has no inspect".into())
    }
    fn boolean(op: Boolean, a: &Self::Shape, b: &Self::Shape) -> Result<Self::Shape>;
    fn fillet(shape: &Self::Shape, edges: &[u64], radius: f64) -> Result<Self::Shape>;
    fn chamfer(shape: &Self::Shape, edges: &[u64], distance: f64) -> Result<Self::Shape>;
    /// Mirrored copy; the plane goes through `at`
    fn mirror(shape: &Self::Shape, at: Vec3, normal: Vec3) -> Result<Self::Shape>;
    /// Merges neighbouring faces that lie on one surface, and edges that lie on one curve
    fn merge(shape: &Self::Shape) -> Result<Self::Shape>;
    fn volume(shape: &Self::Shape) -> f64;
    fn faces(shape: &Self::Shape) -> Vec<Face>;
    /// Pairs of new face and source face from the operation that made the shape
    fn history(shape: &Self::Shape) -> Vec<[u64; 2]>;
    fn mesh(shape: &Self::Shape) -> Result<Mesh>;
    fn write_step(doc: &fixtures::Assembly, parts: &[(String, Self::Shape)]) -> Result<Vec<u8>>;
    fn read_step(data: &[u8]) -> Result<Vec<Leaf>>;
}

/// Command line of both programs.
pub fn run<K: Kernel>() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ok = match args[..] {
        ["check", fixtures, out] => checks::all::<K>(fixtures.as_ref(), out.as_ref()),
        ["read", assembly, step] => checks::read_file::<K>(assembly.as_ref(), step.as_ref()),
        ["worker", fixtures] => process::worker::<K>(fixtures.as_ref()),
        _ => {
            eprintln!("usage: check <fixtures> <out> | read <assembly.json> <file.step> | worker <fixtures>");
            false
        }
    };
    std::process::exit(if ok { 0 } else { 1 });
}
