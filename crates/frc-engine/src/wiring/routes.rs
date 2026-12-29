//! Ways of the wires: along the faces of the parts from terminal to terminal, never through material. The ways are made with
//! all joints at rest. Each piece of a way belongs to items that move together, so a moved joint needs no new search.
//!
//! The search is a shortest way in a graph of places on the faces. A way that another wire uses already costs less, so the
//! wires make bundles, and each wire has its own place in the bundle.

pub mod holes;

use super::surface::{LIFT, Surface, corner};
use super::terminals::{self, End};
use super::world::{Group, World, at_rest, each, groups, masters, moved};
use crate::scene::{Origin, Scene};
use crate::Library;
use frc_geometry::Body;
use frc_model::math::{Vec3, add, cross, dot, length, perpendicular, scale, sub, unit};
use frc_model::{Document, Id, JointKind, Transform, Wire, WireEnd, WireKind};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A wire goes straight out of its terminal for this distance
const LEAD: f64 = 14.0;
/// Between two items the wire hangs free for at most this distance
const JUMP: f64 = 75.0;
/// From a terminal to the faces
const REACH: f64 = 450.0;
/// Between two clips on a bundle
pub const CLIP: f64 = 150.0;
/// Distance of the wires in a bundle
const PITCH: f64 = 7.5;
/// Bumpers are here, so no wire goes on the outside: highest point of the bumper zone of 2026 (R402) with some space
const BUMPER: f64 = 150.0;
/// This near to the edge of the frame, a face that looks out is behind a bumper
const RIM: f64 = 50.0;
/// Costs for each millimetre, relative to a wire on a face
const AIR: f64 = 1.5;
const SHARED: f64 = 0.7;

#[derive(Clone, Debug)]
struct Run {
    group: usize,
    /// With the direction away from the face
    points: Vec<(Vec3, Vec3)>,
}

/// Between two runs: the wire goes over a joint
#[derive(Clone, Copy, Debug)]
struct Hop {
    /// Enough for each position of the joint
    length: f64,
    /// Where a loop hangs out
    out: Vec3,
}

#[derive(Clone, Debug)]
pub struct Cable {
    pub wire: Id,
    runs: Vec<Run>,
    hops: Vec<Hop>,
    /// From terminal to terminal, with the loops at the joints
    pub length: f64,
    /// Ends whose place is only the nearest face of the device
    pub estimated: [bool; 2],
    /// Items that touch the wire when a joint moves
    pub pinched: Vec<Id>,
    /// Items that the drawn line goes through. The search never wants this; the last look at the finished line says it if it happens.
    pub buried: Vec<Id>,
    /// Space before the terminal in mm, where another item is so near that the wire has to turn at once
    pub squeezed: Option<f64>,
    /// Longest piece that lies on nothing
    pub hangs: f64,
}

/// Why a wire has no way
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Other items close the terminal at this end
    Closed(Id),
    /// It would go over this joint, which turns without a limit
    Endless(Id),
    /// No free space leads from one end to the other
    NoWay,
}

impl Why {
    /// Of the finding
    pub fn code(self) -> &'static str {
        match self {
            Why::Closed(_) => "wire_end_closed",
            Why::Endless(_) => "wire_joint_endless",
            Why::NoWay => "wire_no_route",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Clip {
    group: usize,
    at: Vec3,
    along: Vec3,
    out: Vec3,
    slots: Vec<usize>,
    room: f64,
    pub wires: usize,
}

/// A hole that wires go through
#[derive(Clone, Debug)]
pub struct Grommet {
    group: usize,
    at: Vec3,
    axis: Vec3,
    pub diameter: f64,
    pub wires: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Routes {
    groups: Vec<Group>,
    pub cables: Vec<Cable>,
    /// Wires with two devices but without a way
    pub lost: Vec<Id>,
    /// The reasons, in the same order
    pub why: Vec<Why>,
    /// Wires that cannot go along a chosen part and go without it
    pub astray: Vec<Id>,
    pub clips: Vec<Clip>,
    pub grommets: Vec<Grommet>,
    /// Wires that would go through a plate, only in the search for holes
    cuts: Vec<(Id, holes::Cut)>,
    /// Of the search, without the scene and the bodies
    pub ms: f64,
    pub spots: usize,
}

/// One wire to draw, in the coordinates of the robot
#[derive(Clone, Debug, Serialize)]
pub struct Drawn {
    pub wire: Id,
    pub points: Vec<[f32; 3]>,
    pub out: [f32; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct Mark {
    pub at: Vec3,
    pub along: Vec3,
    pub out: Vec3,
    /// Of a clip: width and height. Of a grommet: diameter and 0.
    pub size: [f64; 2],
    pub wires: usize,
}

#[derive(Clone, Copy)]
struct Node {
    at: Vec3,
    out: Vec3,
    along: Vec3,
    room: f64,
    group: usize,
    /// On a face or in a hole, not in the air
    solid: bool,
    hole: bool,
    leaf: usize,
}

#[derive(Clone, Copy)]
struct Edge {
    a: u32,
    b: u32,
    corner: Option<Vec3>,
    /// On one item, so a clip can hold the wire
    solid: bool,
    cost: f64,
}

impl Edge {
    fn other(&self, n: u32) -> u32 {
        if self.a == n { self.b } else { self.a }
    }
}

/// Over a joint: from a node of the parent to a node of the child
#[derive(Clone, Copy)]
struct Cross {
    parent: u32,
    child: u32,
    length: f64,
    cost: f64,
    out: Vec3,
}

struct Net<'a> {
    world: World<'a>,
    groups: Vec<Group>,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    next: Vec<Vec<u32>>,
    cells: HashMap<[i32; 3], Vec<u32>>,
    /// Edges through a plate that has no hole yet
    cuts: HashMap<u32, holes::Cut>,
}

const CELL: f64 = 80.0;

fn unit3(axis: usize) -> Vec3 {
    std::array::from_fn(|i| if i == axis { 1.0 } else { 0.0 })
}

fn cell(p: Vec3) -> [i32; 3] {
    p.map(|v| (v / CELL).floor() as i32)
}

/// Bodies whose places are known, so a second search with the same parts is faster
#[derive(Default)]
pub struct Cache {
    surfaces: Mutex<HashMap<usize, (Arc<Body>, Arc<Surface>)>>,
    last: Mutex<Option<(u64, Arc<Routes>)>>,
}

impl Cache {
    fn surfaces(&self, bodies: &[Option<Arc<Body>>], wanted: &[bool]) -> Vec<Option<Arc<Surface>>> {
        let key = |b: &Arc<Body>| Arc::as_ptr(b) as usize;
        let known = std::mem::take(&mut *self.surfaces.lock().unwrap_or_else(|e| e.into_inner()));
        let mut list: Vec<(usize, &Arc<Body>)> = bodies.iter().enumerate().filter_map(|(i, b)| Some((i, b.as_ref()?))).collect();
        // The largest first, so no thread has a long one at the end
        list.sort_by_key(|(_, b)| std::cmp::Reverse(b.solid.triangles));
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done: Mutex<Vec<Option<Arc<Surface>>>> = Mutex::new(vec![None; bodies.len()]);
        std::thread::scope(|s| {
            for _ in 0..list.len().min(8) {
                s.spawn(|| {
                    while let Some((i, b)) = list.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        // The rays need the tree of every body
                        b.tree();
                        if !wanted[*i] {
                            continue;
                        }
                        let found = known.get(&key(b)).map_or_else(|| Arc::new(Surface::of(b)), |k| k.1.clone());
                        done.lock().unwrap()[*i] = Some(found);
                    }
                });
            }
        });
        let out = done.into_inner().unwrap();
        // Only what this robot uses stays
        *self.surfaces.lock().unwrap_or_else(|e| e.into_inner()) = list.iter().filter_map(|(i, b)| Some((key(b), ((*b).clone(), out[*i].clone()?)))).collect();
        out
    }

    /// The ways of all wires. The same answer again while parts, joints and wires do not change.
    pub fn routes(&self, document: &Document, library: &Library, bodies: &[Option<Arc<Body>>]) -> Arc<Routes> {
        if document.wires.is_empty() {
            return Default::default();
        }
        let rest = at_rest(document);
        let scene = Scene::of(document, library, &rest);
        let mut h = DefaultHasher::new();
        for l in &scene.leaves {
            (&l.path, l.shape, l.hidden).hash(&mut h);
            l.transform.at.iter().chain(&l.transform.rotation).for_each(|v| v.to_bits().hash(&mut h));
        }
        for b in bodies {
            b.as_ref().map(|b| Arc::as_ptr(b) as usize).hash(&mut h);
        }
        serde_json::to_string(&document.wires).unwrap_or_default().hash(&mut h);
        for a in &document.assemblies {
            serde_json::to_string(&a.joints.iter().map(|j| (j.kind, j.origin, j.axis, j.limits, j.follows, j.parent, j.child)).collect::<Vec<_>>()).unwrap_or_default().hash(&mut h);
        }
        let key = h.finish();
        if let Some((_, r)) = self.last.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(k, _)| *k == key) {
            return r.clone();
        }
        let routes = Arc::new(self.search(document, library, &scene, bodies, &rest, false));
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, routes.clone()));
        routes
    }

