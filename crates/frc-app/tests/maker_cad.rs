//! Looks at the maker files that a team has. Only by hand: FRC_PARTS is the data directory with `parts.json` and `assets`.

use frc_engine::Library;
use frc_engine::library::Component;
use frc_geometry::Engine;
use serde_json::Value;
use std::time::Duration;

fn library(dir: &std::path::Path) -> Library {
    let index: Value = serde_json::from_slice(&std::fs::read(dir.join("parts.json")).unwrap()).unwrap();
    let mut library = Library::builtin();
    for c in index["components"].as_object().unwrap().values() {
        library.put(serde_json::from_value(c.clone()).unwrap());
    }
    for (id, cad) in index["files"].as_object().unwrap() {
        if let Some(c) = library.get(id) {
            library.put(Component { cad: Some(serde_json::from_value(cad.clone()).unwrap()), ..c.clone() });
        }
    }
    library
}

#[test]
#[ignore]
fn slices_of_the_components() {
    let dir = std::path::PathBuf::from(std::env::var_os("FRC_PARTS").unwrap());
    let engine = Engine::new(std::env::var_os("FRC_GEOMETRY").unwrap().into(), dir.join("assets"), 2, Duration::from_secs(120));
    let library = library(&dir);
    let which = std::env::var("CATEGORY").unwrap_or("swerve_module".into());
    let step: f64 = std::env::var("STEP").ok().and_then(|s| s.parse().ok()).unwrap_or(10.0);
    for c in library.all().filter(|c| (c.category == which || c.id == which) && c.cad.is_some()) {
        let steps: Vec<_> = c.features(None).unwrap().into_iter().map(|f| f.kind).collect();
        let body = match engine.body(&steps) { Ok(b) => b, Err(e) => { println!("{}: {e}", c.id); continue } };
        println!("{} {}: {:.1?} {:.1?}", c.id, c.name, body.solid.low, body.solid.high);
        let (points, triangles) = (body.positions(), body.triangles());
        let mut z = (body.solid.low[2] / step).floor() * step;
        while z < body.solid.high[2] {
            // Cut of the triangles with the plane in the middle of the slice
            let at = (z + step / 2.0) as f32;
            let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
            for t in &triangles {
                let p = t.map(|i| points[i as usize]);
                for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
                    if (a[2] > at) != (b[2] > at) {
                        let k = (at - a[2]) / (b[2] - a[2]);
                        for i in 0..2 {
                            let v = a[i] + (b[i] - a[i]) * k;
                            (low[i], high[i]) = (low[i].min(v), high[i].max(v));
                        }
                    }
                }
            }
            println!("  z {at:6.1}: x {:7.1} {:7.1}  y {:7.1} {:7.1}", low[0], high[0], low[1], high[1]);
            z += step;
        }
    }
}
