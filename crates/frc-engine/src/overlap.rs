//! Items that are in the same place. Boxes around the items find the candidates; the exact solids decide.

use crate::Scene;
use crate::scene::Origin;
use frc_geometry::{Body, Engine, bought, tree};
use frc_model::math::Vec3;
use frc_model::part::FeatureKind;
use frc_model::{Id, Transform};
use serde::Serialize;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A smaller shared volume is not reported: a press fit or a rounded number in a drawing
pub const SMALLEST_MM3: f64 = 1.0;
/// The same for the mesh of a bought part, which has flat triangles on round faces
pub const SMALLEST_BOUGHT_MM3: f64 = 20.0;
/// Boxes that share less than this in one direction only touch
const TOUCH: f64 = 0.01;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pair {
    pub paths: [Vec<Id>; 2],
    pub names: [String; 2],
    pub volume_mm3: f64,
    /// One of them is a component, whose shape is only an envelope
    pub envelope: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    /// Largest shared volume first
    pub pairs: Vec<Pair>,
    /// Pairs whose solids were compared
    pub compared: usize,
    /// Pairs without a result, because the geometry failed
    pub undecided: usize,
    /// Items without a shape; nothing is known about them
    pub no_shape: usize,
}

/// Compared with their meshes: OCCT needs minutes for the thousands of faces in a file of a maker, and seconds for a picture
/// of a component with many solids
fn by_mesh(steps: &[FeatureKind]) -> bool {
    bought(steps) || matches!(steps, [FeatureKind::Bodies { bodies }] if bodies.len() > 3)
}

fn corners(b: &Body, t: &Transform) -> (Vec3, Vec3) {
    let (low, high) = (b.solid.low, b.solid.high);
    let mut out = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for n in 0..8 {
        let p = t.point(std::array::from_fn(|i| if n >> i & 1 == 0 { low[i] } else { high[i] }));
        for i in 0..3 {
            out.0[i] = out.0[i].min(p[i]);
            out.1[i] = out.1[i].max(p[i]);
        }
    }
    out
}

fn meet(a: &(Vec3, Vec3), b: &(Vec3, Vec3)) -> bool {
    (0..3).all(|i| a.0[i] + TOUCH < b.1[i] && b.0[i] + TOUCH < a.1[i])
}

/// Shared volume from the meshes. The parts lie in the box that both have in the coordinates of the first one.
fn by_lines([a, b]: [Option<&Body>; 2], relative: &Transform) -> Option<f64> {
    let (a, b) = (a?, b?);
    let (low, high) = corners(b, relative);
    let low = std::array::from_fn(|i| low[i].max(a.solid.low[i]));
    let high = std::array::from_fn(|i| high[i].min(a.solid.high[i]));
    tree::shared(a.tree(), b.tree(), relative, low, high)
}

/// Hidden items are left out
pub fn find(scene: &Scene, bodies: &[Option<Arc<Body>>], engine: &Engine) -> Report {
    let mut report = Report::default();
    let mut items = vec![];
    for (n, leaf) in scene.leaves.iter().enumerate().filter(|(_, l)| !l.hidden) {
        match &bodies[leaf.shape] {
            Some(b) => items.push((n, b, corners(b, &leaf.transform))),
            None => report.no_shape += 1,
        }
    }
    items.sort_by(|a, b| a.2.0[0].total_cmp(&b.2.0[0]));

    // Equal shapes in an equal position to each other need one comparison
    type Key = (usize, usize, [i64; 12]);
    let mut wanted: HashMap<Key, (Transform, Vec<[usize; 2]>)> = HashMap::new();
    for (i, (na, a, box_a)) in items.iter().enumerate() {
        for (nb, b, box_b) in items[i + 1..].iter().take_while(|x| x.2.0[0] < box_a.1[0]) {
            if !meet(box_a, box_b) {
                continue;
            }
            let ((na, a), (nb, b)) = if na < nb { ((*na, *a), (*nb, *b)) } else { ((*nb, *b), (*na, *a)) };
            let (la, lb) = (&scene.leaves[na], &scene.leaves[nb]);
            let relative = la.transform.inverse().then_local(&lb.transform);
            // The box of a turned item is too large, so the boxes are also compared in the axes of each item
            let own = |b: &Body| (b.solid.low, b.solid.high);
            if !meet(&own(a), &corners(b, &relative)) || !meet(&own(b), &corners(a, &relative.inverse())) {
                continue;
            }
            let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| relative.direction(v)).concat();
            let round = |i: usize| if i < 9 { (axes[i] * 1e7).round() as i64 } else { (relative.at[i - 9] * 1e4).round() as i64 };
            wanted.entry((la.shape, lb.shape, std::array::from_fn(round))).or_insert((relative, vec![])).1.push([na, nb]);
        }
    }

    let jobs: Vec<_> = wanted.into_iter().collect();
    let names: Vec<u64> = scene
        .shapes
        .iter()
        .map(|s| {
            let mut h = DefaultHasher::new();
            serde_json::to_string(&s.steps).expect("steps are plain data").hash(&mut h);
            h.finish()
        })
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 12);
    let (next, done) = (AtomicUsize::new(0), Mutex::new(&mut report));
    std::thread::scope(|s| {
        for _ in 0..jobs.len().min(threads) {
            s.spawn(|| {
                while let Some(((a, b, place), (relative, places))) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let steps = [*a, *b].map(|s| &scene.shapes[s].steps);
                    let mesh = steps.iter().any(|s| by_mesh(s));
                    let result = engine.known_overlap((names[*a], names[*b], *place), || {
                        if mesh { by_lines([*a, *b].map(|s| bodies[s].as_deref()), relative) } else { engine.overlap(steps[0], steps[1], *relative).ok() }
                    });
                    let envelope = [*a, *b].iter().any(|s| !matches!(scene.shapes[*s].origin, Origin::Part(_)));
                    let mut report = done.lock().unwrap();
                    report.compared += places.len();
                    match result {
                        None => report.undecided += places.len(),
                        Some(v) if v < if mesh { SMALLEST_BOUGHT_MM3 } else { SMALLEST_MM3 } => {}
                        Some(volume_mm3) => report.pairs.extend(places.iter().map(|p| Pair {
                            paths: p.map(|n| scene.leaves[n].path.clone()),
                            names: p.map(|n| scene.leaves[n].name.clone()),
                            volume_mm3,
                            envelope,
                        })),
                    }
                }
            });
        }
    });
    report.pairs.sort_by(|a, b| b.volume_mm3.total_cmp(&a.volume_mm3).then_with(|| a.paths.cmp(&b.paths)));
    report
}
