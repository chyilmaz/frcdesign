//! Holes for cables: where a hole in a plate makes the way of the wires shorter. The search gets a place through the plate at each spot
//! where a hole fits; what the wires then use is a proposal, which the person accepts as one step.

use super::*;
use crate::wires::diameter;
use frc_model::{Feature, FeatureKind, Frame};

/// A thicker part gets no hole
const PLATE: f64 = 13.0;
/// A hole must save about this length, or a wire goes around
const WORTH: f64 = 150.0;
/// Material that stays around a hole, and its smallest radius so that a wire uses it
const RIM: f64 = 3.0;
const SMALLEST: f64 = super::super::surface::HOLE;
/// Wires that go through one plate nearer than this share the hole
const TOGETHER: f64 = 30.0;

/// A place through a plate in the coordinates of its part: on the face, with the direction out of it
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    leaf: usize,
    at: Vec3,
    out: Vec3,
}

#[derive(Clone, Debug, Serialize)]
pub struct Hole {
    pub part: Id,
    pub instance: Id,
    /// How many times the robot has this part; each one gets the hole
    pub uses: usize,
    pub at: Vec3,
    pub out: Vec3,
    pub diameter: f64,
    /// Of the plate
    pub thickness: f64,
    /// Inside of the grommet
    pub inner: f64,
    pub wires: Vec<Id>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Holes {
    pub holes: Vec<Hole>,
    /// Bundles that are too thick for the place
    pub skipped: usize,
    /// How much shorter all wires together get
    pub saved_mm: f64,
}

/// Outside of a bundle. Two wires are as wide as both; more of them fill about 60 % of a circle.
fn bundle(wires: &[f64]) -> f64 {
    let (one, two) = wires.iter().fold((0.0f64, 0.0f64), |(a, b), d| if *d > a { (*d, a) } else { (a, b.max(*d)) });
    (one + two).max(if wires.len() > 2 { (wires.iter().map(|d| d * d).sum::<f64>() / 0.6).sqrt() } else { 0.0 })
}

/// Thickness of the material before a place on a face, if it is a plate there and around it
fn plate(body: &Body, at: Vec3, out: Vec3, radius: f64) -> Option<f64> {
    let tree = body.tree();
    let one = |p: Vec3| tree.first(p, scale(out, -1.0)).filter(|[near, far]| *near < LIFT + 1.0 && far - near < PLATE);
    let [near, far] = one(at)?;
    let x = perpendicular(out);
    let y = cross(out, x);
    // Two circles, so that no screw hole is missed between the lines
    let same = (0..36).all(|k| {
        let (radius, turn) = (if k < 24 { radius } else { radius / 2.0 }, k as f64 * std::f64::consts::TAU / if k < 24 { 24.0 } else { 12.0 });
        one(add(at, add(scale(x, radius * turn.cos()), scale(y, radius * turn.sin())))).is_some_and(|[a, b]| (a - near).abs() < 0.2 && (b - far).abs() < 0.2)
    });
    same.then_some(far - near)
}

impl Net<'_> {
    /// Places through the plates that belong to the team
    pub(super) fn cuts(&mut self) {
        let spots: Vec<u32> = (0..self.nodes.len() as u32).filter(|n| self.nodes[*n as usize].solid && !self.nodes[*n as usize].hole).collect();
        let found = each(&spots, |_, &n| {
            let me = self.nodes[n as usize];
            let leaf = &self.world.scene.leaves[me.leaf];
            if !matches!(self.world.scene.shapes[leaf.shape].origin, Origin::Part(_)) {
                return None;
            }
            let back = leaf.transform.inverse();
            let (at, out) = (back.point(me.at), back.direction(me.out));
            let thick = plate(self.world.body(me.leaf)?, at, out, SMALLEST + RIM)?;
            let there = sub(me.at, scale(me.out, thick + 2.0 * LIFT));
            let free = there[2] > self.world.floor + LIFT && self.world.within(there).is_none() && self.world.hit(me.at, there, |k| k != me.leaf).is_none();
            free.then(|| (n, Node { at: there, out: scale(me.out, -1.0), ..me }, thick, Cut { leaf: me.leaf, at: sub(at, scale(out, LIFT)), out }))
        });
        let mut edges = vec![];
        for (n, node, thick, cut) in found.into_iter().flatten() {
            let near: Vec<u32> = self.near(node.at, 1.6 * super::super::surface::STEP, node.group).into_iter().take(6).map(|x| x.1).collect();
            let me = self.node(node);
            edges.extend(near.into_iter().map(|m| self.edge(me, m, None, true, 0.0)));
            let e = self.edges.len() as u32;
            self.edges.push(Edge { a: n, b: me, corner: None, solid: true, cost: thick + 2.0 * LIFT + WORTH });
            self.next[n as usize].push(e);
            self.next[me as usize].push(e);
            self.cuts.insert(e, cut);
        }
        self.join(edges);
    }
}

