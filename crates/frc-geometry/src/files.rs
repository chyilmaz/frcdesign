//! Files for printers and machines. STEP comes from the geometry process; these come from the checked bodies.
//!
//! | File | What it keeps | What is lost |
//! |---|---|---|
//! | STL | triangles, millimetres by agreement | names, colours, units, exact surfaces |
//! | OBJ | triangles, names | units, exact surfaces |
//! | 3MF | triangles, names, colours, placements, units | exact surfaces |
//! | DXF, SVG | exact lines and arcs of one flat face | everything outside that face |

use crate::protocol::{Body, Curve, Surface};
use frc_model::{Frame, Transform};
use frc_model::math::{Vec3, cross, dot, length, sub};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;

/// A body at its place
pub struct Item {
    pub name: String,
    pub body: Arc<Body>,
    pub transform: Transform,
    /// `#rrggbb`
    pub color: String,
}

fn placed(item: &Item) -> Vec<Vec3> {
    item.body.positions().iter().map(|p| item.transform.point(p.map(f64::from))).collect()
}

pub fn stl(items: &[Item]) -> Vec<u8> {
    let count: usize = items.iter().map(|i| i.body.solid.triangles).sum();
    let mut out = Vec::with_capacity(84 + 50 * count);
    let mut header = b"FRCDesign, millimetres".to_vec(); // must not start with "solid", which means a text file
    header.resize(80, b' ');
    out.extend(header);
    out.extend((count as u32).to_le_bytes());
    for item in items {
        let points = placed(item);
        for t in item.body.triangles() {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let n = frc_model::math::unit(cross(sub(b, a), sub(c, a))).unwrap_or([0.0; 3]);
            out.extend([n, a, b, c].iter().flatten().flat_map(|v| (*v as f32).to_le_bytes()));
            out.extend([0, 0]);
        }
    }
    out
}

pub fn obj(items: &[Item]) -> String {
    let (mut out, mut base) = (String::from("# FRCDesign, millimetres\n"), 1);
    for item in items {
        let points = placed(item);
        let _ = writeln!(out, "o {}", item.name.replace(['\n', '\r'], " "));
        for p in &points {
            let _ = writeln!(out, "v {:.5} {:.5} {:.5}", p[0], p[1], p[2]);
        }
        for [a, b, c] in item.body.triangles() {
            let _ = writeln!(out, "f {} {} {}", a + base, b + base, c + base);
        }
        base += points.len() as u32;
    }
    out
}

pub(crate) fn escape(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Vertices of one face are not shared with the next one in the display mesh. Printers need a closed mesh, so equal
/// positions become one vertex.
fn welded(body: &Body) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut known = std::collections::HashMap::new();
    let mut points = vec![];
    // One step is 0.0001 mm
    let key = |p: [f32; 3]| p.map(|v| (v as f64 * 1e4).round() as i64);
    let map: Vec<u32> = body.positions().iter().map(|p| *known.entry(key(*p)).or_insert_with(|| { points.push(*p); points.len() as u32 - 1 })).collect();
    let triangles = body.triangles().iter().map(|t| t.map(|i| map[i as usize])).filter(|[a, b, c]| a != b && b != c && a != c).collect();
    (points, triangles)
}

