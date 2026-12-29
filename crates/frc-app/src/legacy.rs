//! Projects of the older application "FRC Tasarım" (`proje.json`, format 1) as documents of this application.
//!
//! The old file is only read. What this application cannot keep is in the notes of the result and is never dropped
//! silently.

mod shapes;

use crate::cad::{SAME, plain};
use frc_engine::Library;
use frc_engine::holes::{self, Rim};
use frc_engine::library::Component;
use frc_model::math::{Vec3, add, dot, length, perpendicular, scale, sub};
use frc_model::{
    Assembly, Document, Feature, FeatureKind, Follow, Frame, Id, Instance, Joint, JointKind, Loop, Mode, Note, Part, Source, Transform, Wire, WireEnd, WireKind,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shapes::{Kind, Less, Made, Spot};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Name of the project file in the folder of the old application
const FILE: &str = "proje.json";

#[derive(Deserialize)]
struct Project {
    name: String,
    parts: Vec<Value>,
    #[serde(default)]
    joints: Vec<OldJoint>,
    #[serde(default)]
    motions: Vec<Motion>,
    #[serde(default)]
    poses: Vec<Pose>,
    #[serde(default)]
    extras: Vec<Extra>,
    #[serde(default)]
    checks: Value,
    #[serde(default)]
    groups: Vec<Group>,
    #[serde(default)]
    wires: Vec<OldWire>,
    /// Boxes of library parts, for a computer that does not have them
    #[serde(default)]
    stand: Vec<Stand>,
    #[serde(default)]
    notes: Vec<OldNote>,
    #[serde(default)]
    hidden: HashSet<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Common {
    id: String,
    #[serde(default)]
    name: String,
    position: Vec3,
    #[serde(default)]
    orient: Orient,
    #[serde(default)]
    material: String,
    #[serde(default = "full")]
    infill: f64,
    measured_weight: Option<f64>,
}

fn full() -> f64 {
    100.0
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Orient {
    Square(usize),
    /// w, x, y, z
    Free([f64; 4]),
}

impl Default for Orient {
    fn default() -> Self {
        Orient::Square(0)
    }
}

#[derive(Deserialize)]
struct OldJoint {
    id: String,
    a: String,
    b: String,
    holes: Vec<Pair>,
}

/// Hole `ka` of the first part and hole `kb` of the second one
#[derive(Deserialize)]
struct Pair {
    ka: String,
    kb: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    system: String,
    #[serde(default)]
    length: f64,
    #[serde(default)]
    nut: bool,
    #[serde(default)]
    washer: bool,
}

#[derive(Deserialize)]
struct Motion {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
    a: String,
    b: String,
    origin: Vec3,
    axis: Vec3,
    min: Option<f64>,
    max: Option<f64>,
    /// Joints that do not hold because of this movement
    #[serde(default)]
    frees: Vec<String>,
    couple: Option<Couple>,
}

#[derive(Deserialize)]
struct Couple {
    to: String,
    kind: String,
    driver: f64,
    driven: f64,
}

#[derive(Deserialize)]
struct Pose {
    #[serde(default)]
    id: String,
    name: String,
    values: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
struct Extra {
    name: String,
    grams: f64,
}

#[derive(Deserialize)]
struct Group {
    name: String,
    parts: Vec<String>,
}

#[derive(Deserialize)]
struct OldWire {
    kind: String,
    core: Option<String>,
    a: String,
    b: String,
    awg: u8,
    breaker: Option<f64>,
    #[serde(default)]
    via: Vec<String>,
}

#[derive(Deserialize)]
struct Stand {
    id: String,
    kod: Option<String>,
    min: Vec3,
    max: Vec3,
}

#[derive(Deserialize)]
struct OldNote {
    text: String,
    part: Option<String>,
    #[serde(default)]
    done: bool,
}

/// Something that is not like in the old project. The window has a text for each kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum What {
    /// The part could not be read
    Part,
    /// The library of this computer does not have the component
    MissingComponent,
    /// The component has no file of the maker here, so its place and direction can be wrong
    NoMakerFile,
    /// Joints to parts that are not in the project
    LostJoints,
    /// Movements that close a loop which cannot move
    Loops,
    /// Movements between parts that are also joined firmly
    Stuck,
    /// Movements that followed another one and are free now
    Free,
    /// Movements that had one limit only
    OneLimit,
    /// The thickness of a part of a maker is not in the file
    ScrewPlaces,
    /// No position in the file
    ScrewsLeft,
    /// Rivets and screws that are not in the library are own parts
    OwnScrews,
    /// Movements with a belt, a chain or a rope whose wheels are not there. The application adds it.
    Belts,
    Maxtube,
    Windows,
    Lettering,
    Maker,
    /// Printed parts with infill have the mass of a solid here
    Infill,
    Material,
    /// The weighed mass of a component cannot be kept
    Weighed,
    /// Positions of movements that are not in the project
    Poses,
    /// Kept as notes of the project
    Extras,
    WireRoutes,
    Settings,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct Left {
    pub(crate) count: usize,
    pub(crate) names: Vec<String>,
}

#[derive(Default)]
struct Notes(BTreeMap<What, Left>);

impl Notes {
    fn add(&mut self, what: What, name: &str) {
        let left = self.0.entry(what).or_default();
        left.count += 1;
        let name = without_number(name);
        if !name.is_empty() && !left.names.iter().any(|n| n == name) {
            left.names.push(name.into());
        }
    }
}

pub(crate) struct Import {
    pub(crate) document: Document,
    pub(crate) notes: Vec<(What, Left)>,
    /// Instances from the robot to the part, by the number of the old part
    pub(crate) places: BTreeMap<String, Vec<Id>>,
    /// Joints by the number of the old movement
    pub(crate) moves: BTreeMap<String, Id>,
}

/// The project file of the old application, if the path is one: the file itself or its folder
pub(crate) fn file(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        return Some(path.join(FILE)).filter(|p| p.is_file() && !path.join("project.json").exists());
    }
    (path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && path.file_name().is_some_and(|n| n != "project.json")).then(|| path.into())
}

/// "Yan profil 2" is one of the parts "Yan profil"
fn without_number(name: &str) -> &str {
    let short = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if short.len() < name.len() && short.ends_with(' ') && !short.trim().is_empty() { short.trim_end() } else { name }
}

fn name(text: &str, other: &str) -> String {
    let text = if text.trim().is_empty() { other } else { text };
    text.chars().take(200).collect()
}

/// The 24 turns in the order of their numbers: each new one comes from a quarter turn about X, Y or Z after an older one.
/// The arrays are rows of the matrix.
fn squares() -> Vec<[[i32; 3]; 3]> {
    let quarter = [[[1, 0, 0], [0, 0, -1], [0, 1, 0]], [[0, 0, 1], [0, 1, 0], [-1, 0, 0]], [[0, -1, 0], [1, 0, 0], [0, 0, 1]]];
    let mut all = vec![[[1, 0, 0], [0, 1, 0], [0, 0, 1]]];
    let mut i = 0;
    while i < all.len() {
        for q in quarter {
            let m: [[i32; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| q[r][k] * all[i][k][c]).sum()));
            if !all.contains(&m) {
                all.push(m);
            }
        }
        i += 1;
    }
    all
}

impl Common {
    fn place(&self, squares: &[[[i32; 3]; 3]]) -> Result<Transform, String> {
        let place = match self.orient {
            Orient::Square(n) => {
                let m = squares.get(n).ok_or("the orientation is not known")?;
                let column = |c: usize| [m[0][c] as f64, m[1][c] as f64, m[2][c] as f64];
                Transform::from_frame(&Frame { origin: self.position, z: column(2), x: column(0) })
            }
            Orient::Free([w, x, y, z]) => Transform { at: self.position, rotation: [x, y, z, w] },
        };
        place.checked().map_err(|e| e.text())
    }
}

/// Key of the material here; an unknown one has no density
fn material(old: &str) -> &str {
    match old {
        "al6061" | "" => "aluminium_6061",
        "al7075" => "aluminium_7075",
        "pc" => "polycarbonate",
        "pom" => "acetal",
        "celik" => "steel",
        "akrilik" => "acrylic",
        other => other,
    }
}

/// Part of the old project
struct Item {
    id: String,
    name: String,
    /// The place in the old project, for the coordinates of the old part
    old: Transform,
    /// `None` for a part of the library
    made: Option<Arc<Made>>,
    /// Box profile: screws have their nut in it
    profile: bool,
    instance: Instance,
}

impl Item {
    fn spot(&self, key: &str) -> Option<Spot> {
        let s = self.made.as_ref()?.find(key)?;
        Some(Spot { center: self.old.point(s.center), normal: self.old.direction(s.normal), ..s })
    }
}

/// The component for a part of the old library
fn component<'a>(library: &'a Library, item: &str, code: Option<&str>) -> Option<&'a Component> {
    let fits = |c: &&Component| !c.has_length() && c.category != "fastener";
    // `SDS-MK4I` is the module; the files have the motor or a variant after it
    let same = |old: &str| old.eq_ignore_ascii_case(item) || old.to_ascii_lowercase().strip_prefix(&item.to_ascii_lowercase()).is_some_and(|rest| rest.starts_with('-'));
    let ours = SAME.iter().find(|(_, old)| same(old)).and_then(|(ours, _)| library.get(ours));
    let number = |wanted: &str| library.all().filter(fits).find(|c| c.part_number.as_ref().is_some_and(|n| plain(n) == plain(wanted)));
    library.get(item).or(ours).or_else(|| number(item)).or_else(|| code.and_then(number))
}