impl Cache {
    /// Holes that make the wires shorter. `wall` is the wall of the rubber ring in the hole.
    pub fn holes(&self, document: &Document, library: &Library, bodies: &[Option<Arc<Body>>], wall: f64) -> Holes {
        if document.wires.is_empty() {
            return Holes::default();
        }
        let rest = at_rest(document);
        let scene = Scene::of(document, library, &rest);
        let now = self.routes(document, library, bodies);
        let next = self.search(document, library, &scene, bodies, &rest, true);
        let mut groups: Vec<(Cut, Vec<Id>)> = vec![];
        for (wire, cut) in &next.cuts {
            let part = |c: &Cut| scene.leaves[c.leaf].shape;
            // From both sides of the plate it is the same hole
            let beside = |c: &Cut| {
                let d = sub(c.at, cut.at);
                length(sub(d, scale(cut.out, dot(d, cut.out)))) < TOGETHER && dot(c.out, cut.out).abs() > 0.99
            };
            match groups.iter_mut().find(|(c, _)| part(c) == part(cut) && beside(c)) {
                Some((_, wires)) if !wires.contains(wire) => wires.push(*wire),
                Some(_) => {}
                None => groups.push((*cut, vec![*wire])),
            }
        }
        let mut out = Holes::default();
        for (cut, wires) in groups {
            let leaf = &scene.leaves[cut.leaf];
            let (Origin::Part(part), Some(instance), Some(body)) = (&scene.shapes[leaf.shape].origin, leaf.path.last(), bodies[leaf.shape].as_deref()) else { continue };
            let mine = document.wires.iter().filter(|w| wires.contains(&w.id));
            let sizes: Vec<f64> = mine.flat_map(|w| vec![diameter(w); w.kind.conductors().unwrap_or(1) as usize]).collect();
            let hole = (((bundle(&sizes) + 2.0 * wall) * 2.0).ceil() / 2.0).max(2.0 * SMALLEST);
            let Some(thickness) = plate(body, add(cut.at, scale(cut.out, LIFT)), cut.out, hole / 2.0 + RIM) else {
                out.skipped += 1;
                continue;
            };
            let uses = scene.leaves.iter().filter(|l| l.shape == leaf.shape).count();
            out.holes.push(Hole { part: *part, instance: *instance, uses, at: cut.at, out: cut.out, diameter: hole, thickness, inner: hole - 2.0 * wall, wires });
        }
        let used: HashSet<Id> = out.holes.iter().flat_map(|h| h.wires.iter().copied()).collect();
        let saved = |w: &Id| Some(now.cable(*w)?.length - next.cable(*w)?.length);
        out.saved_mm = used.iter().filter_map(saved).sum::<f64>().max(0.0);
        out
    }
}

/// The step of the part that makes the hole
pub fn feature(h: &Hole) -> Feature {
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let frame = Frame { origin: h.at.map(round), z: h.out, x: perpendicular(h.out) };
    Feature::new(format!("Cable hole {} mm, grommet {} mm inside", h.diameter, h.inner), FeatureKind::Hole { frame, points: vec![[0.0, 0.0]], diameter: h.diameter, depth: Some(round(h.thickness + 0.5)), counterbore: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bundle_is_as_wide_as_its_wires() {
        assert_eq!(bundle(&[4.0]), 4.0);
        assert_eq!(bundle(&[4.0, 3.0]), 7.0);
        // Seven equal wires need three diameters
        assert!((12.0..14.0).contains(&bundle(&[4.0; 7])), "{}", bundle(&[4.0; 7]));
    }
}
