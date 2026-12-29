//! Moves the joints so that a point of an item follows the mouse, stops a movement at the first collision, and measures the
//! distance to the field.

use crate::motion::{Joints, Link, TOUCH_MM3, crossing, gears, meet, moved, placed};
use crate::scene::{Aside, Scene};
use frc_geometry::{Body, near};
use frc_model::math::{Vec3, add, dot, length, scale, sub, unit};
use frc_model::{Document, Id, Transform};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// A line from the eye through the mouse
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Ray {
    pub from: Vec3,
    pub way: Vec3,
}

/// Range of a slider without limits
const FAR: f64 = 10_000.0;
/// A step of the search moves the point at most this far
const LEAP: f64 = 60.0;

#[derive(Clone, Debug, Serialize)]
pub struct Pulled {
    /// Only the joints that move the item
    pub values: BTreeMap<Id, f64>,
    /// Where the point is now, and how far it is from the line
    pub point: Vec3,
    pub miss: f64,
}

/// `point` is on the item at `path` with the joints at `values`. The joints go to the nearest positions where the point is on
/// the line, inside their limits, with everything that follows them. `None` if no joint moves the item.
pub fn pull(document: &Document, path: &[Id], point: Vec3, ray: Ray, values: &HashMap<Id, f64>) -> Option<Pulled> {
    let way = unit(ray.way)?;
    let (joints, _) = Joints::of(document, values, Some(FAR));
    let links = joints.links(path);
    let used = joints.used(links.iter());
    let start = joints.now();
    let place = |x: &[f64]| moved(&links, &joints.all(x)).point(point);
    let off = |p: Vec3| {
        let v = sub(p, ray.from);
        sub(v, scale(way, dot(v, way)))
    };
    // Way of the point for one unit of each joint
    let slopes = |x: &[f64]| -> Vec<Vec3> {
        used.iter().map(|j| {
            let [low, high] = joints.free[*j].range;
            let (mut a, mut b) = (x.to_vec(), x.to_vec());
            (a[*j], b[*j]) = ((x[*j] + 0.01).min(high), (x[*j] - 0.01).max(low));
            scale(sub(place(&a), place(&b)), 1.0 / (a[*j] - b[*j]).max(1e-9))
        }).collect()
    };
    let first = slopes(&start);
    let size: Vec<f64> = first.iter().map(|s| length(*s)).collect();
    if used.is_empty() || size.iter().all(|s| *s < 1e-6) {
        return None;
    }
    // Joints that are not needed stay where they are
    const STAY: f64 = 1e-4;
    let cost = |x: &[f64]| dot(off(place(x)), off(place(x))) + STAY * used.iter().zip(&size).map(|(j, s)| ((x[*j] - start[*j]) * s).powi(2)).sum::<f64>();
    let (mut x, mut now, mut damping) = (start.clone(), cost(&start), 1e-3);
    for _ in 0..60 {
        let r = off(place(&x));
        // How the slopes change. Far from the line this decides, for example for an arm that is too short.
        let bend: Vec<Vec<f64>> = if length(r) < 1.0 { vec![vec![0.0; used.len()]; used.len()] } else {
            used.iter().map(|j| {
                let side = |by: f64| { let mut y = x.clone(); y[*j] += by; slopes(&y) };
                side(0.25).iter().zip(&side(-0.25)).map(|(a, b)| 2.0 * dot(sub(*a, *b), r)).collect()
            }).collect()
        };
        let rows: Vec<Vec3> = slopes(&x).into_iter().map(|s| sub(s, scale(way, dot(s, way)))).collect();
        let mut open: Vec<usize> = (0..used.len()).filter(|n| size[*n] > 1e-9).collect();
        // A joint at its end that wants to go farther is out of the question
        let next = loop {
            let back = |n: usize| STAY * size[n].powi(2);
            let mut m: Vec<Vec<f64>> = open.iter().map(|a| {
                let row = open.iter().map(|b| dot(rows[*a], rows[*b]) + bend[*a][*b] + if a == b { back(*a) + damping * size[*a].powi(2) } else { 0.0 });
                row.chain([-dot(rows[*a], r) - back(*a) * (x[used[*a]] - start[used[*a]])]).collect()
            }).collect();
            let step = solve(&mut m);
            let ahead: f64 = open.iter().zip(&step).map(|(n, s)| (s * size[*n]).abs()).sum();
            let k = (LEAP / ahead.max(1e-12)).min(1.0);
            let mut next = x.clone();
            let mut stuck = None;
            for (i, (n, s)) in open.iter().zip(&step).enumerate() {
                let j = used[*n];
                let [low, high] = joints.free[j].range;
                let to = x[j] + s * k;
                next[j] = to.clamp(low, high);
                if next[j] == x[j] && (to - x[j]).abs() > 1e-12 {
                    stuck = stuck.or(Some(i));
                }
            }
            match stuck {
                Some(i) if open.len() > 1 => drop(open.remove(i)),
                _ => break next,
            }
        };
        let after = cost(&next);
        if after < now - 1e-12 {
            let small = now - after < 1e-7;
            (x, now, damping) = (next, after, (damping / 5.0).max(1e-9));
            if small {
                break;
            }
        } else {
            damping *= 6.0;
            if damping > 1e8 {
                break;
            }
        }
    }
    // A closed chain can stop before the free joint does
    let all = joints.document.assemblies.iter().filter(|a| !a.loops.is_empty()).map(|a| a.settled(&joints.named(&x)));
    let settled: HashMap<Id, f64> = all.flatten().collect();
    let point = place(&x);
    let values = used.iter().map(|j| (joints.free[*j].id, settled.get(&joints.free[*j].id).copied().unwrap_or(x[*j]))).collect();
    Some(Pulled { values, point, miss: length(off(point)) })
}