/// Ends of the holes of a component, if this computer has the file of the maker
pub(crate) type Rims<'a> = dyn Fn(&str) -> Option<Arc<Vec<Rim>>> + 'a;

pub(crate) fn read(data: &[u8], library: &Library, rims: &Rims) -> Result<Import, String> {
    let bad = |why: String| format!("this is not a project of FRC Tasarım: {why}");
    let mut value: Value = serde_json::from_slice(data).map_err(|e| bad(e.to_string()))?;
    // The file of the application has the project in it; a shared file is only the project
    if value.get("parts").is_none() && value["project"].is_object() {
        value = value["project"].take();
    }
    let version = value["version"].as_u64().ok_or_else(|| bad("it has no version".into()))?;
    if version != 1 {
        return Err(format!("this project of FRC Tasarım has the format {version}; only format 1 is known"));
    }
    let project: Project = serde_json::from_value(value).map_err(|e| bad(e.to_string()))?;
    let mut work = Work { library, rims, notes: Notes::default(), document: Document::new(name(&project.name, "Robot")), items: vec![], places: BTreeMap::new(), moves: BTreeMap::new() };
    work.read_parts(&project);
    work.assemble(&project);
    work.rest(&project);
    work.document.validate().map_err(|e| e.text())?;
    Ok(Import { document: work.document, notes: work.notes.0.into_iter().collect(), places: work.places, moves: work.moves })
}

struct Work<'a> {
    library: &'a Library,
    rims: &'a Rims<'a>,
    notes: Notes,
    document: Document,
    items: Vec<Item>,
    places: BTreeMap<String, Vec<Id>>,
    moves: BTreeMap<String, Id>,
}