/// Each body is stored once, also when it is used many times
pub fn three_mf(items: &[Item]) -> Result<Vec<u8>, String> {
    let mut colors: Vec<&str> = items.iter().map(|i| &*i.color).collect();
    colors.sort();
    colors.dedup();
    let mut model = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<metadata name=\"Application\">FRCDesign</metadata>\n\
         <resources>\n<basematerials id=\"1\">\n",
    );
    for c in &colors {
        let _ = writeln!(model, "<base name=\"{}\" displaycolor=\"{}\"/>", escape(c), escape(c));
    }
    model.push_str("</basematerials>\n");
    let mut objects: Vec<(*const Body, &str, &str)> = vec![];
    let mut build = String::new();
    for item in items {
        let key = (Arc::as_ptr(&item.body), &*item.color, &*item.name);
        let at = objects.iter().position(|o| *o == key).unwrap_or_else(|| {
            objects.push(key);
            let color = colors.iter().position(|c| *c == item.color).unwrap_or(0);
            let _ = write!(model, "<object id=\"{}\" type=\"model\" name=\"{}\" pid=\"1\" pindex=\"{color}\"><mesh><vertices>\n", objects.len() + 1, escape(&item.name));
            let (points, triangles) = welded(&item.body);
            for p in points {
                let _ = writeln!(model, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", p[0], p[1], p[2]);
            }
            model.push_str("</vertices><triangles>\n");
            for [a, b, c] in triangles {
                let _ = writeln!(model, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
            }
            model.push_str("</triangles></mesh></object>\n");
            objects.len() - 1
        });
        let t = &item.transform;
        let axes = [t.direction([1.0, 0.0, 0.0]), t.direction([0.0, 1.0, 0.0]), t.direction([0.0, 0.0, 1.0]), t.at];
        let numbers: Vec<String> = axes.iter().flatten().map(|v| format!("{v:.9}")).collect();
        let _ = writeln!(build, "<item objectid=\"{}\" transform=\"{}\"/>", at + 2, numbers.join(" "));
    }
    let _ = write!(model, "</resources>\n<build>\n{build}</build>\n</model>\n");

    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let options = zip::write::SimpleFileOptions::default();
    let files = [
        ("[Content_Types].xml", "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>"),
        ("_rels/.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>"),
        ("3D/3dmodel.model", &model),
    ];
    for (name, text) in files {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// A line of a drawing, in millimetres. Angles are radians, counter-clockwise.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Straight([f64; 2], [f64; 2]),
    Arc { center: [f64; 2], radius: f64, from: f64, to: f64 },
    Circle { center: [f64; 2], radius: f64 },
    Points(Vec<[f64; 2]>),
}

/// Exact outline of a flat face in the coordinates of the frame; `None` takes the largest one
pub fn drawing(body: &Body, face: Option<usize>) -> Result<(Frame, Vec<Line>), String> {
    let flat = |i: usize| matches!(body.solid.faces.get(i)?.surface, Surface::Plane { .. }).then_some(i);
    let largest = || (0..body.solid.faces.len()).filter_map(flat).max_by(|a, b| body.solid.faces[*a].area.total_cmp(&body.solid.faces[*b].area));
    let chosen = match face {
        Some(i) => flat(i),
        None => largest(),
    };
    let Surface::Plane { center, normal, x } = body.solid.faces[chosen.ok_or("a drawing needs a flat face")?].surface else { unreachable!() };
    let y = cross(normal, x);
    let flatten = |p: Vec3| [dot(sub(p, center), x), dot(sub(p, center), y)];
    let on_plane = |p: Vec3| dot(sub(p, center), normal).abs() < 1e-4;
    let mut out = vec![];
    for (edge, points) in body.solid.edges.iter().zip(body.edge_lines()) {
        if ![edge.start, edge.middle, edge.end].into_iter().all(on_plane) {
            continue;
        }
        out.push(match edge.curve {
            Curve::Line => Line::Straight(flatten(edge.start), flatten(edge.end)),
            Curve::Circle { center, radius, .. } if length(sub(edge.start, edge.end)) < 1e-6 => Line::Circle { center: flatten(center), radius },
            Curve::Circle { center: c, radius, .. } => {
                let c = flatten(c);
                let angle = |p: Vec3| flatten(p).into_iter().zip(c).map(|(a, b)| a - b).collect::<Vec<_>>();
                let angle = |p: Vec3| angle(p)[1].atan2(angle(p)[0]);
                let (a, m, b) = (angle(edge.start), angle(edge.middle), angle(edge.end));
                let turn = |from: f64, to: f64| (to - from).rem_euclid(std::f64::consts::TAU);
                let (from, to) = if turn(a, m) < turn(a, b) { (a, b) } else { (b, a) };
                Line::Arc { center: c, radius, from, to: from + turn(from, to) }
            }
            Curve::Other => Line::Points(points.iter().map(|p| flatten(p.map(f64::from))).collect()),
        });
    }
    if out.is_empty() { Err("the face has no outline".into()) } else { Ok((Frame { origin: center, z: normal, x }, out)) }
}

/// DXF R12 in millimetres, which laser, router and waterjet programs read
pub fn dxf(lines: &[Line]) -> String {
    let mut out = String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n9\n$MEASUREMENT\n70\n1\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let mut put = |kind: &str, values: &[(u32, f64)]| {
        let _ = write!(out, "0\n{kind}\n8\n0\n");
        for (code, v) in values {
            let _ = write!(out, "{code}\n{v:.6}\n");
        }
    };
    for line in lines {
        match line {
            Line::Straight(a, b) => put("LINE", &[(10, a[0]), (20, a[1]), (30, 0.0), (11, b[0]), (21, b[1]), (31, 0.0)]),
            Line::Circle { center: c, radius } => put("CIRCLE", &[(10, c[0]), (20, c[1]), (30, 0.0), (40, *radius)]),
            Line::Arc { center: c, radius, from, to } => {
                let degrees = |a: f64| a.to_degrees().rem_euclid(360.0);
                put("ARC", &[(10, c[0]), (20, c[1]), (30, 0.0), (40, *radius), (50, degrees(*from)), (51, degrees(*to))]);
            }
            Line::Points(points) => {
                for w in points.windows(2) {
                    put("LINE", &[(10, w[0][0]), (20, w[0][1]), (30, 0.0), (11, w[1][0]), (21, w[1][1]), (31, 0.0)]);
                }
            }
        }
    }
    out.push_str("0\nENDSEC\n0\nEOF\n");
    out
}

/// SVG at the scale 1:1
/// Shapes of SVG, with Y down, and the low and high corner with Y up
pub fn shapes(lines: &[Line]) -> (String, [f64; 2], [f64; 2]) {
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut grow = |p: [f64; 2]| {
        for i in 0..2 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    };
    let polar = |c: &[f64; 2], r: f64, a: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
    let mut shapes = String::new();
    for line in lines {
        let _ = match line {
            Line::Straight(a, b) => {
                [*a, *b].into_iter().for_each(&mut grow);
                writeln!(shapes, "<path d=\"M{:.4} {:.4}L{:.4} {:.4}\"/>", a[0], -a[1], b[0], -b[1])
            }
            Line::Circle { center: c, radius: r } => {
                [[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]].into_iter().for_each(&mut grow);
                writeln!(shapes, "<circle cx=\"{:.4}\" cy=\"{:.4}\" r=\"{r:.4}\"/>", c[0], -c[1])
            }
            Line::Arc { center, radius: r, from, to } => {
                (0..=16).map(|i| polar(center, *r, from + (to - from) * i as f64 / 16.0)).for_each(&mut grow);
                let (a, b) = (polar(center, *r, *from), polar(center, *r, *to));
                let large = (to - from > std::f64::consts::PI) as u8;
                writeln!(shapes, "<path d=\"M{:.4} {:.4}A{r:.4} {r:.4} 0 {large} 0 {:.4} {:.4}\"/>", a[0], -a[1], b[0], -b[1])
            }
            Line::Points(points) => {
                points.iter().copied().for_each(&mut grow);
                let text: Vec<String> = points.iter().map(|p| format!("{:.4},{:.4}", p[0], -p[1])).collect();
                writeln!(shapes, "<polyline points=\"{}\"/>", text.join(" "))
            }
        };
    }
    (shapes, low, high)
}

/// SVG in its real size
pub fn svg(lines: &[Line]) -> String {
    let (shapes, low, high) = shapes(lines);
    let (w, h) = (high[0] - low[0] + 2.0, high[1] - low[1] + 2.0);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.4}mm\" height=\"{h:.4}mm\" viewBox=\"{:.4} {:.4} {w:.4} {h:.4}\">\n\
         <g fill=\"none\" stroke=\"#000\" stroke-width=\"0.1\">\n{shapes}</g>\n</svg>\n",
        low[0] - 1.0,
        -high[1] - 1.0
    )
}