    fn search(&self, document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], rest: &HashMap<Id, f64>, cuts: bool) -> Routes {
        let start = Instant::now();
        // Wires go on parts of the team and on structure, not on motors, wheels or electronics
        let wanted: Vec<bool> = scene.shapes.iter().map(|s| match &s.origin {
            Origin::Part(_) => true,
            Origin::Component(k) => library.get(k).is_some_and(|c| matches!(&*c.category, "structure" | "gearbox")),
            Origin::Missing(_) => false,
        }).collect();
        let surfaces = self.surfaces(bodies, &wanted);
        let (groups, of) = groups(document, rest, scene);
        let world = World::new(scene, bodies, of);
        let wires: Vec<&Wire> = document.wires.iter().map(|w| &**w).collect();
        let mut known: HashMap<Id, Vec<usize>> = HashMap::new();
        for (i, l) in scene.leaves.iter().enumerate() {
            l.path.iter().for_each(|id| known.entry(*id).or_default().push(i));
        }
        let leaf = |e: &WireEnd| known.get(&e.instance)?.iter().copied().find(|i| e.path.is_empty() || scene.leaves[*i].path.starts_with(&e.path));
        let ends = terminals::ends(&world, &wires, leaf);
        let mut net = Net::new(world, groups, &surfaces);
        if cuts {
            net.cuts();
        }
        let spots = net.nodes.len();
        let via: Vec<Vec<usize>> = wires.iter().map(|w| w.via.iter().filter_map(leaf).collect()).collect();
        let leads = net.terminals(&ends, &via);
        let crossings = net.crossings();
        net.bridges(&leads, &crossings);
        let mut out = net.wires(&wires, &ends, &leads, &via, &crossings);
        net.pinched(document, rest, &mut out.cables);
        net.buried(&wires, &ends, &mut out.cables);
        out.groups = net.groups;
        out.spots = spots;
        out.ms = start.elapsed().as_secs_f64() * 1e3;
        out
    }
}

/// Cost of a way without a face; a long one is only for a place that has nothing else
fn air(way: f64) -> f64 {
    way * AIR + (way - JUMP).max(0.0) * 5.0
}