/// Parts that move together
struct Bodies {
    of: Vec<usize>,
    count: usize,
}

fn root(of: &mut [usize], mut i: usize) -> usize {
    while of[i] != i {
        of[i] = of[of[i]];
        i = of[i];
    }
    i
}

/// A movement between two bodies, in the coordinates of the robot
struct Link<'a> {
    motion: &'a Motion,
    a: usize,
    b: usize,
    origin: Vec3,
    axis: Vec3,
}

/// What stands in the robot assembly: a part or a group of parts
struct Node {
    instance: Instance,
    body: usize,
}

impl Work<'_> {
    fn read_parts(&mut self, project: &Project) {
        let squares = squares();
        // Equal parts are one part with many places
        let mut known: HashMap<String, (Id, Arc<Made>)> = HashMap::new();
        for value in &project.parts {
            let label = value["name"].as_str().unwrap_or_default();
            if let Err(e) = self.read_part(value, project, &squares, &mut known) {
                self.notes.add(What::Part, &format!("{label}: {e}"));
            }
        }
    }

    fn read_part(&mut self, value: &Value, project: &Project, squares: &[[[i32; 3]; 3]], known: &mut HashMap<String, (Id, Arc<Made>)>) -> Result<(), String> {
        let text = |e: serde_json::Error| e.to_string();
        let common = Common::deserialize(value).map_err(text)?;
        let old = common.place(squares)?;
        let label = name(&common.name, "Part");
        let (source, made, place) = match Kind::deserialize(value).map_err(text)? {
            Kind::Library { item } => {
                let stand = project.stand.iter().find(|s| s.id == item);
                let found = component(self.library, &item, stand.and_then(|s| s.kod.as_deref()));
                let cad = found.and_then(|c| c.cad.as_ref());
                let place = match (cad, stand) {
                    // The old place is for the coordinates of the file
                    (Some(cad), _) => old.then_local(&cad.place.inverse()),
                    // A component stands on the middle of its lower side
                    (None, Some(s)) => old.then_local(&Transform::translation([(s.min[0] + s.max[0]) / 2.0, (s.min[1] + s.max[1]) / 2.0, s.min[2]])),
                    _ => old,
                };
                if cad.is_none() {
                    self.notes.add(if found.is_some() { What::NoMakerFile } else { What::MissingComponent }, &label);
                }
                if common.measured_weight.is_some() {
                    self.notes.add(What::Weighed, &label);
                }
                (Source::Component { key: found.map_or(item, |c| c.id.clone()), length: None }, None, place)
            }
            kind => {
                let mut same = value.clone();
                if let Value::Object(o) = &mut same {
                    ["id", "name", "position", "orient"].iter().for_each(|k| drop(o.remove(*k)));
                }
                let same = same.to_string();
                if !known.contains_key(&same) {
                    let made = shapes::made(&kind).ok_or("the part has no shape")?;
                    let part = self.part(&common, &made)?;
                    known.insert(same.clone(), (part.id, Arc::new(made)));
                    self.document.parts.push(Arc::new(part));
                }
                let (id, made) = known[&same].clone();
                (Source::Part { id }, Some(made), old)
            }
        };
        for less in made.iter().flat_map(|m| &m.less) {
            let what = match less {
                Less::Maxtube => What::Maxtube,
                Less::Windows => What::Windows,
                Less::Lettering => What::Lettering,
                Less::Maker => What::Maker,
            };
            self.notes.add(what, &label);
        }
        let mut instance = Instance::new(label.clone(), source, place);
        instance.hidden = project.hidden.contains(&common.id);
        let profile = value["kind"] == "profile";
        self.items.push(Item { id: common.id, name: label, old, made, profile, instance });
        Ok(())
    }

    fn part(&mut self, common: &Common, made: &Made) -> Result<Part, String> {
        let key = if made.no_mass { "" } else { material(&common.material) };
        let mut part = Part::new(name(without_number(&common.name), "Part"), key, made.steps.clone());
        part.color = made.color.map(Into::into);
        if let Some(aside) = made.aside {
            part.extra.insert(frc_engine::scene::ASIDE.into(), aside.into());
        }
        if let Some(rope) = &made.rope {
            part.extra.insert(frc_engine::drives::ROPE.into(), rope.clone());
        }
        part.mass_kg = common.measured_weight.map(|g| g / 1000.0);
        part.validate().map_err(|e| e.text())?;
        if part.mass_kg.is_none() && !made.no_mass {
            let printed = ["pla", "petg", "abs", "tpu"].contains(&key);
            if frc_engine::materials::material_of(key).is_none() {
                self.notes.add(What::Material, &part.name);
            } else if printed && common.infill < 100.0 {
                self.notes.add(What::Infill, &part.name);
            }
        }
        Ok(part)
    }

    fn index(&self) -> HashMap<&str, usize> {
        self.items.iter().enumerate().map(|(i, p)| (&*p.id, i)).collect()
    }

    /// Parts that joints hold together. A part of a group without a joint goes with the first part of the group that has one.
    fn bodies(&self, project: &Project, at: &HashMap<&str, usize>) -> (Bodies, Vec<(usize, usize)>) {
        let freed: HashSet<&str> = project.motions.iter().flat_map(|m| m.frees.iter().map(String::as_str)).collect();
        let joints = project.joints.iter().filter(|j| !freed.contains(&*j.id)).map(|j| (&*j.a, &*j.b));
        let mut firm: Vec<(usize, usize)> = joints.filter_map(|(a, b)| Some((*at.get(a)?, *at.get(b)?))).collect();
        let ends = project.joints.iter().map(|j| (&*j.a, &*j.b)).chain(project.motions.iter().map(|m| (&*m.a, &*m.b)));
        let tied: HashSet<&str> = ends.flat_map(|(a, b)| [a, b]).collect();
        for g in &project.groups {
            let Some(host) = g.parts.iter().find(|p| tied.contains(&***p)).or(g.parts.first()) else { continue };
            let loose = g.parts.iter().filter(|p| *p != host && !tied.contains(&***p));
            firm.extend(loose.filter_map(|p| Some((*at.get(&**host)?, *at.get(&**p)?))));
        }
        let mut of: Vec<usize> = (0..self.items.len()).collect();
        for &(a, b) in &firm {
            let (a, b) = (root(&mut of, a), root(&mut of, b));
            of[a.max(b)] = a.min(b);
        }
        let mut numbers = HashMap::new();
        let of: Vec<usize> = (0..of.len())
            .map(|i| {
                let (r, n) = (root(&mut of, i), numbers.len());
                *numbers.entry(r).or_insert(n)
            })
            .collect();
        (Bodies { count: numbers.len(), of }, firm)
    }

    /// Instances, groups, joints, movements and screws
    fn assemble(&mut self, project: &Project) {
        let ids: HashMap<String, usize> = self.index().into_iter().map(|(k, v)| (k.into(), v)).collect();
        let at: HashMap<&str, usize> = ids.iter().map(|(k, v)| (&**k, *v)).collect();
        let (bodies, firm) = self.bodies(project, &at);

        // The place of each joint is its first hole that is known
        let mut spots: HashMap<(usize, usize), Spot> = HashMap::new();
        for j in &project.joints {
            let (Some(&a), Some(&b)) = (at.get(&*j.a), at.get(&*j.b)) else {
                self.notes.add(What::LostJoints, "");
                continue;
            };
            if let Some(s) = j.holes.iter().find_map(|h| self.items[a].spot(&h.ka).or_else(|| self.items[b].spot(&h.kb))) {
                spots.entry((a.min(b), a.max(b))).or_insert(s);
            }
        }

        let mut nodes: Vec<Node> = vec![];
        let mut node_of: Vec<Option<usize>> = vec![None; self.items.len()];
        for g in &project.groups {
            let mut members: Vec<usize> = g.parts.iter().filter_map(|p| at.get(&**p).copied()).filter(|i| node_of[*i].is_none()).collect();
            members.dedup();
            // A group that moves in itself stays open, else its joints would be in two assemblies
            if members.len() < 2 || members.iter().any(|i| bodies.of[*i] != bodies.of[members[0]]) {
                continue;
            }
            let place = Transform::translation(self.items[members[0]].instance.transform.at);
            let mut assembly = Assembly::new(name(&g.name, "Group"));
            for &i in &members {
                let mut instance = self.items[i].instance.clone();
                instance.transform = place.inverse().then_local(&instance.transform);
                assembly.instances.push(Arc::new(instance));
                node_of[i] = Some(nodes.len());
            }
            let of = |i: usize| members.iter().position(|m| *m == i);
            let inside: Vec<(usize, usize)> = firm.iter().filter_map(|(a, b)| Some((of(*a)?, of(*b)?))).collect();
            let mut held = tree(&inside, members.len(), 0);
            let reached: HashSet<usize> = held.iter().map(|(_, c)| *c).chain([0]).collect();
            held.extend((0..members.len()).filter(|i| !reached.contains(i)).map(|i| (0, i)));
            for (parent, child) in held {
                let (a, b) = (members[parent], members[child]);
                let spot = spots.get(&(a.min(b), a.max(b)));
                assembly.joints.push(fixed(&assembly.instances[parent], &assembly.instances[child], &place.inverse(), spot));
            }
            nodes.push(Node { instance: Instance::new(assembly.name.clone(), Source::Assembly { id: assembly.id }, place), body: bodies.of[members[0]] });
            self.document.assemblies.push(Arc::new(assembly));
        }
        for (i, item) in self.items.iter().enumerate() {
            if node_of[i].is_none() {
                node_of[i] = Some(nodes.len());
                nodes.push(Node { instance: item.instance.clone(), body: bodies.of[i] });
            }
        }
        let node_of: Vec<usize> = node_of.into_iter().flatten().collect();
        for (item, n) in self.items.iter().zip(&node_of) {
            let (node, own) = (nodes[*n].instance.id, item.instance.id);
            self.places.insert(item.id.clone(), if node == own { vec![own] } else { vec![node, own] });
        }
        // Joints between the nodes, with their places
        let mut firm_nodes: Vec<(usize, usize)> = vec![];
        let mut node_spots: HashMap<(usize, usize), Spot> = HashMap::new();
        for &(a, b) in &firm {
            let pair = (node_of[a].min(node_of[b]), node_of[a].max(node_of[b]));
            if pair.0 != pair.1 {
                firm_nodes.push(pair);
                if let Some(s) = spots.get(&(a.min(b), a.max(b))) {
                    node_spots.entry(pair).or_insert(*s);
                }
            }
        }

        let mut links = vec![];
        for m in &project.motions {
            let (Some(&a), Some(&b)) = (at.get(&*m.a), at.get(&*m.b)) else {
                self.notes.add(What::LostJoints, &m.name);
                continue;
            };
            if bodies.of[a] == bodies.of[b] {
                self.notes.add(What::Stuck, &m.name);
                continue;
            }
            let from = &self.items[a].old;
            links.push(Link { motion: m, a, b, origin: from.point(m.origin), axis: from.direction(m.axis) });
        }

        // One movement of a closed chain closes it: one without limits that nothing follows
        links.sort_by_key(|l| (l.motion.couple.is_none() && project.motions.iter().all(|m| m.couple.as_ref().is_none_or(|c| c.to != l.motion.id)), l.motion.min.is_none() && l.motion.max.is_none()));
        // From the frame outwards: a body that no movement drives first, then the largest one
        let mut size = vec![0; bodies.count];
        bodies.of.iter().for_each(|b| size[*b] += 1);
        let driven: HashSet<usize> = links.iter().map(|l| bodies.of[l.b]).collect();
        let mut order: Vec<usize> = (0..bodies.count).collect();
        order.sort_by_key(|b| (driven.contains(b), std::cmp::Reverse(size[*b])));
        let mut entry: Vec<Option<usize>> = vec![None; bodies.count];
        let mut joints: Vec<Joint> = vec![];
        let mut joint_of: HashMap<&str, usize> = HashMap::new();
        for start in order {
            if entry[start].is_some() {
                continue;
            }
            entry[start] = nodes.iter().position(|n| n.body == start);
            let mut queue = VecDeque::from([start]);
            while let Some(body) = queue.pop_front() {
                let Some(first) = entry[body] else { continue };
                for (parent, child) in tree(&firm_nodes, nodes.len(), first) {
                    let spot = node_spots.get(&(parent.min(child), parent.max(child)));
                    joints.push(fixed(&nodes[parent].instance, &nodes[child].instance, &Transform::default(), spot));
                }
                for l in &links {
                    let forward = bodies.of[l.a] == body;
                    let (from, to) = if forward { (l.a, l.b) } else { (l.b, l.a) };
                    if bodies.of[from] != body || entry[bodies.of[to]].is_some() {
                        continue;
                    }
                    let (parent, child) = (&nodes[node_of[from]].instance, &nodes[node_of[to]].instance);
                    let back = parent.transform.inverse();
                    let mut j = Joint::fixed(parent.id, child.id);
                    j.name = name(&l.motion.name, "Joint");
                    j.kind = if l.motion.kind == "kayma" { JointKind::Slider } else { JointKind::Revolute };
                    j.origin = back.point(l.origin);
                    // The value moves the second part relative to the first one, also when the tree goes the other way
                    j.axis = back.direction(if forward { l.axis } else { scale(l.axis, -1.0) });
                    j.limits = self.limits(l.motion);
                    joint_of.insert(&l.motion.id, joints.len());
                    joints.push(j);
                    entry[bodies.of[to]] = Some(node_of[to]);
                    queue.push_back(bodies.of[to]);
                }
            }
        }
        self.follow(&links, &joint_of, &mut joints);
        self.moves = joint_of.iter().map(|(old, n)| (old.to_string(), joints[*n].id)).collect();

        let mut robot = Assembly::clone(&self.document.assemblies[0]);
        for (body, screws) in self.screws(project, &at, &bodies) {
            let mut assembly = Assembly::new("Screws");
            assembly.instances = screws.into_iter().map(Arc::new).collect();
            let instance = Instance::new("Screws", Source::Assembly { id: assembly.id }, Transform::default());
            if let Some(n) = entry[body] {
                joints.push(fixed(&nodes[n].instance, &instance, &Transform::default(), None));
            }
            nodes.push(Node { instance, body });
            self.document.assemblies.push(Arc::new(assembly));
        }
        robot.instances = nodes.into_iter().map(|n| Arc::new(n.instance)).collect();
        robot.joints = joints;
        for l in links.iter().filter(|l| !joint_of.contains_key(&*l.motion.id)) {
            let [a, b] = [l.a, l.b].map(|i| robot.instances[node_of[i]].clone());
            let back = a.transform.inverse();
            let kind = if l.motion.kind == "kayma" { JointKind::Slider } else { JointKind::Revolute };
            let mut closed = robot.clone();
            if closed.close(Loop::new(name(&l.motion.name, "Joint"), kind, a.id, b.id, back.point(l.origin), back.direction(l.axis)), None).is_ok() {
                robot = closed;
            } else {
                self.notes.add(What::Loops, &l.motion.name);
            }
        }
        self.document.assemblies[0] = Arc::new(robot);
    }

    fn limits(&mut self, m: &Motion) -> Option<[f64; 2]> {
        if m.min.is_none() && m.max.is_none() {
            return None;
        }
        if m.min.is_none() || m.max.is_none() {
            self.notes.add(What::OneLimit, &m.name);
        }
        // Ten turns or ten metres are far beyond a robot
        let far = if m.kind == "kayma" { 10_000.0 } else { 3600.0 };
        Some([m.min.unwrap_or(-far).min(0.0), m.max.unwrap_or(far).max(0.0)])
    }

    /// Gears, belts, cascades and drums
    fn follow(&mut self, links: &[Link], joint_of: &HashMap<&str, usize>, joints: &mut [Joint]) {
        let by_id: HashMap<&str, &Link> = links.iter().map(|l| (&*l.motion.id, l)).collect();
        for l in links {
            let (Some(c), Some(&own)) = (&l.motion.couple, joint_of.get(&*l.motion.id)) else { continue };
            let (Some(&to), Some(other)) = (joint_of.get(&*c.to), by_id.get(&*c.to)) else {
                self.notes.add(What::Free, &l.motion.name);
                continue;
            };
            let ratio = match &*c.kind {
                "disli" => -c.driver / c.driven,
                // Millimetres for each turn
                "tambur" => c.driver / 360.0,
                _ => c.driver / c.driven,
            };
            // Two gears on opposite axes turn the same way in their own coordinates
            let opposite = l.motion.kind == other.motion.kind && dot(l.axis, other.axis) < -1e-6;
            let ratio = if opposite { -ratio } else { ratio };
            let mut next = Some(to);
            while let Some(i) = next.filter(|i| *i != own) {
                next = joints[i].follows.and_then(|f| joints.iter().position(|j| j.id == f.joint));
            }
            if next == Some(own) || !ratio.is_finite() || ratio == 0.0 || ratio.abs() > 1e4 {
                self.notes.add(What::Free, &l.motion.name);
                continue;
            }
            joints[own].follows = Some(Follow { joint: joints[to].id, ratio });
        }
        // The driver stops where a follower ends
        for i in 0..joints.len() {
            let Some([low, high]) = joints[i].limits else { continue };
            let (mut at, mut ratio) = (i, 1.0);
            while let Some(f) = joints[at].follows {
                ratio *= f.ratio;
                at = joints.iter().position(|j| j.id == f.joint).unwrap_or(at);
            }
            if at == i {
                continue;
            }
            let (a, b) = (low / ratio, high / ratio);
            let [first, last] = joints[at].limits.unwrap_or([f64::MIN, f64::MAX]);
            joints[at].limits = Some([first.max(a.min(b)), last.min(a.max(b))]);
        }
    }

    /// Ends of the holes of a component in the coordinates of the robot
    fn rims_of(&self, item: &Item) -> Vec<Rim> {
        let Source::Component { key, .. } = &item.instance.source else { return vec![] };
        (self.rims)(key).iter().flat_map(|all| all.iter()).map(|r| r.placed(&item.instance.transform)).collect()
    }

    /// Screws, nuts and rivets of each body
    fn screws(&mut self, project: &Project, at: &HashMap<&str, usize>, bodies: &Bodies) -> BTreeMap<usize, Vec<Instance>> {
        let mut out: BTreeMap<usize, Vec<Instance>> = BTreeMap::new();
        let mut own: HashMap<String, Id> = HashMap::new();
        for j in &project.joints {
            let (Some(&a), Some(&b)) = (at.get(&*j.a), at.get(&*j.b)) else { continue };
            let pairs: Vec<&Pair> = j.holes.iter().filter(|h| h.kind != "press").collect();
            let (first, second) = (&self.items[a], &self.items[b]);
            // The file has only the names of the holes of a component
            let bought = first.made.is_none() || second.made.is_none();
            let rims = if bought && !pairs.is_empty() { [self.rims_of(first), self.rims_of(second)] } else { Default::default() };
            let mut places: Vec<Option<Screw>> = pairs.iter().map(|h| place_screw([first, second], h, Thread::of(&h.system)?, &rims)).collect();
            if first.made.is_none() && second.made.is_none() {
                places = between(&pairs, [first, second], rims);
            }
            for (h, s) in pairs.into_iter().zip(places) {
                let (Some(thread), Some(s)) = (Thread::of(&h.system), s) else {
                    self.notes.add(What::ScrewsLeft, "");
                    continue;
                };
                if s.guess {
                    self.notes.add(What::ScrewPlaces, "");
                }
                let list = out.entry(bodies.of[a]).or_default();
                let place = |origin: Vec3, z: Vec3| Transform::from_frame(&Frame { origin, z, x: perpendicular(z) });
                let length = if thread.rivet { s.grip } else { h.length };
                let (label, source) = self.fastener(&mut own, thread, length, false);
                list.push(Instance::new(label, source, place(s.head, scale(s.dir, -1.0))));
                if h.nut || thread.rivet {
                    let (label, source) = self.fastener(&mut own, thread, 0.0, true);
                    list.push(Instance::new(label, source, place(add(s.head, scale(s.dir, s.grip)), s.dir)));
                }
            }
        }
        out
    }

    /// A screw or a nut of the library, else an own part with the size that the old application draws
    fn fastener(&mut self, own: &mut HashMap<String, Id>, t: &Thread, length: f64, nut: bool) -> (String, Source) {
        let near = |c: &Component, key: &str, v: f64| c.number(key).is_some_and(|x| (x - v).abs() < 0.06);
        let is = |c: &Component, key: &str, v: &str| c.specs.get(key).is_some_and(|x| x == v);
        let fits = |c: &&Component| {
            let kind = if nut { is(c, "nutType", "nylock") } else { is(c, "headType", "socket") && near(c, "lengthMm", length) };
            kind && !t.rivet && c.category == "fastener" && c.shape.is_some() && near(c, "threadDiameterMm", t.diameter)
        };
        // One with a known mass first
        if let Some(c) = self.library.all().filter(fits).min_by_key(|c| c.mass_kg.is_none()) {
            return (c.name.clone(), Source::Component { key: c.id.clone(), length: None });
        }
        let label = match (t.rivet, nut) {
            (true, false) => format!("Rivet {}, {length:.1} mm", t.name),
            (true, true) => format!("Rivet {}, closed end", t.name),
            (false, true) => format!("Nut {}", t.name),
            _ => format!("Screw {} x {}", t.name, (length * 100.0).round() / 100.0),
        };
        let id = *own.entry(label.clone()).or_insert_with(|| {
            let bar = |name: &str, z: f64, diameter: f64, length: f64| {
                let frame = Frame { origin: [0.0, 0.0, z], ..Frame::default() };
                Feature::new(name, FeatureKind::Cylinder { frame, diameter, length, bore: Default::default(), mode: Mode::Add })
            };
            let steps = match (t.rivet, nut) {
                (true, true) => vec![bar("End", 0.0, 1.4 * t.diameter, 0.6 * t.diameter)],
                (false, true) => {
                    let bore = frc_model::Bore::Round { diameter: t.diameter };
                    vec![Feature::new("Nut", FeatureKind::HexShaft { frame: Frame::default(), across_flats: t.nut[0], length: t.nut[1], bore })]
                }
                _ => vec![bar("Head", 0.0, t.head[0], t.head[1]), bar("Shank", -length, t.diameter, length)],
            };
            let part = Part::new(label.clone(), if t.rivet { "aluminium_5052" } else { "steel" }, steps);
            self.document.parts.push(Arc::new(part));
            self.document.parts[self.document.parts.len() - 1].id
        });
        self.notes.add(What::OwnScrews, "");
        (label, Source::Part { id })
    }

    /// Season, wires and notes
    fn rest(&mut self, project: &Project) {
        let season = project.checks["season"].as_str().and_then(|s| s.strip_prefix("frc-")).and_then(|y| y.get(..4)?.parse().ok());
        self.document.season = season.or(project.checks.is_null().then_some(2026));
        let filled = |key: &str| project.checks.get(key).is_some_and(|v| !v.is_null() && !v.as_object().is_some_and(|o| o.is_empty()));
        if ["bumper", "driveMotors", "motors", "servos", "own"].iter().any(|k| filled(k)) {
            self.notes.add(What::Settings, "");
        }
        let names: HashMap<&str, (Id, &str)> = self.items.iter().map(|i| (&*i.id, (i.instance.id, &*i.name))).collect();
        for w in &project.wires {
            let (Some((a, from)), Some((b, to))) = (names.get(&*w.a), names.get(&*w.b)) else {
                self.notes.add(What::LostJoints, "");
                continue;
            };
            let (kind, carries) = match (&*w.kind, w.core.as_deref()) {
                ("guc", Some("arti")) => ("Power +", WireKind::Positive),
                ("guc", Some("eksi")) => ("Power -", WireKind::Negative),
                ("guc", _) => ("Power", WireKind::Power),
                ("can", _) => ("CAN", WireKind::Can),
                _ => ("Signal", WireKind::Signal),
            };
            if !w.via.is_empty() {
                self.notes.add(What::WireRoutes, "");
            }
            let end = |instance: &Id| WireEnd { instance: *instance, ..Default::default() };
            let wire = Wire {
                id: Id::new(), name: name(&format!("{kind}: {from} - {to}"), kind), from: end(a), to: end(b), awg: Some(w.awg),
                breaker_a: w.breaker.filter(|v| *v > 0.0), length_mm: None, kind: carries, channel: None, auto: false, extra: Default::default(),
            };
            self.document.wires.push(Arc::new(wire));
        }

        let mut notes: Vec<(String, String)> = vec![];
        for n in &project.notes {
            let part = n.part.as_deref().and_then(|p| names.get(p)).map(|(_, n)| format!("{n}: ")).unwrap_or_default();
            let first: String = n.text.lines().next().unwrap_or_default().chars().take(60).collect();
            notes.push((format!("{}{part}{first}", if n.done { "✓ " } else { "" }), n.text.clone()));
        }
        self.poses(project);
        for e in &project.extras {
            notes.push((e.name.clone(), format!("{} g", e.grams)));
            self.notes.add(What::Extras, &e.name);
        }
        for (title, text) in notes {
            let note = Note { id: Id::new(), name: name(&title, "Note"), text, source: "FRC Tasarım".into(), extra: Default::default() };
            self.document.notes.push(Arc::new(note));
        }
    }
}