/// Gauss with the largest pivot; the last column is the right side
fn solve(m: &mut [Vec<f64>]) -> Vec<f64> {
    let n = m.len();
    for i in 0..n {
        let best = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs())).unwrap_or(i);
        m.swap(i, best);
        let pivot = if m[i][i].abs() < 1e-18 { 1e-18 } else { m[i][i] };
        for k in (0..n).filter(|k| *k != i) {
            let f = m[k][i] / pivot;
            for c in i..=n {
                let v = m[i][c];
                m[k][c] -= f * v;
            }
        }
        m[i][i] = pivot;
    }
    (0..n).map(|i| m[i][n] / m[i][i]).collect()
}

/// Where a movement stops
#[derive(Clone, Debug, Serialize)]
pub struct Stop {
    pub paths: [Vec<Id>; 2],
    pub names: [String; 2],
    /// Where they meet, in the coordinates of the robot at this position
    pub point: Vec3,
}

/// Items that move with the same joints
struct Group {
    links: Vec<Link>,
    leaves: Vec<usize>,
    boxes: Vec<[Vec3; 2]>,
    hull: [Vec3; 2],
}

/// Two items, and their groups
type Pair = (usize, usize, [usize; 2]);

/// The robot when a movement began. What is shared there is meant so.
pub struct Guard {
    document: Document,
    scene: Scene,
    bodies: Vec<Option<Arc<Body>>>,
    values: HashMap<Id, f64>,
    /// Shared volume of pairs at the start
    volumes: Mutex<HashMap<(usize, usize), f64>>,
}

/// A point moves at most this far between two tries
const STEP_MM: f64 = 2.0;
const MOST: usize = 1500;

fn corner(b: &[Vec3; 2], c: usize) -> Vec3 {
    std::array::from_fn(|i| b[c >> i & 1][i])
}

impl Guard {
    /// `scene` is the robot at `values`
    pub fn new(document: Document, scene: Scene, bodies: Vec<Option<Arc<Body>>>, values: HashMap<Id, f64>) -> Guard {
        Guard { document, scene, bodies, values, volumes: Mutex::default() }
    }

    fn body(&self, n: usize) -> &Body {
        self.bodies[self.scene.leaves[n].shape].as_deref().expect("only leaves with a body are in a group")
    }