impl<'a> Net<'a> {
    fn new(world: World<'a>, groups: Vec<Group>, surfaces: &[Option<Arc<Surface>>]) -> Net<'a> {
        let spinning: Vec<bool> = groups.iter().map(|g| g.range.is_none()).collect();
        let leaves: Vec<usize> = (0..world.scene.leaves.len()).collect();
        // Frame on the floor, for the faces that look out of the robot
        let mut frame = ([f64::MAX; 2], [f64::MIN; 2]);
        for b in world.bounds.iter().zip(&world.group).filter(|(_, g)| **g == 0).filter_map(|(b, _)| b.as_ref()).filter(|b| b.0[2] < world.floor + BUMPER) {
            for i in 0..2 {
                (frame.0[i], frame.1[i]) = (frame.0[i].min(b.0[i]), frame.1[i].max(b.1[i]));
            }
        }
        let leaves_frame = |p: Vec3, out: Vec3| (0..2).any(|i| (out[i] > 0.7 && p[i] > frame.1[i] - RIM) || (out[i] < -0.7 && p[i] < frame.0[i] + RIM));
        let found = each(&leaves, |_, &i| {
            let l = &world.scene.leaves[i];
            let Some(s) = surfaces[l.shape].as_ref().filter(|_| !l.hidden && !spinning[world.group[i]]) else { return vec![] };
            s.spots.iter().map(|s| {
                let (at, out) = (l.transform.point(s.at), l.transform.direction(s.out));
                // From inside the material of this item to above the wire: something that lies on the face is hit
                let covered = !s.hole && world.hit(sub(at, scale(out, LIFT + 0.5)), add(at, scale(out, 4.0)), |k| k != i).is_some();
                let still = world.group[i] == 0;
                let far = |d: f64| world.hit(at, add(at, scale(out, d)), |k| k != i && world.group[k] == 0).is_none();
                let below = still && out[2] < -0.7 && far(at[2] - world.floor);
                let outside = still && out[2].abs() < 0.3 && at[2] - world.floor < BUMPER && leaves_frame(at, out) && far(1000.0);
                let free = !covered && !below && !outside && world.within(at).is_none();
                free.then(|| Node { at, out, along: l.transform.direction(s.along), room: s.room, group: world.group[i], solid: true, hole: s.hole, leaf: i })
            }).collect()
        });
        let mut net = Net { world, groups, nodes: vec![], edges: vec![], next: vec![], cells: HashMap::new(), cuts: HashMap::new() };
        let mut edges = vec![];
        for (i, list) in found.into_iter().enumerate() {
            let numbers: Vec<Option<u32>> = list.into_iter().map(|n| Some(net.node(n?))).collect();
            let l = &net.world.scene.leaves[i];
            let Some(s) = &surfaces[l.shape] else { continue };
            if numbers.is_empty() {
                continue;
            }
            for k in &s.links {
                if let (Some(a), Some(b)) = (numbers[k.a as usize], numbers[k.b as usize]) {
                    let more = if k.through { 40.0 } else { 0.0 };
                    edges.push(net.edge(a, b, k.corner.map(|c| l.transform.point(c)), true, more));
                }
            }
        }
        // From each place to the nearest ones on other items
        let numbers: Vec<u32> = (0..net.nodes.len() as u32).collect();
        let beside = each(&numbers, |_, &n| {
            let me = net.nodes[n as usize];
            let mut best: Vec<(usize, [i8; 3], f64, u32)> = vec![];
            for (d, m) in net.near(me.at, JUMP, me.group) {
                let you = net.nodes[m as usize];
                if you.leaf == me.leaf {
                    continue;
                }
                let side = you.out.map(|v| (v * 2.0).round() as i8);
                if !best.iter().any(|b| b.0 == you.leaf && b.1 == side) {
                    best.push((you.leaf, side, d, m));
                }
            }
            // Both directions are looked at; the pair counts once, from the smaller number or if only one side chose it
            best.into_iter().map(|(_, _, _, m)| (n.min(m), n.max(m))).collect::<Vec<_>>()
        });
        let mut pairs: Vec<(u32, u32)> = beside.into_iter().flatten().collect();
        pairs.sort_unstable();
        pairs.dedup();
        edges.extend(pairs.into_iter().map(|(a, b)| {
            let (x, y) = (net.nodes[a as usize], net.nodes[b as usize]);
            net.edge(a, b, corner(x.at, x.out, y.at, y.out), false, 6.0)
        }));
        net.join(edges);
        net
    }

    fn node(&mut self, n: Node) -> u32 {
        let me = self.nodes.len() as u32;
        self.nodes.push(n);
        self.next.push(vec![]);
        self.cells.entry(cell(n.at)).or_default().push(me);
        me
    }

    fn edge(&self, a: u32, b: u32, corner: Option<Vec3>, solid: bool, more: f64) -> Edge {
        let (x, y) = (&self.nodes[a as usize], &self.nodes[b as usize]);
        let way = corner.map_or(length(sub(x.at, y.at)), |c| length(sub(c, x.at)) + length(sub(c, y.at)));
        // The middle of a wide plate costs a little more, so the wires go beside the edge and have few bends
        let wide = 1.0 + 0.2 * (x.room.min(y.room) / 200.0).min(1.0);
        let cost = if solid { way * wide } else { air(way) };
        Edge { a, b, corner, solid, cost: cost + more }
    }

    /// Keeps the edges that nothing blocks
    fn join(&mut self, edges: Vec<Edge>) {
        let free = each(&edges, |_, e| self.open(*e));
        for e in free.into_iter().flatten() {
            let me = self.edges.len() as u32;
            self.edges.push(e);
            self.next[e.a as usize].push(me);
            self.next[e.b as usize].push(me);
        }
    }

    /// The edge if nothing blocks it, without its corner if only the straight way is free
    fn open(&self, e: Edge) -> Option<Edge> {
        let (a, b) = (self.nodes[e.a as usize].at, self.nodes[e.b as usize].at);
        match e.corner {
            Some(c) if self.world.free(a, c) && self.world.free(c, b) => Some(e),
            Some(_) if e.solid => None,
            _ => self.world.free(a, b).then_some(Edge { corner: None, ..e }),
        }
    }

    /// Nodes of a group around a point, the nearest first
    fn near(&self, p: Vec3, radius: f64, group: usize) -> Vec<(f64, u32)> {
        let (low, high) = (cell(p.map(|v| v - radius)), cell(p.map(|v| v + radius)));
        let mut out = vec![];
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    for &n in self.cells.get(&[x, y, z]).into_iter().flatten() {
                        let node = &self.nodes[n as usize];
                        let d = length(sub(node.at, p));
                        if node.group == group && d <= radius && d > 0.0 {
                            out.push((d, n));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// From a terminal to the first free place. If another item is directly before the terminal, the wire turns to the side between the two.
    fn lead(&self, e: &End) -> (Vec3, Vec3, Option<Turn>) {
        let along = |d: f64| add(e.at, scale(e.out, d));
        if let Some(d) = [LEAD, 8.0, 4.0].into_iter().find(|d| self.world.free(along(0.6), along(d + 4.0))) {
            return (along(d), e.out, None);
        }
        let gap = (1..=16).map(|k| k as f64 / 2.0).take_while(|d| self.world.free(along(0.1), along(*d))).last().unwrap_or(0.2);
        let bend = along(gap / 2.0);
        let t = self.world.scene.leaves[e.leaf].transform;
        let mut sides: Vec<Vec3> = (0..3).map(|i| t.direction(unit3(i))).filter(|d| dot(*d, e.out).abs() < 0.3).flat_map(|d| [d, scale(d, -1.0)]).collect();
        sides.sort_by(|a, b| b[2].total_cmp(&a[2]));
        let mut best: Option<(f64, Vec3, Vec3)> = None;
        for side in sides {
            for far in [10.0, 16.0, 22.0, 28.0, 36.0, 46.0, 58.0, 72.0] {
                let at = add(bend, scale(side, far));
                if !self.world.free(bend, at) || best.is_some_and(|b| b.0 <= far) {
                    break;
                }
                // Above the item that is in the way, or at least beside it
                if self.world.free(at, add(at, scale(e.out, LEAD))) && self.world.free(at, add(at, scale(side, LIFT))) {
                    best = Some((far, at, side));
                    break;
                }
            }
        }
        best.map_or((along(4.0), e.out, None), |(_, at, side)| (at, side, Some(Turn { at: bend, gap })))
    }

    /// A node before each terminal, and nodes at the corners of the devices, so a wire can go around them. A chosen part without a
    /// face for wires gets nodes at its corners too.
    fn terminals(&mut self, ends: &[Option<[End; 2]>], via: &[Vec<usize>]) -> Vec<Option<[Lead; 2]>> {
        let mut out = vec![];
        let mut devices: Vec<usize> = vec![];
        for v in via.iter().flatten() {
            if !devices.contains(v) && !self.nodes.iter().any(|n| n.leaf == *v) {
                devices.push(*v);
            }
        }
        let first = self.nodes.len() as u32;
        for pair in ends {
            out.push(pair.map(|p| p.map(|e| {
                if !devices.contains(&e.leaf) {
                    devices.push(e.leaf);
                }
                let (at, out, turn) = self.lead(&e);
                let group = self.world.group[e.leaf];
                Lead { node: self.node(Node { at, out, along: perpendicular(out), room: 10.0, group, solid: false, hole: false, leaf: e.leaf }), turn }
            })));
        }
        let mut edges = vec![];
        for leaf in devices {
            let (low, high) = self.world.local(leaf);
            let t = self.world.scene.leaves[leaf].transform;
            let group = self.world.group[leaf];
            let mut around = vec![];
            // At the foot the wire lies on what carries the device
            let up = (0..3).max_by(|a, b| t.direction(unit3(*a))[2].abs().total_cmp(&t.direction(unit3(*b))[2].abs())).unwrap();
            let foot = if t.direction(unit3(up))[2] > 0.0 { -1.0 } else { 1.0 };
            for n in 0..8usize {
                let side: Vec3 = [0, 1, 2].map(|i| if n >> i & 1 == 0 { -1.0 } else { 1.0 });
                let far = |i: usize| if i == up && side[i] == foot { -LIFT } else { LEAD };
                let p = [0, 1, 2].map(|i| if side[i] < 0.0 { low[i] - far(i) } else { high[i] + far(i) });
                let at = t.point(p);
                if at[2] < self.world.floor + LIFT || self.world.within(at).is_some() {
                    around.push(None);
                    continue;
                }
                let out = t.direction(unit(side).unwrap());
                around.push(Some(self.node(Node { at, out, along: perpendicular(out), room: 10.0, group, solid: false, hole: false, leaf })));
            }
            for n in 0..8usize {
                for i in 0..3 {
                    if let (0, Some(a), Some(b)) = (n >> i & 1, around[n], around[n | 1 << i]) {
                        edges.push(self.edge(a, b, None, false, 8.0));
                    }
                }
            }
        }
        // From the new nodes to the nearest free places on the faces, and to each other
        let new: Vec<u32> = (first..self.nodes.len() as u32).collect();
        let found = each(&new, |_, &n| {
            let me = self.nodes[n as usize];
            let (mut faces, mut others, mut out) = (0, 0, vec![]);
            for (_, m) in self.near(me.at, REACH, me.group).into_iter().filter(|(_, m)| *m < n).take(400) {
                let you = self.nodes[m as usize];
                let count = if you.solid { &mut faces } else { &mut others };
                if *count >= 8 {
                    continue;
                }
                let bend = corner(me.at, me.out, you.at, you.out).filter(|_| you.solid);
                let e = self.edge(n, m, bend, false, 4.0);
                if let Some(e) = self.open(e) {
                    *count += 1;
                    out.push(e);
                }
            }
            out
        });
        edges.extend(found.into_iter().flatten());
        self.join(edges);
        out
    }

    /// Ways over each joint
    fn crossings(&mut self) -> Vec<Vec<Cross>> {
        let mut out = vec![vec![]; self.groups.len()];
        let (mut islands, main) = self.islands();
        for g in 1..self.groups.len() {
            let group = self.groups[g].clone();
            // Nothing can go over a shaft that turns without a limit
            let Some([low, high]) = group.range else { continue };
            let below: HashSet<usize> = self.below(g);
            let member = |world: &World, i: usize| below.contains(&world.group[i]);
            let ends = [low, 0.0, high].map(|v| group.motion(v));
            // Nothing between the two points at rest and at both ends of the movement
            let open = |world: &World, p: Vec3, c: Vec3| ends.iter().all(|m| {
                let back = m.inverse();
                world.hit(p, m.point(c), |i| !member(world, i)).is_none() && world.hit(back.point(p), c, |i| member(world, i)).is_none()
            });
            let mut children: Vec<u32> = (0..self.nodes.len() as u32).filter(|n| self.nodes[*n as usize].group == g).collect();
            let mut found: Vec<Cross> = vec![];
            if group.kind == JointKind::Slider {
                let every = children.len().div_ceil(250).max(1);
                children = children.into_iter().step_by(every).collect();
                let half = scale(group.axis, (low + high) / 2.0);
                found = each(&children, |_, &c| {
                    let you = self.nodes[c as usize];
                    let target = add(you.at, half);
                    let mut list = vec![];
                    for radius in [120.0, 260.0] {
                        list = self.near(target, radius, group.parent);
                        if list.len() >= 4 {
                            break;
                        }
                    }
                    let mut out = vec![];
                    for (_, p) in list.into_iter().take(12) {
                        let me = self.nodes[p as usize];
                        if !open(&self.world, me.at, you.at) {
                            continue;
                        }
                        let far = ends.iter().map(|m| length(sub(me.at, m.point(you.at)))).fold(0.0, f64::max);
                        // The loop needs space, so it goes to the side where both faces look
                        let away = add(me.out, you.out);
                        let away = unit(sub(away, scale(group.axis, dot(away, group.axis)))).unwrap_or(perpendicular(group.axis));
                        out.push(Cross { parent: p, child: c, length: far * 1.04 + 10.0, cost: far * AIR, out: away });
                        if out.len() == 3 {
                            break;
                        }
                    }
                    out
                }).into_iter().flatten().collect();
            } else {
                // Points on the axis do not move. If no one is free, points beside it. The fixed parts must be near, or the wire hangs in the air.
                let side = perpendicular(group.axis);
                let sides = [side, cross(group.axis, side)];
                // More places, until one leads to the large faces on both sides of the joint
                let mut good = false;
                for (off, reach) in [(0.0, JUMP), (22.0, JUMP), (45.0, JUMP), (0.0, 200.0), (45.0, 200.0)] {
                    let turns: &[Vec3] = if off == 0.0 { &[[0.0; 3]] } else { &[sides[0], sides[1], scale(sides[0], -1.0), scale(sides[1], -1.0)] };
                    let places: Vec<Vec3> = (-24..=24).flat_map(|k| turns.iter().map(move |s| (k, *s))).map(|(k, s)| add(group.origin, add(scale(group.axis, k as f64 * 12.0), scale(s, off)))).collect();
                    let links = each(&places, |_, &p| {
                        let clear = [group.axis, sides[0], sides[1]].iter().all(|a| self.world.free(sub(p, scale(*a, 5.0)), add(p, scale(*a, 5.0)))) && self.world.within(p).is_none();
                        if !clear || p[2] < self.world.floor + 20.0 {
                            return None;
                        }
                        let parents: Vec<u32> = self.near(p, reach, group.parent).into_iter().take(16).map(|x| x.1).filter(|n| self.world.free(self.nodes[*n as usize].at, p)).take(4).collect();
                        let kids: Vec<u32> = self.near(p, 200.0, g).into_iter().take(16).map(|x| x.1).filter(|n| open(&self.world, p, self.nodes[*n as usize].at)).take(4).collect();
                        (!parents.is_empty() && !kids.is_empty()).then_some((p, parents, kids))
                    });
                    for (p, parents, kids) in links.into_iter().flatten() {
                        let near = self.nodes[parents[0] as usize];
                        good |= parents.iter().any(|n| islands.of(*n) == main[group.parent]) && kids.iter().any(|n| islands.of(*n) == main[g]);
                        let pivot = self.node(Node { at: p, group: group.parent, solid: false, hole: false, ..near });
                        let edges = parents.iter().map(|n| self.edge(*n, pivot, None, false, 4.0)).collect();
                        self.join(edges);
                        let island = islands.of(parents[0]);
                        islands.0.push(island);
                        for c in kids {
                            let you = self.nodes[c as usize].at;
                            let far = (0..=12).map(|k| group.motion(low + (high - low) * k as f64 / 12.0)).map(|m| length(sub(p, m.point(you)))).fold(length(sub(p, you)), f64::max);
                            found.push(Cross { parent: pivot, child: c, length: far, cost: air(far) + off, out: near.out });
                        }
                    }
                    if good {
                        break;
                    }
                }
            }
            out[g] = found;
        }
        out
    }

    /// Which places are joined, and the largest island of each group
    fn islands(&self) -> (Islands, Vec<u32>) {
        let mut islands = Islands((0..self.nodes.len() as u32).collect());
        self.edges.iter().for_each(|e| islands.join(e.a, e.b));
        let mut count: HashMap<u32, usize> = HashMap::new();
        let roots: Vec<u32> = (0..self.nodes.len() as u32).map(|n| islands.of(n)).collect();
        roots.iter().for_each(|r| *count.entry(*r).or_default() += 1);
        let mut main = vec![(0, u32::MAX); self.groups.len()];
        for (n, r) in self.nodes.iter().zip(&roots) {
            if count[r] > main[n.group].0 {
                main[n.group] = (count[r], *r);
            }
        }
        (islands, main.into_iter().map(|m| m.1).collect())
    }

    /// Joins the islands that a wire needs. The nearest free lines through the air do it, so this is only for places that the faces do not reach.
    fn bridges(&mut self, leads: &[Option<[Lead; 2]>], crossings: &[Vec<Cross>]) {
        let (mut islands, main) = self.islands();
        // Groups with a wire, and the joints that a wire goes over
        let (mut needed, mut over): (Vec<Vec<u32>>, HashSet<usize>) = (vec![], HashSet::new());
        for [a, b] in leads.iter().flatten() {
            // Ends that are joined already need nothing, for example on a second robot beside the first one
            if islands.of(a.node) != islands.of(b.node) {
                needed.extend([vec![a.node], vec![b.node]]);
            }
            over.extend(self.joints_between(self.nodes[a.node as usize].group, self.nodes[b.node as usize].group).iter().map(|j| j.0));
        }
        for c in over.iter().map(|g| &crossings[*g]).filter(|c| !c.is_empty()) {
            needed.push(c.iter().map(|c| c.parent).collect());
            needed.push(c.iter().map(|c| c.child).collect());
        }
        // Islands with nothing around them
        let mut alone: HashSet<u32> = HashSet::new();
        for from in needed {
            let main = main[self.nodes[from[0] as usize].group];
            // Each round adds one island, and all but a few are small
            for _ in 0..8 {
                let goal = islands.of(main);
                if from.iter().any(|n| islands.of(*n) == goal || alone.contains(&islands.of(*n))) {
                    break;
                }
                let edges = self.bridge(&from, &mut islands);
                if edges.is_empty() {
                    alone.extend(from.iter().map(|n| islands.of(*n)));
                    break;
                }
                while islands.0.len() < self.nodes.len() {
                    islands.0.push(islands.0.len() as u32);
                }
                edges.iter().for_each(|e| islands.join(e.a, e.b));
                self.join(edges);
            }
        }
    }

    /// Free lines from the islands of these places to something else in their group
    fn bridge(&mut self, from: &[u32], islands: &mut Islands) -> Vec<Edge> {
        const PLACES: usize = 48;
        const LINES: usize = 3;
        let group = self.nodes[from[0] as usize].group;
        let roots: HashSet<u32> = from.iter().map(|n| islands.of(*n)).collect();
        let of: Vec<u32> = (0..self.nodes.len() as u32).map(|n| islands.of(n)).collect();
        let mine: Vec<u32> = (0..self.nodes.len() as u32).filter(|n| self.nodes[*n as usize].group == group && roots.contains(&of[*n as usize])).collect();
        let mine: Vec<u32> = mine.iter().copied().step_by(mine.len().div_ceil(PLACES).max(1)).collect();
        let others = |p: Vec3| self.near(p, REACH, group).into_iter().filter(|(_, m)| !roots.contains(&of[*m as usize])).take(60).map(|x| x.1).collect::<Vec<u32>>();
        let direct = each(&mine, |_, &n| {
            let me = self.nodes[n as usize];
            others(me.at).into_iter().filter_map(|m| {
                let you = self.nodes[m as usize];
                self.open(self.edge(n, m, corner(me.at, me.out, you.at, you.out), false, 4.0))
            }).take(LINES).collect::<Vec<_>>()
        });
        let mut direct: Vec<Edge> = direct.into_iter().flatten().collect();
        if !direct.is_empty() {
            direct.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            direct.truncate(LINES);
            return direct;
        }
        // Around one more corner
        let around = each(&mine, |_, &n| {
            let me = self.nodes[n as usize];
            let mut best: Option<(f64, Vec3, u32, u32)> = None;
            for i in 0..3 {
                for far in [30.0, -30.0, 70.0, -70.0, 140.0, -140.0] {
                    let p = add(me.at, scale(unit3(i), far));
                    if p[2] < self.world.floor + LIFT || !self.world.free(me.at, p) {
                        continue;
                    }
                    if let Some(m) = others(p).into_iter().find(|m| self.world.free(p, self.nodes[*m as usize].at)) {
                        let way = far.abs() + length(sub(self.nodes[m as usize].at, p));
                        if best.is_none_or(|b| way < b.0) {
                            best = Some((way, p, n, m));
                        }
                    }
                }
            }
            best
        });
        let Some((_, at, n, m)) = around.into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) else { return vec![] };
        let node = self.node(Node { at, solid: false, hole: false, room: 10.0, ..self.nodes[n as usize] });
        vec![self.edge(n, node, None, false, 4.0), self.edge(node, m, None, false, 4.0)]
    }

    /// A group and everything that it carries
    fn below(&self, g: usize) -> HashSet<usize> {
        let mut out = HashSet::from([g]);
        for (i, x) in self.groups.iter().enumerate().skip(g + 1) {
            if out.contains(&x.parent) {
                out.insert(i);
            }
        }
        out
    }

    /// The joints between two groups: the group below the joint, and true for the way up
    fn joints_between(&self, a: usize, b: usize) -> Vec<(usize, bool)> {
        let up = |mut g: usize| {
            let mut list = vec![g];
            while g != 0 {
                g = self.groups[g].parent;
                list.push(g);
            }
            list
        };
        let (one, two) = (up(a), up(b));
        let shared = one.iter().find(|g| two.contains(g)).copied().unwrap_or(0);
        let there = one.iter().take_while(|g| **g != shared).map(|g| (*g, true));
        let mut back: Vec<(usize, bool)> = two.iter().take_while(|g| **g != shared).map(|g| (*g, false)).collect();
        back.reverse();
        there.chain(back).collect()
    }

    fn why(&self, ends: &[End; 2], [a, b]: [u32; 2]) -> Why {
        let endless = self.joints_between(self.nodes[a as usize].group, self.nodes[b as usize].group).into_iter().find(|j| self.groups[j.0].range.is_none());
        if let Some((_, j)) = endless.and_then(|j| self.groups[j.0].joint) {
            return Why::Endless(j);
        }
        let closed = [(a, ends[0].leaf), (b, ends[1].leaf)].into_iter().find(|(n, _)| self.next[*n as usize].is_empty());
        closed.and_then(|(_, l)| self.world.scene.leaves[l].path.last()).map_or(Why::NoWay, |id| Why::Closed(*id))
    }

    fn wires(&self, wires: &[&Wire], ends: &[Option<[End; 2]>], leads: &[Option<[Lead; 2]>], via: &[Vec<usize>], crossings: &[Vec<Cross>]) -> Routes {
        let mut out = Routes::default();
        let mut used = vec![false; self.edges.len()];
        let mut bundle = Bundle::default();
        let mut search = Search::new(self.nodes.len());
        let mut order: Vec<usize> = (0..wires.len()).collect();
        // Thick wires first; the thin ones go on top of them
        let rank = |k: WireKind| match k {
            WireKind::Positive | WireKind::Negative => 0,
            WireKind::Power => 1,
            WireKind::Phase => 2,
            WireKind::Can => 3,
            WireKind::Network => 4,
            WireKind::Signal => 5,
        };
        order.sort_by_key(|i| (rank(wires[*i].kind), wires[*i].channel, *i));
        for i in order {
            let (Some(pair), Some(leads)) = (&ends[i], &leads[i]) else { continue };
            let [a, b] = [leads[0].node, leads[1].node];
            let stops: Vec<Vec<u32>> = via[i].iter().map(|v| (0..self.nodes.len() as u32).filter(|n| self.nodes[*n as usize].leaf == *v).collect()).collect();
            let along = (!stops.is_empty()).then(|| search.along(self, &used, crossings, a, b, &stops)).flatten();
            if along.is_none() && !stops.is_empty() {
                out.astray.push(wires[i].id);
            }
            let Some(pieces) = along.or_else(|| search.way(self, &used, crossings, a, b)) else {
                out.lost.push(wires[i].id);
                out.why.push(self.why(pair, [a, b]));
                continue;
            };
            for e in pieces.iter().flat_map(|p| &p.0) {
                used[e.0 as usize] = true;
                out.cuts.extend(self.cuts.get(&e.0).map(|c| (wires[i].id, *c)));
            }
            out.cables.push(bundle.cable(self, wires[i].id, pair, leads, pieces));
        }
        out.cables.sort_by_key(|c| wires.iter().position(|w| w.id == c.wire));
        out.clips = bundle.clips;
        out.grommets = bundle.grommets;
        out
    }

    /// The last look at the finished lines, without the two devices at the ends
    fn buried(&self, wires: &[&Wire], ends: &[Option<[End; 2]>], cables: &mut [Cable]) {
        let known: HashMap<Id, [usize; 2]> = wires.iter().zip(ends).filter_map(|(w, e)| Some((w.id, e.as_ref()?.map(|e| e.leaf)))).collect();
        let found = each(cables, |_, c| {
            let own = known[&c.wire];
            let mut hits: Vec<Id> = vec![];
            for (n, r) in c.runs.iter().enumerate() {
                for (k, w) in r.points.windows(2).enumerate() {
                    // Only the pieces at the terminals touch their device
                    let at_end = [n == 0 && k < 2, n + 1 == c.runs.len() && k + 3 >= r.points.len()];
                    let counts = |i: usize| !(at_end[0] && i == own[0]) && !(at_end[1] && i == own[1]);
                    if let Some(id) = self.world.hit(w[0].0, w[1].0, counts).and_then(|i| self.world.scene.leaves[i].path.last().copied()).filter(|id| !hits.contains(id)) {
                        hits.push(id);
                    }
                }
            }
            hits
        });
        for (c, hits) in cables.iter_mut().zip(found) {
            c.buried = hits;
        }
    }

    /// Items that go through a wire while one joint moves from one end to the other
    fn pinched(&self, document: &Document, rest: &HashMap<Id, f64>, cables: &mut [Cable]) {
        if self.groups.len() < 2 {
            return;
        }
        let mut poses: Vec<Vec<Transform>> = vec![];
        for j in masters(document) {
            let Some([low, high]) = j.limits else { continue };
            for v in [low, (low + high) / 2.0, high] {
                let mut values = rest.clone();
                values.insert(j.id, v);
                poses.push(moved(document, &self.groups, &values));
            }
        }
        // The spinning shafts were refused before; a pair of groups that keeps its place needs no look
        let same = |a: &Transform, b: &Transform| length(sub(a.at, b.at)) < 0.01 && a.rotation.iter().zip(&b.rotation).all(|(x, y)| (x - y).abs() < 1e-6);
        let members: Vec<bool> = (0..self.groups.len()).map(|g| self.world.group.contains(&g)).collect();
        let jobs: Vec<(usize, usize, usize)> = poses.iter().enumerate().flat_map(|(p, pose)| {
            let members = &members;
            (0..pose.len()).flat_map(move |g| (0..pose.len()).filter(move |k| members[*k] && !same(&pose[g], &pose[*k])).map(move |k| (p, g, k)))
        }).collect();
        let found = each(cables, |_, c| {
            let mut hits: Vec<Id> = vec![];
            for (p, g, k) in &jobs {
                let to = poses[*p][*k].inverse().then_local(&poses[*p][*g]);
                for r in c.runs.iter().filter(|r| r.group == *g) {
                    for w in r.points.windows(2) {
                        if let Some(i) = self.world.hit(to.point(w[0].0), to.point(w[1].0), |i| self.world.group[i] == *k) {
                            let id = self.world.scene.leaves[i].path.last().copied();
                            hits.extend(id.filter(|id| !hits.contains(id)));
                        }
                    }
                }
            }
            hits
        });
        for (c, hits) in cables.iter_mut().zip(found) {
            c.pinched = hits;
        }
    }
}

/// The first free place for the wire of a terminal
#[derive(Clone, Copy)]
struct Lead {
    node: u32,
    turn: Option<Turn>,
}

/// Where the wire turns directly before a terminal, and the space there
#[derive(Clone, Copy)]
struct Turn {
    at: Vec3,
    gap: f64,
}

/// Places that are joined have the same first place
struct Islands(Vec<u32>);

impl Islands {
    fn of(&mut self, n: u32) -> u32 {
        let mut at = n;
        while self.0[at as usize] != at {
            self.0[at as usize] = self.0[self.0[at as usize] as usize];
            at = self.0[at as usize];
        }
        at
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b) as usize] = a.min(b);
    }
}

/// Edges in their order with the node where each one starts, and the joint at the end
type Piece = (Vec<(u32, u32)>, Option<Cross>, u32);

/// For each joint: where the way in the group before it came from, and the crossing that leads to each place behind it
type Layers = Vec<(Vec<u32>, HashMap<u32, Cross>)>;

struct Search {
    cost: Vec<f32>,
    from: Vec<u32>,
    round: Vec<u32>,
    now: u32,
}

impl Search {
    fn new(n: usize) -> Search {
        Search { cost: vec![0.0; n], from: vec![0; n], round: vec![0; n], now: 0 }
    }