impl Work<'_> {
    /// Named positions, with the one where the robot starts
    fn poses(&mut self, project: &Project) {
        let start = project.checks["startPose"].as_str();
        let robot = self.document.assemblies[0].clone();
        let mut out = vec![];
        for p in &project.poses {
            let mut values: BTreeMap<Id, f64> = BTreeMap::new();
            // A joint that follows gives its position to the joint that drives it, if that one has none
            for follows in [false, true] {
                for (id, v) in &p.values {
                    let Some(j) = self.moves.get(id).and_then(|id| robot.joints.iter().find(|j| j.id == *id)) else { continue };
                    let (master, ratio) = robot.master(j);
                    if j.follows.is_some() == follows {
                        let v = v / ratio;
                        values.entry(master.id).or_insert(master.limits.map_or(v, |[low, high]| v.clamp(low, high)));
                    }
                }
            }
            if values.is_empty() && !p.values.is_empty() {
                self.notes.add(What::Poses, &p.name);
                continue;
            }
            out.push(frc_model::Pose { start: start == Some(&*p.id), ..frc_model::Pose::new(name(&p.name, "Pose"), values) });
        }
        self.document.set_poses(out);
    }
}

/// Parent and child of each step from `start` to everything that is joined to it
fn tree(pairs: &[(usize, usize)], count: usize, start: usize) -> Vec<(usize, usize)> {
    let mut beside: Vec<Vec<usize>> = vec![vec![]; count];
    for &(a, b) in pairs {
        beside[a].push(b);
        beside[b].push(a);
    }
    let (mut seen, mut out, mut queue) = (HashSet::from([start]), vec![], VecDeque::from([start]));
    while let Some(i) = queue.pop_front() {
        for &n in &beside[i] {
            if seen.insert(n) {
                out.push((i, n));
                queue.push_back(n);
            }
        }
    }
    out
}

