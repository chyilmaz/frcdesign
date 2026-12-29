//! Puts tubes, plates, shafts and bought parts together in the coordinates of the robot. A screw drills all items on its way,
//! so holes always meet, and it takes its length from them.

use super::*;
use crate::holes::Stack;
use crate::library::Component;
use crate::screws;
use frc_model::math::{Vec3, add, dot, scale, sub};
use frc_model::sketch::{CurveKind, Segment};
use std::collections::BTreeMap;

pub type Item = usize;
pub type Group = usize;

#[derive(Clone)]
enum Make {
    /// Tube along Z: width along X, height along Y
    Beam { size: P, wall: f64, length: f64, pattern: bool },
    /// Steps of a flat part from Z = 0 to `thick`, or of any other shape
    Steps { steps: Vec<(&'static str, FeatureKind)>, thick: f64 },
    Bought { key: String, length: Option<f64> },
}

#[derive(Clone)]
struct Drill {
    at: Vec3,
    axis: usize,
    diameter: f64,
}

#[derive(Clone)]
struct Piece {
    name: String,
    part: String,
    material: String,
    make: Make,
    at: Transform,
    drills: Vec<Drill>,
    group: Group,
    color: Option<&'static str>,
    electrical: Option<Electrical>,
}

/// Items that do not move against each other. The first one carries the others.
#[derive(Clone)]
struct Rigid {
    section: usize,
    base: Option<Item>,
    /// The group that carries it if no joint does
    with: Group,
}

/// One assembly of the result; `on` is the item that carries it
#[derive(Clone)]
struct Section {
    name: String,
    on: Option<Item>,
}

#[derive(Clone)]
pub struct Move {
    pub name: String,
    pub kind: JointKind,
    pub parent: Group,
    pub child: Group,
    pub origin: Vec3,
    pub axis: Vec3,
    pub limits: Option<[f64; 2]>,
    pub follows: Option<(usize, f64)>,
    /// Where it is at the start
    pub value: f64,
}

#[derive(Clone)]
pub struct Drive {
    pub name: String,
    pub motor: String,
    pub motors: u32,
    pub ratio: f64,
    pub limit: f64,
    pub joint: Option<usize>,
    pub kind: MechanismKind,
}

#[derive(Clone)]
pub struct Cable {
    pub name: String,
    pub from: (Item, &'static str),
    pub to: (Item, &'static str),
    pub kind: WireKind,
}

/// A motor that needs power and a number on the CAN bus
#[derive(Clone)]
pub struct Powered {
    pub item: Item,
    pub name: String,
    pub key: String,
    pub breaker: f64,
}

#[derive(Clone)]
pub struct Shop<'l> {
    pub library: &'l Library,
    pieces: Vec<Piece>,
    rigid: Vec<Rigid>,
    sections: Vec<Section>,
    pub moves: Vec<Move>,
    pub drives: Vec<Drive>,
    pub cables: Vec<Cable>,
    pub motors: Vec<Powered>,
    pub group: Group,
    pub info: Vec<(&'static str, f64, &'static str)>,
    pub notes: Vec<&'static str>,
    /// Name, positions of joints, and if the robot starts like this
    pub poses: Vec<(&'static str, Vec<(usize, f64)>, bool)>,
}

/// Z of an item along `z` and its X along `x`
pub fn lay(at: Vec3, z: Vec3, x: Vec3) -> Transform {
    Transform::from_frame(&Frame { origin: at, z, x })
}

fn axis_of(v: Vec3) -> Done<usize> {
    (0..3).find(|i| v[*i].abs() > 0.999_999).ok_or("a hole is not along an axis of its item".into())
}

impl<'l> Shop<'l> {
    pub fn new(library: &'l Library) -> Shop<'l> {
        Shop {
            library, pieces: vec![], rigid: vec![Rigid { section: 0, base: None, with: 0 }], sections: vec![Section { name: String::new(), on: None }], moves: vec![],
            drives: vec![], cables: vec![], motors: vec![], group: 0, info: vec![], notes: vec![], poses: vec![],
        }
    }

    pub fn tell(&mut self, name: &'static str, value: f64, unit: &'static str) {
        self.info.push((name, value, unit));
    }

    pub fn note(&mut self, text: &'static str) {
        if !self.notes.contains(&text) {
            self.notes.push(text);
        }
    }

    /// New items go into this assembly, which stands on the item `on`
    pub fn section(&mut self, name: &str, on: Item) -> Group {
        self.sections.push(Section { name: name.into(), on: Some(on) });
        self.rigid.push(Rigid { section: self.sections.len() - 1, base: None, with: self.rigid.len() });
        self.group = self.rigid.len() - 1;
        self.group
    }

    /// New items belong to a group that can move, in the same assembly as `with`
    pub fn body(&mut self, with: Group) -> Group {
        self.rigid.push(Rigid { section: self.rigid[with].section, base: None, with });
        self.group = self.rigid.len() - 1;
        self.group
    }

    pub fn within<T>(&mut self, group: Group, work: impl FnOnce(&mut Shop<'l>) -> T) -> T {
        let before = std::mem::replace(&mut self.group, group);
        let out = work(self);
        self.group = before;
        out
    }

    fn push(&mut self, name: &str, part: &str, material: &str, make: Make, at: Transform) -> Item {
        let item = self.pieces.len();
        self.rigid[self.group].base.get_or_insert(item);
        self.pieces.push(Piece {
            name: name.into(), part: part.into(), material: material.into(), make, at, drills: vec![], group: self.group, color: None, electrical: None,
        });
        item
    }

    /// Tube from `from` along `along`; `wide` is the direction of the first size
    pub fn beam(&mut self, name: &str, size: P, wall: f64, from: Vec3, along: Vec3, wide: Vec3, length: f64) -> Item {
        let inch = |v: f64| { let i = v / IN; if (i - i.round()).abs() < 1e-6 { format!("{i:.0}") } else { format!("{i:.1}") } };
        let part = format!("{name} {}x{}", inch(size[0].max(size[1])), inch(size[0].min(size[1])));
        self.push(name, &part, ALU, Make::Beam { size, wall, length, pattern: true }, lay(from, along, wide))
    }

    /// Without the row of holes
    pub fn plain(&mut self, item: Item) {
        if let Make::Beam { pattern, .. } = &mut self.pieces[item].make {
            *pattern = false;
        }
    }

    /// Flat part: `outline` and then the openings, from the origin of `at` along its Z
    pub fn plate(&mut self, name: &str, loops: &[Vec<Segment>], thick: f64, at: Transform) -> Item {
        self.push(name, name, ALU, Make::Steps { steps: vec![("Plate", extrude(up(0.0, 0.0, 0.0), sketch(loops), thick, Mode::Add))], thick }, at)
    }

    pub fn solid(&mut self, name: &str, material: &str, steps: Vec<(&'static str, FeatureKind)>, at: Transform) -> Item {
        self.push(name, name, material, Make::Steps { steps, thick: 0.0 }, at)
    }

    /// Shape with a thickness, so screws find their length
    pub fn slab(&mut self, name: &str, material: &str, steps: Vec<(&'static str, FeatureKind)>, thick: f64, at: Transform) -> Item {
        self.push(name, name, material, Make::Steps { steps, thick }, at)
    }

    pub fn material(&mut self, item: Item, material: &str) {
        self.pieces[item].material = material.into();
    }

    /// Another name of the part than of the item
    pub fn called(&mut self, item: Item, part: &str) {
        self.pieces[item].part = part.into();
    }

    pub fn bought(&mut self, name: &str, key: &str, at: Transform) -> Done<Item> {
        self.component(key)?;
        Ok(self.push(name, "", "", Make::Bought { key: key.into(), length: None }, at))
    }

    pub fn stock(&mut self, name: &str, key: &str, length: f64, at: Transform) -> Done<Item> {
        self.component(key)?;
        Ok(self.push(name, "", "", Make::Bought { key: key.into(), length: Some(length) }, at))
    }

    pub fn component(&self, key: &str) -> Done<&'l Component> {
        self.library.get(key).ok_or_else(|| format!("the component {key:?} is not in the library"))
    }

    pub fn color(&mut self, item: Item, color: &'static str) {
        self.pieces[item].color = Some(color);
    }

    pub fn at(&self, item: Item) -> Transform {
        self.pieces[item].at
    }

    /// Moves an item that was drawn around the origin
    pub fn shift_by(&mut self, item: Item, by: Vec3) {
        self.pieces[item].at = Transform::translation(by).then_local(&self.pieces[item].at);
    }

    pub fn electrical(&mut self, item: Item, electrical: Electrical) {
        self.pieces[item].electrical = Some(electrical);
    }

    /// Hole through one item, `p` is any point on its axis
    pub fn drill(&mut self, item: Item, p: Vec3, along: Vec3, diameter: f64) -> Done {
        let piece = &mut self.pieces[item];
        let back = piece.at.inverse();
        let axis = axis_of(back.direction(along))?;
        let mut at = back.point(p);
        at[axis] = 0.0;
        if matches!(piece.make, Make::Bought { .. }) {
            return Ok(());
        }
        let near = |d: &Drill| d.axis == axis && (0..3).all(|i| (d.at[i] - at[i]).abs() < 0.01);
        match piece.drills.iter_mut().find(|d| near(d)) {
            Some(d) => d.diameter = d.diameter.max(diameter),
            None => piece.drills.push(Drill { at, axis, diameter }),
        }
        Ok(())
    }

    /// Both ends of an item on a line, along `out`
    fn span(&self, item: Item, p: Vec3, out: Vec3) -> Done<[f64; 2]> {
        let piece = &self.pieces[item];
        let back = piece.at.inverse();
        let (q, d) = (back.point(p), back.direction(out));
        let axis = axis_of(d)?;
        let (low, high) = match (&piece.make, axis) {
            (Make::Beam { size, .. }, 0 | 1) => (-size[axis] / 2.0, size[axis] / 2.0),
            (Make::Steps { thick, .. }, 2) if *thick > 0.0 => (0.0, *thick),
            _ => return Err(format!("a screw cannot go through {:?}", piece.name)),
        };
        let (a, b) = ((low - q[axis]) * d[axis], (high - q[axis]) * d[axis]);
        Ok([a.min(b), a.max(b)])
    }

    /// Lowest and highest point of a stack that has no gaps
    fn stack(&self, items: &[Item], p: Vec3, out: Vec3) -> Done<[f64; 2]> {
        let mut all = items.iter().map(|i| self.span(*i, p, out)).collect::<Done<Vec<_>>>()?;
        all.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for w in all.windows(2) {
            if (w[1][0] - w[0][1]).abs() > 0.02 {
                let names: Vec<&str> = items.iter().map(|i| &*self.pieces[*i].name).collect();
                return Err(format!("the items of a screw do not touch: {}", names.join(", ")));
            }
        }
        Ok([all[0][0], all[all.len() - 1][1]])
    }

    /// Screw with a nut. `out` goes from the nut to the head.
    pub fn bolt(&mut self, items: &[Item], p: Vec3, out: Vec3) -> Done {
        let [low, high] = self.stack(items, p, out)?;
        for i in items {
            self.drill(*i, p, out, HOLE)?;
        }
        self.fasten(add(p, scale(out, low)), out, high - low)
    }

    /// Screw and nut without a new hole; `low` is the side of the nut
    pub fn fasten(&mut self, low: Vec3, out: Vec3, grip: f64) -> Done {
        let choice = screws::choose(self.library, &Stack { head: low, out, grip, diameter: HOLE, items: vec![] })?;
        let x = frc_model::math::perpendicular(out);
        self.bought("Screw", &choice.screw.id, lay(add(low, scale(out, grip)), out, x))?;
        self.bought("Nut", &choice.nut.id, lay(low, scale(out, -1.0), x))?;
        Ok(())
    }

    /// Screw from above whose end is in the last 5 mm of a stack of `total`
    pub fn long_screw(&mut self, head: Vec3, total: f64) -> Done {
        let key = self.socket_screw(total - 5.0, total + 0.5)?;
        self.bought("Screw", &key, lay(head, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]))?;
        Ok(())
    }

    /// Screw alone with its head at `p` and a length in a range
    pub fn head(&mut self, p: Vec3, out: Vec3, [low, high]: P) -> Done {
        let key = self.socket_screw(low, high)?;
        self.bought("Screw", &key, lay(p, out, frc_model::math::perpendicular(out)))?;
        Ok(())
    }

    /// The longest #10-32 socket screw in a range
    fn socket_screw(&self, low: f64, high: f64) -> Done<String> {
        let fits = |c: &&Component| {
            let is = |k: &str, v: f64| c.number(k).is_some_and(|n| (n - v).abs() < 0.03);
            c.category == "fastener" && c.shape.is_some() && is("threadDiameterMm", THREAD) && is("threadsPerInch", 32.0) && c.specs.get("headType").is_some_and(|h| h == "socket")
        };
        let length = |c: &&Component| c.number("lengthMm").unwrap_or(0.0);
        let best = self.library.all().filter(fits).filter(|c| (low..=high + 0.005).contains(&length(c))).max_by(|a, b| length(a).total_cmp(&length(b)));
        best.map(|c| c.id.clone()).ok_or_else(|| format!("no screw of the library has a length from {low:.1} to {high:.1} mm"))
    }

    /// The edge of a hole along Z of a flat part is within `d` of a point
    pub fn near_hole(&self, item: Item, p: Vec3, d: f64) -> bool {
        let q = self.pieces[item].at.inverse().point(p);
        self.pieces[item].drills.iter().filter(|h| h.axis == 2).any(|h| (h.at[0] - q[0]).hypot(h.at[1] - q[1]) - h.diameter / 2.0 < d)
    }

    /// Smallest box along the axes around an item, without its holes
    fn space(&self, piece: &Piece) -> Option<[Vec3; 2]> {
        let kinds: Vec<FeatureKind> = match &piece.make {
            Make::Beam { size: [w, h], length, .. } => vec![centred(0.0, 0.0, 0.0, [*w, *h, *length], Mode::Add)],
            Make::Steps { steps, .. } => steps.iter().map(|s| s.1.clone()).collect(),
            Make::Bought { key, length } => self.library.get(key)?.envelope(*length)?.into_iter().map(|f| f.kind).collect(),
        };
        let points = kinds.iter().flat_map(corners).map(|p| piece.at.point(p));
        points.fold(None, |all: Option<[Vec3; 2]>, p| {
            let [a, b] = all.unwrap_or([p, p]);
            Some([std::array::from_fn(|i| a[i].min(p[i])), std::array::from_fn(|i| b[i].max(p[i]))])
        })
    }

    /// Holes along `axis` in an item for the screws that end or begin in it
    pub fn clear_screws(&mut self, item: Item, axis: usize) -> Done {
        let Some([a, b]) = self.space(&self.pieces[item]) else { return Ok(()) };
        let screws: Vec<[Vec3; 2]> = self.pieces.iter().filter(|p| ["Screw", "Nut"].contains(&&*p.name)).filter_map(|p| self.space(p)).collect();
        for [c, d] in screws.into_iter().filter(|[c, d]| (0..3).all(|i| c[i] < b[i] - 0.01 && d[i] > a[i] + 0.01)) {
            let wide = (0..3).filter(|i| *i != axis).map(|i| d[i] - c[i]).fold(0.0, f64::max);
            let along = std::array::from_fn(|i| if i == axis { 1.0 } else { 0.0 });
            self.drill(item, std::array::from_fn(|i| (c[i] + d[i]) / 2.0), along, wide + 1.0)?;
        }
        Ok(())
    }

    /// Boxes [x0, x1, y0, y1] of all items that have a part between two heights
    pub fn between(&self, [low, high]: P) -> Vec<[f64; 4]> {
        let boxes = self.pieces.iter().filter_map(|p| self.space(p));
        boxes.filter(|[a, b]| a[2] < high && b[2] > low).map(|[a, b]| [a[0], b[0], a[1], b[1]]).collect()
    }

    pub fn find(&self, name: &str) -> Option<Item> {
        self.pieces.iter().position(|p| p.name == name)
    }

    pub fn length(&self, item: Item) -> f64 {
        if let Make::Beam { length, .. } = self.pieces[item].make { length } else { 0.0 }
    }

    /// Another hole of a tube is within `d` of the height `z` along it
    pub fn near(&self, item: Item, z: f64, d: f64) -> bool {
        self.pieces[item].drills.iter().any(|h| (h.at[2] - z).abs() < d + h.diameter / 2.0 - HOLE / 2.0)
    }

    /// Screw into a thread below `items` that is `depth` deep
    pub fn screw(&mut self, items: &[Item], p: Vec3, out: Vec3, depth: f64) -> Done {
        let [low, high] = self.stack(items, p, out)?;
        for i in items {
            self.drill(*i, p, out, HOLE)?;
        }
        let grip = high - low;
        let key = self.socket_screw(grip + 3.0, grip + depth - 0.2)?;
        self.bought("Screw", &key, lay(add(p, scale(out, high)), out, frc_model::math::perpendicular(out)))?;
        Ok(())
    }

    /// Block in the end of a tube with threads, and screws through the items that the tube touches with this end
    pub fn butt(&mut self, tube: Item, end: usize, through: &[Item]) -> Done {
        const DEEP: f64 = 19.05;
        let piece = &self.pieces[tube];
        let Make::Beam { size: [w, h], wall, length, .. } = piece.make else { return Err("only a tube has an end".into()) };
        let (at, group) = (piece.at, piece.group);
        let (z, inwards) = if end == 0 { (0.0, 1.0) } else { (length, -1.0) };
        let long = if w > h { 0 } else { 1 };
        let rows: Vec<P> = if w.max(h) > 40.0 { [-12.7, 12.7].map(|c| if long == 0 { [c, 0.0] } else { [0.0, c] }).to_vec() } else { vec![[0.0, 0.0]] };
        let (a, b) = (w - 2.0 * wall - 0.2, h - 2.0 * wall - 0.2);
        let steps = vec![("Block", centred(0.0, 0.0, 0.0, [a, b, DEEP], Mode::Add)), ("Threads", holes(up(0.0, 0.0, DEEP), rows.clone(), THREAD))];
        let seat = at.then_local(&lay([0.0, 0.0, z], [0.0, 0.0, inwards], [1.0, 0.0, 0.0]));
        self.within(group, |s| s.push("Tube end block", "Tube end block", ALU, Make::Steps { steps, thick: DEEP }, seat));
        let out = scale(at.direction([0.0, 0.0, 1.0]), -inwards);
        for [x, y] in rows {
            self.screw(through, at.point([x, y, z]), out, DEEP)?;
        }
        Ok(())
    }

    pub fn joint(&mut self, name: &str, kind: JointKind, parent: Group, child: Group, origin: Vec3, axis: Vec3, limits: Option<[f64; 2]>) -> usize {
        self.moves.push(Move { name: name.into(), kind, parent, child, origin, axis, limits, follows: None, value: 0.0 });
        self.moves.len() - 1
    }

    pub fn follow(&mut self, joint: usize, other: usize, ratio: f64) {
        self.moves[joint].follows = Some((other, ratio));
    }

    /// The poses that most robots need: how it starts, takes a game piece, scores and climbs
    pub fn usual_poses(&mut self) {
        let free: Vec<(usize, [f64; 2])> = self.moves.iter().enumerate().filter(|(_, m)| m.follows.is_none()).filter_map(|(n, m)| Some((n, m.limits?))).collect();
        let pose = |to: &dyn Fn(&Move, [f64; 2]) -> Option<f64>| -> Option<Vec<(usize, f64)>> {
            let moved: Vec<(usize, Option<f64>)> = free.iter().map(|(n, l)| (*n, to(&self.moves[*n], *l).map(|v| v.clamp(l[0], l[1])))).collect();
            moved.iter().any(|m| m.1.is_some()).then(|| moved.into_iter().map(|(n, v)| (n, v.unwrap_or(self.moves[n].value))).collect())
        };
        let list = [
            ("Start", pose(&|m, _| Some(m.value)), true),
            ("Collect", pose(&|m, [low, high]| match &*m.name { "Intake" | "Elevator" | "Arm" | "Shoulder" => Some(low), "Claw" => Some(high), _ => None }), false),
            ("Score", pose(&|m, [_, high]| match &*m.name { "Elevator" => Some(high), "Arm" | "Shoulder" => Some(45.0), _ => None }), false),
            ("Climb", pose(&|m, [_, high]| (m.name == "Climber").then_some(high)), false),
        ];
        self.poses = list.into_iter().filter_map(|(name, values, start)| Some((name, values?, start))).collect();
    }

    // --- result ---

    fn steps(&self, piece: &Piece) -> Vec<(&'static str, FeatureKind)> {
        let mut out: Vec<(&'static str, FeatureKind)> = vec![];
        let mut drills: Vec<(Vec3, usize, f64, bool)> = piece.drills.iter().map(|d| (d.at, d.axis, d.diameter, false)).collect();
        let mut faces = [0.0; 3];
        match &piece.make {
            Make::Beam { size, wall, length, pattern } => {
                out.push(("Tube", FeatureKind::Tube { frame: Frame::default(), width: size[0], height: size[1], wall: *wall, length: *length }));
                faces = [size[0] / 2.0, size[1] / 2.0, 0.0];
                if *pattern {
                    drills.extend(pattern_of(*size, *length, &piece.drills));
                }
            }
            Make::Steps { steps, thick } => {
                out.extend(steps.iter().cloned());
                faces[2] = *thick;
            }
            Make::Bought { .. } => {}
        }
        if let Make::Steps { .. } = &piece.make {
            // Holes from the side go through the whole part
            (faces[0], faces[1]) = (1000.0, 1000.0);
        }
        // One step for each side and each diameter
        let mut sets: BTreeMap<(bool, usize, i64), Vec<P>> = BTreeMap::new();
        for (at, axis, d, pattern) in drills {
            let p = match axis { 0 => [at[1], at[2]], 1 => [at[0], -at[2]], _ => [at[0], at[1]] };
            sets.entry((pattern, axis, (d * 1000.0).round() as i64)).or_default().push(p);
        }
        for ((pattern, axis, d), mut points) in sets {
            let origin = std::array::from_fn(|i| if i == axis { faces[i] } else { 0.0 });
            let frame = match axis {
                0 => Frame { origin, z: [1.0, 0.0, 0.0], x: [0.0, 1.0, 0.0] },
                1 => Frame { origin, z: [0.0, 1.0, 0.0], x: [1.0, 0.0, 0.0] },
                _ => Frame { origin, ..Frame::default() },
            };
            points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            let d = d as f64 / 1000.0;
            out.push((if pattern { "Hole pattern" } else if d > 12.0 { "Bearing holes" } else { "Screw holes" }, holes(frame, points, d)));
        }
        out
    }

    fn put(&self, k: &mut Kit<'l>, section: usize, ids: &mut Vec<Option<Id>>, joints: &mut Vec<Option<Id>>) -> Done {
        for (n, p) in self.pieces.iter().enumerate().filter(|(_, p)| self.rigid[p.group].section == section) {
            let id = match &p.make {
                Make::Bought { key, length: None } => k.component(&p.name, key, p.at),
                Make::Bought { key, length: Some(l) } => k.stock(&p.name, key, *l, p.at),
                _ => {
                    let part = k.part(&p.part, &p.material, self.steps(p));
                    if let Some(c) = p.color {
                        k.color(part, c);
                    }
                    k.put(&p.name, part, p.at)
                }
            };
            if let Some(e) = &p.electrical {
                k.electrical(id, e.clone());
            }
            ids[n] = Some(id);
        }
        for (n, s) in self.sections.iter().enumerate().skip(1) {
            let Some(on) = s.on.filter(|on| self.rigid[self.pieces[*on].group].section == section) else { continue };
            let (id, ()) = k.group(&s.name, Value::Null, Transform::default(), |k| self.put(k, n, ids, joints))?;
            k.fix(ids[on].ok_or("an assembly stands on nothing")?, &[id]);
        }
        let base = |g: Group| self.rigid[g].base.and_then(|b| ids[b]).ok_or("a group has no items");
        let own: Vec<Group> = (0..self.rigid.len()).filter(|g| self.rigid[*g].section == section && self.rigid[*g].base.is_some()).collect();
        for g in &own {
            let rest: Vec<Id> = self.pieces.iter().zip(ids.iter()).filter(|(p, _)| p.group == *g).filter_map(|(_, id)| *id).skip(1).collect();
            k.fix(base(*g)?, &rest);
            if self.rigid[*g].with != *g && !self.moves.iter().any(|m| m.child == *g) {
                k.fix(base(self.rigid[*g].with)?, &[base(*g)?]);
            }
        }
        for (n, m) in self.moves.iter().enumerate().filter(|(_, m)| self.rigid[m.child].section == section) {
            let id = k.joint(&m.name, m.kind, base(m.parent)?, base(m.child)?, m.origin, m.axis, m.limits);
            k.start(id, m.value);
            joints[n] = Some(id);
        }
        for (n, m) in self.moves.iter().enumerate().filter(|(_, m)| self.rigid[m.child].section == section) {
            if let (Some((other, ratio)), Some(id)) = (m.follows, joints[n]) {
                k.follow(id, joints[other].ok_or("a joint follows a joint of another assembly")?, ratio);
            }
        }
        Ok(())
    }

    pub fn finish(self, k: &mut Kit<'l>) -> Done {
        let (mut ids, mut joints) = (vec![None; self.pieces.len()], vec![None; self.moves.len()]);
        self.put(k, 0, &mut ids, &mut joints)?;
        for d in self.drives {
            k.mechanism(&d.name, &d.motor, d.motors, d.ratio, d.limit, d.joint.and_then(|j| joints[j]), d.kind);
        }
        for w in self.cables {
            let end = |(i, port): (Item, &'static str)| ids[i].map(|id| (id, port)).ok_or("a wire goes to nothing");
            k.wire(&w.name, w.kind, end(w.from)?, end(w.to)?);
        }
        for (name, value, unit) in self.info {
            k.tell(name, value, unit);
        }
        for (name, values, start) in self.poses {
            k.pose(name, values.into_iter().filter_map(|(j, v)| Some((joints[j]?, v))).collect(), start);
        }
        k.notes.extend(self.notes);
        Ok(())
    }
}

/// Points of a shape whose box is the box of the shape
fn corners(kind: &FeatureKind) -> Vec<Vec3> {
    let on = |f: &Frame, flat: Vec<P>, [low, high]: P| {
        let t = Transform::from_frame(f);
        flat.into_iter().flat_map(|[x, y]| [t.point([x, y, low]), t.point([x, y, high])]).collect()
    };
    let square = |d: f64| { let r = d / 2.0; vec![[-r, -r], [r, -r], [r, r], [-r, r]] };
    match kind {
        FeatureKind::Box { frame, size: [w, d, h], mode: Mode::Add } => on(frame, vec![[0.0, 0.0], [*w, 0.0], [*w, *d], [0.0, *d]], [0.0, *h]),
        FeatureKind::Tube { frame, width, height, length, .. } => on(frame, square(width.max(*height)), [0.0, *length]),
        FeatureKind::Cylinder { frame, diameter, length, mode: Mode::Add, .. } => on(frame, square(*diameter), [0.0, *length]),
        FeatureKind::HexShaft { frame, across_flats, length, .. } => on(frame, square(across_flats * 1.155), [0.0, *length]),
        FeatureKind::Gear { frame, teeth, module_mm, width, .. } => on(frame, square(module_mm * (*teeth as f64 + 2.0)), [0.0, *width]),
        FeatureKind::Extrude { frame, sketch, depth, symmetric, mode: Mode::Add } => {
            let at = |id: u32| sketch.points.iter().find(|p| p.id == id).map_or([0.0; 2], |p| [p.x, p.y]);
            let mut flat = vec![];
            for c in &sketch.curves {
                match c.kind {
                    CurveKind::Line { a, b } => flat.extend([at(a), at(b)]),
                    CurveKind::Circle { center, radius } => { let [x, y] = at(center); flat.extend(square(2.0 * radius).into_iter().map(|[a, b]| [x + a, y + b])); }
                    CurveKind::Arc { center, a, b } => {
                        let ([x, y], [ax, ay], [bx, by]) = (at(center), at(a), at(b));
                        let from = (ay - y).atan2(ax - x);
                        let turn = ((by - y).atan2(bx - x) - from).rem_euclid(std::f64::consts::TAU);
                        flat.extend((0..=12).map(|i| { let [u, v] = polar((ax - x).hypot(ay - y), from + turn * i as f64 / 12.0); [x + u, y + v] }));
                    }
                }
            }
            on(frame, flat, if *symmetric { [-depth / 2.0, depth / 2.0] } else { [0.0, *depth] })
        }
        _ => vec![],
    }
}

/// Holes with a distance of 1 in from both ends to the middle, where no other hole is near
fn pattern_of([w, h]: P, length: f64, own: &[Drill]) -> Vec<(Vec3, usize, f64, bool)> {
    let n = ((length / 2.0 - 12.7) / IN).floor().max(0.0) as usize;
    let mut along: Vec<f64> = (0..=n).flat_map(|i| [12.7 + i as f64 * IN, length - 12.7 - i as f64 * IN]).filter(|z| (8.0..=length - 8.0).contains(z)).collect();
    along.sort_by(f64::total_cmp);
    along.dedup_by(|a, b| *a - *b < 10.0);
    let rows = |v: f64| if v > 40.0 { vec![-12.7, 12.7] } else { vec![0.0] };
    let mut out = vec![];
    for z in along {
        for (axis, v) in [(0, h), (1, w)] {
            for c in rows(v) {
                let at = if axis == 0 { [0.0, c, z] } else { [c, 0.0, z] };
                let free = own.iter().filter(|d| d.axis == axis).all(|d| {
                    let v = sub(d.at, at);
                    dot(v, v).sqrt() > d.diameter / 2.0 + HOLE / 2.0 + 2.0
                });
                if free {
                    out.push((at, axis, HOLE, true));
                }
            }
        }
    }
    out
}