    fn reached(&self, n: u32) -> bool {
        self.round[n as usize] == self.now
    }

    /// Costs from the seeds to all nodes, or until `goal`
    fn spread(&mut self, net: &Net, used: &[bool], seeds: &[(u32, f32)], goal: Option<u32>) {
        self.now += 1;
        let ahead = |n: u32| goal.map_or(0.0, |g| (length(sub(net.nodes[n as usize].at, net.nodes[g as usize].at)) * SHARED) as f32);
        let mut open: BinaryHeap<Reverse<(u32, u32)>> = BinaryHeap::new();
        for (n, c) in seeds {
            if !self.reached(*n) || *c < self.cost[*n as usize] {
                (self.cost[*n as usize], self.from[*n as usize], self.round[*n as usize]) = (*c, u32::MAX, self.now);
                open.push(Reverse(((c + ahead(*n)).to_bits(), *n)));
            }
        }
        while let Some(Reverse((sum, n))) = open.pop() {
            let here = self.cost[n as usize];
            if f32::from_bits(sum) > here + ahead(n) + 1e-3 {
                continue;
            }
            if goal == Some(n) {
                return;
            }
            for e in &net.next[n as usize] {
                let edge = &net.edges[*e as usize];
                let m = edge.other(n);
                let c = here + (edge.cost * if used[*e as usize] { SHARED } else { 1.0 }) as f32;
                if !self.reached(m) || c < self.cost[m as usize] {
                    (self.cost[m as usize], self.from[m as usize], self.round[m as usize]) = (c, *e, self.now);
                    open.push(Reverse(((c + ahead(m)).to_bits(), m)));
                }
            }
        }
    }