    fn groups(&self, joints: &Joints) -> Vec<Group> {
        let mut known: HashMap<Vec<(Vec<Id>, Id)>, usize> = HashMap::new();
        let mut groups: Vec<Group> = vec![];
        for (n, l) in self.scene.leaves.iter().enumerate().filter(|(_, l)| !l.hidden && self.bodies[l.shape].is_some()) {
            let links = joints.links(&l.path);
            let g = *known.entry(links.iter().map(|l| l.key().clone()).collect()).or_insert_with(|| {
                groups.push(Group { links, leaves: vec![], boxes: vec![], hull: [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]] });
                groups.len() - 1
            });
            let (g, own) = (&mut groups[g], placed(self.body(n), &l.transform));
            g.hull = [std::array::from_fn(|i| g.hull[0][i].min(own[0][i])), std::array::from_fn(|i| g.hull[1][i].max(own[1][i]))];
            (g.leaves.push(n), g.boxes.push(own));
        }
        groups
    }

    /// Items that can meet anywhere on the way. `places` has the place of each group at each position.
    fn pairs(&self, groups: &[Group], places: &[Vec<Transform>]) -> Vec<Pair> {
        let gear = |n: usize| gears(&self.document, &self.scene, n);
        let mut pairs = vec![];
        for a in 0..groups.len() {
            for b in a + 1..groups.len() {
                let moves: Vec<Transform> = places.iter().map(|p| p[a].inverse().then_local(&p[b])).collect();
                // Nothing moves between these two
                if (0..8).map(|c| corner(&groups[b].hull, c)).all(|p| moves.iter().all(|m| length(sub(m.point(p), p)) < 1e-6)) {
                    continue;
                }
                for (n, own) in groups[b].leaves.iter().zip(&groups[b].boxes) {
                    let mut all = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
                    let half = scale(sub(own[1], own[0]), 0.5);
                    for t in &moves {
                        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| t.direction(v));
                        let middle = t.point(add(own[0], half));
                        for i in 0..3 {
                            let wide: f64 = (0..3).map(|k| axes[k][i].abs() * half[k]).sum();
                            (all[0][i], all[1][i]) = (all[0][i].min(middle[i] - wide), all[1][i].max(middle[i] + wide));
                        }
                    }
                    pairs.extend(groups[a].leaves.iter().zip(&groups[a].boxes).filter(|(m, b)| meet(b, &all) && !(gear(**m) && gear(*n))).map(|(m, _)| (*m, *n, [a, b])));
                }
            }
        }
        pairs
    }

    /// Where the items meet at a position. More than they share at the start and `more` in mm³ counts.
    fn hit(&self, (m, n, [a, b]): &Pair, places: &[Transform], more: f64) -> Option<Vec3> {
        let (x, y) = (self.body(*m), self.body(*n));
        let back = self.scene.leaves[*m].transform.inverse();
        let place = |t: &Transform| back.then_local(t).then_local(&self.scene.leaves[*n].transform);
        let t = place(&places[*a].inverse().then_local(&places[*b]));
        if !meet(&placed(y, &t), &[x.solid.low, x.solid.high]) {
            return None;
        }
        let (v, p) = crossing(x, y, &t)?;
        let volumes = || self.volumes.lock().unwrap_or_else(|e| e.into_inner());
        let known = volumes().get(&(*m, *n)).copied();
        let before = known.unwrap_or_else(|| {
            let v = crossing(x, y, &place(&Transform::default())).map_or(0.0, |c| c.0);
            volumes().insert((*m, *n), v);
            v
        });
        (before.is_finite() && v > before * 1.05 + more).then(|| places[*a].point(self.scene.leaves[*m].transform.point(p)))
    }

    fn stop(&self, (m, n, _): &Pair, point: Vec3) -> Stop {
        let [a, b] = [m, n].map(|n| &self.scene.leaves[*n]);
        Stop { paths: [a.path.clone(), b.path.clone()], names: [a.name.clone(), b.name.clone()], point }
    }

    /// Everything that hits at these positions and not at the start
    pub fn at(&self, values: &HashMap<Id, f64>) -> Vec<Stop> {
        let (joints, _) = Joints::of(&self.document, &self.values, Some(FAR));
        let groups = self.groups(&joints);
        let x: Vec<f64> = joints.free.iter().map(|f| values.get(&f.id).copied().unwrap_or(f.value)).collect();
        let all = joints.all(&x);
        let places: Vec<Transform> = groups.iter().map(|g| moved(&g.links, &all)).collect();
        let pairs = self.pairs(&groups, std::slice::from_ref(&places));
        pairs.iter().filter_map(|p| Some(self.stop(p, self.hit(p, &places, TOUCH_MM3)?))).collect()
    }

    /// Goes from `from` to `to` in a straight line and stops before items hit each other
    pub fn go(&self, from: &HashMap<Id, f64>, to: &HashMap<Id, f64>) -> (BTreeMap<Id, f64>, Option<Stop>) {
        let (joints, _) = Joints::of(&self.document, &self.values, Some(FAR));
        let ends = [from, to].map(|v| -> Vec<f64> { joints.free.iter().map(|f| v.get(&f.id).copied().unwrap_or(f.value)).collect() });
        let used: Vec<usize> = (0..joints.free.len()).filter(|j| (ends[0][*j] - ends[1][*j]).abs() > 1e-9).collect();
        let named = |k: f64| -> BTreeMap<Id, f64> { used.iter().map(|j| (joints.free[*j].id, ends[0][*j] + (ends[1][*j] - ends[0][*j]) * k)).collect() };
        if used.is_empty() {
            return (named(1.0), None);
        }
        let groups = self.groups(&joints);
        let at = |k: f64| -> Vec<Transform> {
            let x: Vec<f64> = ends[0].iter().zip(&ends[1]).map(|(a, b)| a + (b - a) * k).collect();
            let all = joints.all(&x);
            groups.iter().map(|g| moved(&g.links, &all)).collect()
        };
        // Length of the way of the farthest corner
        let rough: Vec<Vec<Transform>> = (0..=16).map(|k| at(k as f64 / 16.0)).collect();
        let far = (0..groups.len()).flat_map(|g| (0..8).map(move |c| (g, c))).map(|(g, c)| {
            let p = corner(&groups[g].hull, c);
            rough.windows(2).map(|w| length(sub(w[0][g].point(p), w[1][g].point(p)))).sum::<f64>()
        }).fold(0.0, f64::max);
        let steps = ((far / STEP_MM).ceil() as usize).clamp(1, MOST);
        let places: Vec<Vec<Transform>> = (0..=steps).map(|k| at(k as f64 / steps as f64)).collect();
        let pairs = self.pairs(&groups, &places);
        // The first position of all pairs where something hits
        let (best, next) = (AtomicUsize::new(steps + 1), AtomicUsize::new(0));
        let work = || {
            while let Some(p) = pairs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let mut k = 1;
                while k < best.load(Ordering::Relaxed) {
                    if self.hit(p, &places[k], TOUCH_MM3).is_some() {
                        best.fetch_min(k, Ordering::Relaxed);
                    }
                    k += 1;
                }
            }
        };
        if pairs.len() * steps < 64 {
            work();
        } else {
            std::thread::scope(|s| (0..4).for_each(|_| drop(s.spawn(work))));
        }
        let k = best.into_inner();
        if k > steps {
            return (named(1.0), None);
        }
        let ones: Vec<&Pair> = pairs.iter().filter(|p| self.hit(p, &places[k], TOUCH_MM3).is_some()).collect();
        // Back to where they only touch
        const BACK: usize = 8;
        let touch = |places: &[Transform], more: f64| ones.iter().any(|p| self.hit(p, places, more).is_some());
        let (first, more) = match (k.saturating_sub(BACK)..k).rev().find(|n| !touch(&places[*n], TOUCH_MM3 / 100.0)) { Some(n) => (n, TOUCH_MM3 / 100.0), None => (k - 1, TOUCH_MM3) };
        let (mut free, mut bad) = (first as f64 / steps as f64, (first + 1) as f64 / steps as f64);
        for _ in 0..7 {
            let middle = (free + bad) / 2.0;
            if touch(&at(middle), more) { bad = middle } else { free = middle }
        }
        let places = at(bad);
        (named(free), ones.iter().find_map(|p| Some(self.stop(p, self.hit(p, &places, more)?))))
    }
}