/// `to` goes from the coordinates of the spot to the ones of the assembly
fn fixed(parent: &Instance, child: &Instance, to: &Transform, spot: Option<&Spot>) -> Joint {
    let mut j = Joint::fixed(parent.id, child.id);
    let back = parent.transform.inverse();
    (j.origin, j.axis) = match spot {
        Some(s) => (back.point(to.point(s.center)), back.direction(to.direction(s.normal))),
        None => (back.point(child.transform.at), j.axis),
    };
    j
}

/// Sizes that the old application draws, in millimetres
struct Thread {
    id: &'static str,
    name: &'static str,
    diameter: f64,
    /// Diameter and height
    head: [f64; 2],
    /// Width across flats and height
    nut: [f64; 2],
    rivet: bool,
}

const THREADS: &[Thread] = &[
    Thread { id: "frc10", name: "#10-32", diameter: 4.826, head: [7.92, 4.83], nut: [9.53, 5.9], rivet: false },
    Thread { id: "q20", name: "1/4-20", diameter: 6.35, head: [9.53, 6.35], nut: [11.11, 7.9], rivet: false },
    Thread { id: "m5", name: "M5", diameter: 5.0, head: [8.5, 5.0], nut: [8.0, 5.0], rivet: false },
    Thread { id: "m4", name: "M4", diameter: 4.0, head: [7.0, 4.0], nut: [7.0, 5.0], rivet: false },
    Thread { id: "m3", name: "M3", diameter: 3.0, head: [5.5, 3.0], nut: [5.5, 4.0], rivet: false },
    Thread { id: "percin", name: "3/16", diameter: 4.76, head: [9.53, 1.6], nut: [0.0, 0.0], rivet: true },
];