    /// Back from a node to a seed
    fn back(&self, net: &Net, from: &[u32], mut n: u32) -> (Vec<(u32, u32)>, u32) {
        let mut out = vec![];
        while from[n as usize] != u32::MAX {
            let e = from[n as usize];
            n = net.edges[e as usize].other(n);
            out.push((e, n));
        }
        out.reverse();
        (out, n)
    }

    /// The way along the chosen parts, in their order. On each part the place is taken that makes the way so far and the distance to the end short.
    fn along(&mut self, net: &Net, used: &[bool], crossings: &[Vec<Cross>], a: u32, b: u32, stops: &[Vec<u32>]) -> Option<Vec<Piece>> {
        let mut out: Vec<Piece> = vec![];
        let mut here = a;
        for stop in stops.iter().map(Some).chain([None]) {
            let mut next = match stop {
                None => self.way(net, used, crossings, here, b)?,
                Some(places) => {
                    let layers = self.layers(net, used, crossings, here, net.nodes[*places.first()? as usize].group, None)?;
                    let sum = |n: u32| f64::from(self.cost[n as usize]) + length(sub(net.nodes[n as usize].at, net.nodes[b as usize].at));
                    let best = places.iter().copied().filter(|n| self.reached(*n)).min_by(|x, y| sum(*x).total_cmp(&sum(*y)))?;
                    here = best;
                    self.trace(net, layers, best)
                }
            };
            // The last piece and the first new one are on the same group
            if let Some((edges, ..)) = out.pop() {
                let (more, hop, end) = next.remove(0);
                next.insert(0, ([edges, more].concat(), hop, end));
            }
            out.extend(next);
        }
        Some(out)
    }

