//! Items that are in the same place. Boxes around the items find the candidates; the exact solids decide.

use crate::Scene;
use crate::scene::Origin;
use frc_geometry::{Body, Engine};
use frc_model::math::Vec3;
use frc_model::{Id, Transform};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A smaller shared volume is not reported: a press fit or a rounded number in a drawing
pub const SMALLEST_MM3: f64 = 1.0;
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
    let (next, done) = (AtomicUsize::new(0), Mutex::new(&mut report));
    std::thread::scope(|s| {
        for _ in 0..jobs.len().min(4) {
            s.spawn(|| {
                while let Some(((a, b, _), (relative, places))) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = engine.overlap(&scene.shapes[*a].steps, &scene.shapes[*b].steps, *relative);
                    let envelope = [*a, *b].iter().any(|s| !matches!(scene.shapes[*s].origin, Origin::Part(_)));
                    let mut report = done.lock().unwrap();
                    report.compared += places.len();
                    match result {
                        Err(_) => report.undecided += places.len(),
                        Ok(v) if v < SMALLEST_MM3 => {}
                        Ok(volume_mm3) => report.pairs.extend(places.iter().map(|p| Pair {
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