impl Thread {
    fn of(id: &str) -> Option<&'static Thread> {
        THREADS.iter().find(|t| t.id == id)
    }
}

#[derive(Clone)]
struct Screw {
    /// Lower side of the head
    head: Vec3,
    /// From the head to the tip
    dir: Vec3,
    grip: f64,
    /// The place is not in the file and not in the shape of the maker
    guess: bool,
}

/// Thickness of a component from the place where a screw goes in
fn thickness(rims: &[Rim], from: Vec3, dir: Vec3) -> Option<f64> {
    let on_axis = |r: &&Rim| dot(r.out, dir) < -0.9999 && r.radius < 10.0 && length(sub(sub(r.center, from), scale(dir, dot(sub(r.center, from), dir)))) < 0.3;
    let rims: Vec<(f64, f64)> = rims.iter().filter(on_axis).map(|r| (dot(sub(r.center, from), dir), r.depth)).collect();
    let mut end = 0.0;
    // Steps of one hole follow each other
    while let Some((start, depth)) = rims.iter().find(|(start, depth)| (start - end).abs() < 0.1 && *depth > 0.1) {
        end = start + depth;
    }
    (end > 0.0).then_some(end)
}

/// The head is on the part without a thread, or on the part that is not a box profile
fn place_screw([a, b]: [&Item; 2], h: &Pair, thread: &Thread, [ra, rb]: &[Vec<Rim>; 2]) -> Option<Screw> {
    let (sa, sb) = (a.spot(&h.ka), b.spot(&h.kb));
    let known = sa.or(sb)?;
    // Without a nut the thread is in one of the parts; it is the part of the library if ours has a plain hole
    let threaded = |s: &Option<Spot>, other: &Option<Spot>| s.map_or(!h.nut && !thread.rivet && other.is_some_and(|o| !o.tapped), |s| s.tapped);
    let on_b = threaded(&sa, &sb) || (!threaded(&sb, &sa) && a.profile);
    let (outer, inner, ro, ri) = if on_b { (sb, sa, rb, ra) } else { (sa, sb, ra, rb) };
    let dir = outer.map(|o| o.normal).or(inner.map(|i| scale(i.normal, -1.0)))?;
    // The old application takes the shortest screw that fills the nut, so the length gives the largest thickness
    let rest = h.length - if h.nut { thread.nut[1] } else { thread.diameter } - if h.washer { 1.0 } else { 0.0 };
    let largest = |other: Option<Spot>| (rest - other.map_or(0.0, |o| o.thickness)).max(1.0);
    let mut guess = false;
    let mut thick = |s: Option<Spot>, other: Option<Spot>, rims: &[Rim], dir: Vec3, needed: bool| {
        s.map(|s| s.thickness).or_else(|| thickness(rims, known.center, dir)).unwrap_or_else(|| {
            guess |= needed;
            largest(other)
        })
    };
    let head = thick(outer, inner, ro, scale(dir, -1.0), true);
    let grip = head + thick(inner, outer, ri, dir, h.nut);
    Some(Screw { head: add(known.center, scale(dir, -head)), dir, grip, guess })
}

/// Screws between two components: holes of their shapes that continue each other. `None` if there is more than one possibility.
fn between(pairs: &[&Pair], [a, b]: [&Item; 2], [ra, rb]: [Vec<Rim>; 2]) -> Vec<Option<Screw>> {
    let Some(thread) = pairs.first().and_then(|p| Thread::of(&p.system)) else { return vec![None; pairs.len()] };
    let mut stacks = holes::stacks(&[(0, ra), (1, rb)]);
    stacks.retain(|s| (-0.1..1.0).contains(&(s.diameter - thread.diameter)));
    if stacks.len() != pairs.len() {
        return vec![None; pairs.len()];
    }
    let toward = sub(b.instance.transform.at, a.instance.transform.at);
    let place = |s: holes::Stack| {
        // The head is on the first part
        let away = dot(s.out, toward) > 0.0;
        let (head, dir) = if away { (add(s.head, scale(s.out, -s.grip)), s.out) } else { (s.head, scale(s.out, -1.0)) };
        Some(Screw { head, dir, grip: s.grip, guess: false })
    };
    stacks.into_iter().map(place).collect()
}

#[cfg(test)]
mod tests;