    fn way(&mut self, net: &Net, used: &[bool], crossings: &[Vec<Cross>], a: u32, b: u32) -> Option<Vec<Piece>> {
        let layers = self.layers(net, used, crossings, a, net.nodes[b as usize].group, Some(b))?;
        self.reached(b).then(|| self.trace(net, layers, b))
    }

    /// Costs from `a` to the places of a group, over all joints between
    fn layers(&mut self, net: &Net, used: &[bool], crossings: &[Vec<Cross>], a: u32, group: usize, goal: Option<u32>) -> Option<Layers> {
        let joints = net.joints_between(net.nodes[a as usize].group, group);
        let mut seeds = vec![(a, 0.0f32)];
        // For each joint: the way back in the group before it, and the crossing that leads to each seed
        let mut layers: Layers = vec![];
        for (g, up) in joints {
            self.spread(net, used, &seeds, None);
            let mut best: HashMap<u32, (f32, Cross)> = HashMap::new();
            for c in &crossings[g] {
                let (here, there) = if up { (c.child, c.parent) } else { (c.parent, c.child) };
                if !self.reached(here) {
                    continue;
                }
                let sum = self.cost[here as usize] + c.cost as f32;
                if best.get(&there).is_none_or(|(old, _)| sum < *old) {
                    best.insert(there, (sum, Cross { parent: here, child: there, ..*c }));
                }
            }
            if best.is_empty() {
                return None;
            }
            seeds = best.iter().map(|(n, (c, _))| (*n, *c)).collect();
            seeds.sort_by_key(|s| s.0);
            layers.push((self.from.clone(), best.into_iter().map(|(n, (_, c))| (n, c)).collect()));
        }
        self.spread(net, used, &seeds, goal);
        Some(layers)
    }