/// The nearest item of the robot and of the field
#[derive(Clone, Debug, Serialize)]
pub struct Nearest {
    pub mm: f64,
    pub paths: [Vec<Id>; 2],
    pub names: [String; 2],
    /// On the robot and on the field
    pub points: [Vec3; 2],
}

/// Smallest distance between the robot and the elements of the field and game pieces that stand in the project
pub fn field(scene: &Scene, bodies: &[Option<Arc<Body>>]) -> Option<Nearest> {
    let list = |outside: bool| -> Vec<(usize, &Body, [Vec3; 2])> {
        let leaves = scene.leaves.iter().enumerate().filter(|(_, l)| !l.hidden && (l.aside == Some(Aside::Outside)) == outside);
        leaves.filter_map(|(n, l)| bodies[l.shape].as_deref().map(|b| (n, b, placed(b, &l.transform)))).collect()
    };
    let (robot, outside) = (list(false), list(true));
    let gap = |a: &[Vec3; 2], b: &[Vec3; 2]| length(std::array::from_fn(|i| (a[0][i] - b[1][i]).max(b[0][i] - a[1][i]).max(0.0)));
    let mut pairs: Vec<(f64, usize, usize)> = robot.iter().enumerate().flat_map(|(i, a)| outside.iter().enumerate().map(move |(k, b)| (i, k, a, b))).map(|(i, k, a, b)| (gap(&a.2, &b.2), i, k)).collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<Nearest> = None;
    for (low, i, k) in pairs {
        let most = best.as_ref().map_or(f64::INFINITY, |b| b.mm);
        if low >= most {
            break;
        }
        let ((m, a, _), (n, b, _)) = (&robot[i], &outside[k]);
        let place = scene.leaves[*m].transform;
        if let Some((mm, p, q)) = near::distance(a.tree(), b.tree(), &place.inverse().then_local(&scene.leaves[*n].transform), most) {
            let leaf = |n: usize| &scene.leaves[n];
            best = Some(Nearest { mm, paths: [leaf(*m).path.clone(), leaf(*n).path.clone()], names: [leaf(*m).name.clone(), leaf(*n).name.clone()], points: [place.point(p), place.point(q)] });
            if mm == 0.0 {
                break;
            }
        }
    }
    best
}
