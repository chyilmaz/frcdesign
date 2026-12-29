//! The functions of `bridge.cpp`. Every one checks its result; an exception of OCCT becomes an `Err`.

pub use ffi::*;

#[cxx::bridge(namespace = "frc")]
mod ffi {
    /// One edge of an outline
    struct Segment {
        /// 0 line from `a` to `b`, 1 arc from `a` through `mid` to `b`, 2 circle with the centre `a` and the axis `mid`,
        /// 3 cubic Bezier curve from `a` to `b` with the control points `mid` and `mid2`
        kind: u8,
        a: [f64; 3],
        mid: [f64; 3],
        mid2: [f64; 3],
        b: [f64; 3],
        radius: f64,
        wire: u32,
        face: u32,
    }

    struct FaceData {
        /// 0 other, 1 plane, 2 cylinder
        kind: u8,
        /// Centre of a plane; middle of a cylinder on its axis
        origin: [f64; 3],
        /// Outward normal of a plane; axis of a cylinder
        axis: [f64; 3],
        x: [f64; 3],
        radius: f64,
        /// The cylinder is a hole
        inner: bool,
        area: f64,
        triangles: u32,
        /// 0 without a colour, else 0x1rrggbb
        color: u32,
    }

    struct EdgeData {
        /// 0 other, 1 line, 2 circle or arc
        kind: u8,
        middle: [f64; 3],
        start: [f64; 3],
        end: [f64; 3],
        center: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        points: u32,
    }

    struct SolidData {
        positions: Vec<f32>,
        normals: Vec<f32>,
        indices: Vec<u32>,
        lines: Vec<f32>,
        faces: Vec<FaceData>,
        edges: Vec<EdgeData>,
        volume: f64,
        area: f64,
        center: [f64; 3],
        /// xx, yy, zz, xy, xz, yz about the centre of mass, for the density 1
        inertia: [f64; 6],
        solids: usize,
    }

    struct ViewData {
        /// x and y of all lines
        points: Vec<f64>,
        /// Number of points of each line
        counts: Vec<u32>,
        hidden: Vec<bool>,
    }

    struct TreeProduct {
        name: String,
        assembly: bool,
        /// 0 without a colour, else 0x1rrggbb
        color: u32,
    }

    struct TreeUse {
        /// Place in the products; the first ones without a parent have the largest number
        parent: u32,
        child: u32,
        name: String,
        place: [f64; 12],
        color: u32,
    }

    struct Tree {
        products: Vec<TreeProduct>,
        uses: Vec<TreeUse>,
    }

    unsafe extern "C++" {
        include!("bridge.h");

        type Shape;
        fn faces(segments: &[Segment], origin: [f64; 3], normal: [f64; 3]) -> Result<UniquePtr<Shape>>;
        fn extrude(faces: &Shape, direction: [f64; 3]) -> Result<UniquePtr<Shape>>;
        fn revolve(faces: &Shape, origin: [f64; 3], axis: [f64; 3], angle: f64) -> Result<UniquePtr<Shape>>;
        fn moved(s: &Shape, m: [f64; 12]) -> Result<UniquePtr<Shape>>;
        fn mirrored(s: &Shape, at: [f64; 3], normal: [f64; 3]) -> Result<UniquePtr<Shape>>;
        fn group() -> UniquePtr<Shape>;
        fn add(group: Pin<&mut Shape>, s: &Shape) -> Result<()>;
        fn add_colored(group: Pin<&mut Shape>, s: &Shape, color: u32) -> Result<()>;
        fn boolean(op: u8, a: &Shape, tools: &Shape) -> Result<UniquePtr<Shape>>;
        fn shared_volume(a: &Shape, b: &Shape) -> Result<f64>;
        fn blend(s: &Shape, chamfer: bool, selector: u8, points: &[f64], size: f64) -> Result<UniquePtr<Shape>>;
        fn bounds(s: &Shape) -> Result<[f64; 6]>;
        fn fault(s: &Shape) -> Result<String>;
        fn mesh(s: &Shape, linear: f64, angular: f64, shortest: f64, loose: bool) -> Result<SolidData>;
        fn view(s: &Shape, to: [f64; 3], x: [f64; 3]) -> Result<ViewData>;
        fn read_step(data: &[u8], loose: bool) -> Result<UniquePtr<Shape>>;
        fn pack(s: &Shape) -> Result<Vec<u8>>;
        fn unpack(data: &[u8]) -> Result<UniquePtr<Shape>>;

        type Document;
        fn document() -> Result<UniquePtr<Document>>;
        fn add_part(self: Pin<&mut Document>, name: &str, s: &Shape, color: [f64; 3]) -> Result<usize>;
        fn add_assembly(self: Pin<&mut Document>, name: &str) -> Result<usize>;
        fn add_child(self: Pin<&mut Document>, parent: usize, child: usize, name: &str, m: [f64; 12]) -> Result<()>;
        fn write_step(self: Pin<&mut Document>) -> Result<Vec<u8>>;
        fn open_step(data: &[u8]) -> Result<UniquePtr<Document>>;
        fn tree(self: Pin<&mut Document>) -> Result<Tree>;
        fn write_product(self: Pin<&mut Document>, at: usize) -> Result<Vec<u8>>;
        fn quiet();
    }
}