    /// The pieces of the way that ends at `b`
    fn trace(&self, net: &Net, layers: Layers, b: u32) -> Vec<Piece> {
        let (edges, mut start) = self.back(net, &self.from, b);
        let mut out: Vec<Piece> = vec![(edges, None, b)];
        for (from, crossings) in layers.into_iter().rev() {
            let c = crossings[&start];
            let (edges, first) = self.back(net, &from, c.parent);
            out.push((edges, Some(c), c.parent));
            start = first;
        }
        out.reverse();
        out
    }
}

/// Places of the wires that go side by side
#[derive(Default)]
struct Bundle {
    slots: HashMap<u32, Vec<usize>>,
    /// Direction to the side, the same for all wires on an edge
    sides: HashMap<u32, Vec3>,
    clip_of: HashMap<u32, usize>,
    clips: Vec<Clip>,
    grommets: Vec<Grommet>,
}

/// Column and row of a place in a bundle
fn place(slot: usize, room: f64) -> [f64; 2] {
    let wide = if room > 16.0 { 5 } else if room > 9.0 { 3 } else { 1 };
    let (row, k) = (slot / wide, slot % wide);
    let column = k.div_ceil(2) as f64 * if k % 2 == 1 { 1.0 } else { -1.0 };
    [column * PITCH, row as f64 * PITCH * 0.87]
}

/// One straight piece: where it starts, the direction away from the face, to the side, and the space to each side
struct Leg {
    from: Vec3,
    to: Vec3,
    out: Vec3,
    side: Vec3,
    room: f64,
}

/// Moves a corner so that both pieces keep their distance
fn shift(before: Option<&Leg>, after: Option<&Leg>, slot: usize) -> Vec3 {
    let one = |l: &Leg| {
        let [x, z] = place(slot, l.room);
        (scale(l.side, x), scale(l.out, z))
    };
    let meet = |(a, da): (Vec3, f64), (b, db): (Vec3, f64)| {
        // The point with these distances in both directions
        let c = dot(a, b);
        if c.abs() > 0.95 { scale(add(scale(a, da), scale(b, db * c.signum())), if c > 0.0 { 0.5 } else { 0.0 }) } else {
            let k = 1.0 - c * c;
            add(scale(a, (da - c * db) / k), scale(b, (db - c * da) / k))
        }
    };
    match (before, after) {
        (Some(a), Some(b)) => {
            let ([xa, za], [xb, zb]) = (place(slot, a.room), place(slot, b.room));
            let p = add(meet((a.side, xa), (b.side, xb)), meet((a.out, za), (b.out, zb)));
            let most = 2.5 * PITCH * (1 + slot / 3) as f64;
            let l = length(p);
            if l > most { scale(p, most / l) } else { p }
        }
        (Some(a), None) | (None, Some(a)) => { let (x, z) = one(a); add(x, z) }
        (None, None) => [0.0; 3],
    }
}

/// A wire that turns down to the face at once does not go up the complete way first
fn lead(net: &Net, end: &End, points: &mut [(Vec3, Vec3)]) {
    if points.len() < 2 {
        return;
    }
    let [far, next] = [0, 1].map(|i| dot(sub(points[i].0, end.at), end.out));
    let near = add(end.at, scale(end.out, next.max(3.0)));
    if next < far && net.world.free(add(end.at, scale(end.out, 0.6)), near) && net.world.free(near, points[1].0) {
        points[0].0 = near;
    }
}

impl Bundle {
    fn cable(&mut self, net: &Net, wire: Id, ends: &[End; 2], leads: &[Lead; 2], pieces: Vec<Piece>) -> Cable {
        // The lowest place that is free on the whole way
        let solid = |e: u32| net.edges[e as usize].solid;
        let slot = (0..).find(|s| pieces.iter().flat_map(|p| &p.0).all(|(e, _)| !solid(*e) || self.slots.get(e).is_none_or(|l| !l.contains(s)))).unwrap_or(0);
        let (mut runs, mut hops) = (vec![], vec![]);
        let (mut hangs, mut free) = (0.0f64, 0.0);
        let last = pieces.len() - 1;
        for (n, (edges, hop, end)) in pieces.into_iter().enumerate() {
            let mut legs: Vec<Leg> = vec![];
            let mut since = 0.0;
            for (e, from) in &edges {
                let edge = net.edges[*e as usize];
                let (a, b) = (net.nodes[*from as usize], net.nodes[edge.other(*from) as usize]);
                let way = unit(sub(b.at, a.at)).unwrap_or(a.along);
                // The side of the edge, if another wire gave it, else the one of the last piece
                let before = legs.last().map(|l| (l.side, l.out, unit(sub(l.to, l.from)).unwrap_or(way)));
                let first = unit(cross(a.out, way)).unwrap_or(a.along);
                let turned = before.map_or(first, |(side, out, dir)| if dot(cross(out, dir), side) < 0.0 { scale(first, -1.0) } else { first });
                let side = *self.sides.entry(*e).or_insert(turned);
                let sign = if dot(side, first) < 0.0 { -1.0 } else { 1.0 };
                let mut leg = |from: Vec3, to: Vec3, out: Vec3, room: f64| {
                    let Some(way) = unit(sub(to, from)) else { return };
                    let side = unit(cross(out, way)).map_or(side, |s| scale(s, sign));
                    legs.push(Leg { from, to, out, side, room });
                };
                let air = |n: &Node| if n.solid { n.room } else { 10.0 };
                match edge.corner {
                    Some(c) => (leg(a.at, c, a.out, air(&a)), leg(c, b.at, b.out, air(&b))),
                    None => (leg(a.at, b.at, if a.solid { a.out } else { b.out }, air(&a).min(air(&b))), ()),
                };
                if edge.solid {
                    self.slots.entry(*e).or_default().push(slot);
                    self.hold(*e, &a, &b, side, slot, &mut since);
                    free = 0.0;
                } else {
                    since = 0.0;
                    free += edge.corner.map_or(length(sub(b.at, a.at)), |c| length(sub(c, a.at)) + length(sub(c, b.at)));
                    hangs = hangs.max(free);
                }
            }
            let mut points: Vec<(Vec3, Vec3)> = vec![];
            let mut shifts: Vec<Vec3> = vec![];
            for i in 0..=legs.len() {
                let (before, after) = (i.checked_sub(1).map(|i| &legs[i]), legs.get(i));
                let Some(at) = after.map(|l| l.from).or(before.map(|l| l.to)) else { break };
                // The nodes before the terminals and at the joints stay where they are
                let fixed = i == 0 || i == legs.len();
                let out = after.or(before).map_or([0.0, 0.0, 1.0], |l| l.out);
                points.push((at, out));
                shifts.push(if fixed { [0.0; 3] } else { shift(before, after, slot) });
            }
            // The search looked at the middle of the bundle. Where the place beside it is not free, the wire goes nearer to the middle.
            for part in [0.5, 0.0, 0.0] {
                let placed: Vec<Vec3> = points.iter().zip(&shifts).map(|(p, s)| add(p.0, *s)).collect();
                let tight: Vec<usize> = (1..placed.len()).filter(|i| !net.world.free(placed[i - 1], placed[*i])).flat_map(|i| [i - 1, i]).collect();
                if tight.is_empty() {
                    break;
                }
                tight.into_iter().for_each(|i| shifts[i] = scale(shifts[i], part));
            }
            points.iter_mut().zip(shifts).for_each(|(p, s)| p.0 = add(p.0, s));
            if points.is_empty() {
                let node = net.nodes[end as usize];
                points.push((node.at, node.out));
            }
            if n == 0 {
                match leads[0].turn {
                    None => lead(net, &ends[0], &mut points),
                    Some(t) => points.insert(0, (t.at, points[0].1)),
                }
                points.insert(0, (ends[0].at, points[0].1));
            }
            if n == last {
                points.reverse();
                match leads[1].turn {
                    None => lead(net, &ends[1], &mut points),
                    Some(t) => points.insert(0, (t.at, points[0].1)),
                }
                points.reverse();
                points.push((ends[1].at, points[points.len() - 1].1));
            }
            runs.push(Run { group: net.nodes[end as usize].group, points });
            hops.extend(hop.map(|c| Hop { length: c.length, out: c.out }));
        }
        let squeezed = leads.iter().filter_map(|l| Some(l.turn?.gap)).reduce(f64::min);
        let mut cable = Cable { wire, runs, hops, length: 0.0, estimated: [ends[0].estimated, ends[1].estimated], pinched: vec![], buried: vec![], squeezed, hangs };
        cable.length = cable.runs.iter().flat_map(|r| r.points.windows(2)).map(|w| length(sub(w[1].0, w[0].0))).sum::<f64>() + cable.hops.iter().map(|h| h.length).sum::<f64>();
        cable
    }

    /// Puts the wire in the clip or the hole of this edge. The first wire of a bundle decides where the clips are.
    #[allow(clippy::too_many_arguments)]
    fn hold(&mut self, e: u32, a: &Node, b: &Node, side: Vec3, slot: usize, since: &mut f64) {
        let way = sub(b.at, a.at);
        let far = length(way);
        if a.hole && b.hole {
            let at = scale(add(a.at, b.at), 0.5);
            match self.grommets.iter_mut().find(|g| length(sub(g.at, at)) < 1.0) {
                Some(g) => g.wires += 1,
                None => self.grommets.push(Grommet { group: a.group, at, axis: a.out, diameter: a.room * 2.0, wires: 1 }),
            }
            return;
        }
        if let Some(c) = self.clip_of.get(&e) {
            let c = &mut self.clips[*c];
            c.wires += 1;
            c.slots.push(slot);
            *since = far / 2.0;
            return;
        }
        *since += far;
        if *since >= CLIP && dot(a.out, b.out) > 0.99 && far > 12.0 && self.slots[&e].len() == 1 {
            self.clip_of.insert(e, self.clips.len());
            let along = scale(way, 1.0 / far);
            // The width goes in the direction of `side`
            let out = if dot(cross(a.out, along), side) < 0.0 { (scale(along, -1.0), a.out) } else { (along, a.out) };
            self.clips.push(Clip { group: a.group, at: scale(add(a.at, b.at), 0.5), along: out.0, out: out.1, slots: vec![slot], room: a.room.min(b.room), wires: 1 });
            *since = far / 2.0;
        }
    }
}

/// Rounds the corners of a line
fn smooth(points: &[Vec3], radius: f64) -> Vec<Vec3> {
    let mut p: Vec<Vec3> = vec![];
    for q in points {
        if p.last().is_none_or(|l| length(sub(*l, *q)) > 0.5) {
            p.push(*q);
        }
    }
    if p.len() < 3 {
        return p;
    }
    let mut out = vec![p[0]];
    for w in p.windows(3) {
        let (before, after) = (sub(w[0], w[1]), sub(w[2], w[1]));
        let (la, lb) = (length(before), length(after));
        if dot(before, after) < -0.9995 * la * lb {
            continue;
        }
        let r = radius.min(la / 2.0).min(lb / 2.0);
        let (from, to) = (add(w[1], scale(before, r / la)), add(w[1], scale(after, r / lb)));
        for k in 0..=5 {
            let t = k as f64 / 5.0;
            let q = add(add(scale(from, (1.0 - t) * (1.0 - t)), scale(w[1], 2.0 * t * (1.0 - t))), scale(to, t * t));
            if length(sub(*out.last().unwrap(), q)) > 0.05 {
                out.push(q);
            }
        }
    }
    out.push(p[p.len() - 1]);
    out
}

/// A loop with the given length between two points
fn hang(a: Vec3, b: Vec3, long: f64, out: Vec3) -> Vec<Vec3> {
    let curve = |h: f64| -> Vec<Vec3> {
        (1..16).map(|k| k as f64 / 16.0).map(|t| add(add(scale(a, 1.0 - t), scale(b, t)), scale(out, h * 4.0 * t * (1.0 - t)))).collect()
    };
    let measure = |h: f64| [vec![a], curve(h), vec![b]].concat().windows(2).map(|w| length(sub(w[1], w[0]))).sum::<f64>();
    if long < length(sub(b, a)) + 3.0 {
        return vec![];
    }
    let (mut low, mut high) = (0.0, long);
    for _ in 0..18 {
        let middle = (low + high) / 2.0;
        if measure(middle) < long { low = middle } else { high = middle }
    }
    curve(low)
}

fn small(p: Vec3) -> [f32; 3] {
    p.map(|v| v as f32)
}

impl Routes {
    /// The wires with the joints at the given values
    pub fn drawn(&self, document: &Document, values: &HashMap<Id, f64>) -> Vec<Drawn> {
        let by = moved(document, &self.groups, values);
        self.cables.iter().map(|c| {
            let mut line: Vec<Vec3> = vec![];
            for (i, r) in c.runs.iter().enumerate() {
                let placed: Vec<Vec3> = r.points.iter().map(|p| by[r.group].point(p.0)).collect();
                if let Some(h) = i.checked_sub(1).map(|i| c.hops[i]) {
                    line.extend(hang(line[line.len() - 1], placed[0], h.length, by[c.runs[i - 1].group].direction(h.out)));
                }
                line.extend(placed);
            }
            let out = by[c.runs[0].group].direction(c.runs[0].points[0].1);
            Drawn { wire: c.wire, points: smooth(&line, 10.0).into_iter().map(small).collect(), out: small(out) }
        }).collect()
    }

    /// Clips and grommets
    pub fn marks(&self, document: &Document, values: &HashMap<Id, f64>) -> (Vec<Mark>, Vec<Mark>) {
        let by = moved(document, &self.groups, values);
        let clips = self.clips.iter().map(|c| {
            let places: Vec<[f64; 2]> = c.slots.iter().map(|s| place(*s, c.room)).collect();
            let low = places.iter().map(|p| p[0]).fold(f64::MAX, f64::min) - PITCH / 2.0;
            let high = places.iter().map(|p| p[0]).fold(f64::MIN, f64::max) + PITCH / 2.0;
            let top = places.iter().map(|p| p[1]).fold(0.0, f64::max) + LIFT + PITCH / 2.0;
            let side = cross(c.out, c.along);
            // From the face to above the highest wire
            let at = add(c.at, add(scale(side, (low + high) / 2.0), scale(c.out, top / 2.0 - LIFT)));
            Mark { at: by[c.group].point(at), along: by[c.group].direction(c.along), out: by[c.group].direction(c.out), size: [high - low, top], wires: c.wires }
        });
        let holes = self.grommets.iter().map(|g| Mark {
            at: by[g.group].point(g.at), along: by[g.group].direction(perpendicular(g.axis)), out: by[g.group].direction(g.axis), size: [g.diameter, 0.0], wires: g.wires,
        });
        (clips.collect(), holes.collect())
    }

    /// Middle of a wire with the joints at rest
    pub fn middle(&self, wire: Id) -> Option<Vec3> {
        let points: Vec<Vec3> = self.cable(wire)?.runs.iter().flat_map(|r| r.points.iter().map(|p| p.0)).collect();
        let (mut sum, mut long) = ([0.0; 3], 0.0);
        for w in points.windows(2) {
            let l = length(sub(w[1], w[0]));
            (sum, long) = (add(sum, scale(add(w[0], w[1]), l / 2.0)), long + l);
        }
        (long > 0.0).then(|| scale(sum, 1.0 / long))
    }

    pub fn cable(&self, wire: Id) -> Option<&Cable> {
        self.cables.iter().find(|c| c.wire == wire)
    }
}
