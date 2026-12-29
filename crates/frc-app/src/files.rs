//! Import and export.

use crate::{Answer, App, Reply, arg, text};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use frc_engine::scene::{Leaf, Origin, Shape};
use frc_engine::wiring::list;
use frc_engine::{Library, Scene, bom, drawing, guide, mass, materials, sheet};
use frc_geometry::{Body, bought};
use frc_geometry::files::{self, Item};
use frc_geometry::protocol::{Child, Node, Product, Split};
use frc_model::{Assembly, Command, Document, Feature, FeatureKind, Id, Instance, Part, Placement, Source, Transform};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Largest file that is read
const LARGEST: u64 = 500 << 20;

fn color(text: &str) -> [f64; 3] {
    std::array::from_fn(|i| text.get(1 + 2 * i..3 + 2 * i).and_then(|h| u8::from_str_radix(h, 16).ok()).map_or(0.7, |v| v as f64 / 255.0))
}

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    if size > LARGEST {
        return Err(format!("the file is larger than {} MB", LARGEST >> 20));
    }
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// What another program knows about a part and a STEP file does not
#[derive(Clone, PartialEq)]
pub(crate) struct More {
    pub number: String,
    pub density_kg_m3: Option<f64>,
}

impl More {
    fn put(&self, part: &mut Part, volume_mm3: f64) {
        part.mass_kg = self.density_kg_m3.map(|d| d * volume_mm3 * 1e-9).filter(|m| *m > 0.0 && m.is_finite());
        if !self.number.is_empty() {
            part.extra.insert("part_number".into(), json!(self.number));
        }
    }
}

impl App {
    /// `items` chooses instances; without it the whole robot is written. `part` writes one part in its own coordinates.
    pub(crate) fn export(&self, args: &Value) -> Answer {
        let format: String = arg(args, "format")?;
        let path: PathBuf = arg(args, "path")?;
        let document = self.document();
        let (scene, part) = match args["part"].as_str() {
            Some(id) => {
                let id: Id = id.parse().map_err(text)?;
                let mut alone = document.clone();
                let part = alone.part(id).ok_or("the part does not exist")?.clone();
                let mut holder = frc_model::Assembly::new(&part.name);
                holder.instances.push(Arc::new(frc_model::Instance::new(&part.name, Source::Part { id }, Transform::default())));
                alone.root = holder.id;
                alone.assemblies = vec![Arc::new(holder)];
                (Scene::of(&alone, &self.library(), &HashMap::new()), true)
            }
            None => (Scene::of(&document, &self.library(), &HashMap::new()), false),
        };
        let chosen: Vec<Id> = if args["items"].is_null() { vec![] } else { arg(args, "items")? };
        let wanted = |l: &&Leaf| !l.hidden && !scene.shapes[l.shape].steps.is_empty() && (chosen.is_empty() || part || l.path.iter().any(|id| chosen.contains(id)));
        let leaves: Vec<&Leaf> = scene.leaves.iter().filter(wanted).collect();
        if leaves.is_empty() && !matches!(&*format, "csv" | "guide" | "wires" | "png") {
            return Err("there is nothing to export".into());
        }
        let data: Vec<u8> = match &*format {
            "step" if part || !chosen.is_empty() => {
                let (products, nodes) = flat(&scene, &leaves);
                self.engine.robot_file(&products, &nodes).map_err(text)?
            },
            "step" => self.robot_step(&document, &self.library())?,
            "stl" | "obj" | "3mf" => {
                let names: std::collections::BTreeMap<usize, &str> = leaves.iter().map(|l| (l.shape, &*l.name)).collect();
                let (jobs, next) = (names.into_iter().collect::<Vec<_>>(), AtomicUsize::new(0));
                let work = || {
                    let mut done = vec![];
                    while let Some((shape, name)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let steps = &scene.shapes[*shape].steps;
                        // Nobody prints a bought part, and its thousands of small faces would make a file of gigabytes
                        let body = if bought(steps) || args["fine"] == false { self.engine.body(steps) } else { self.engine.fine_body(steps).map(Arc::new) };
                        done.push((*shape, body.map_err(|e| format!("{name}: {e}"))?));
                    }
                    Ok::<_, String>(done)
                };
                let fine: Vec<Result<_, String>> = std::thread::scope(|s| (0..4).map(|_| s.spawn(work)).collect::<Vec<_>>().into_iter().map(|w| w.join().unwrap()).collect());
                let fine: HashMap<usize, Arc<Body>> = fine.into_iter().collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect();
                let items: Vec<Item> =
                    leaves.iter().map(|l| Item { name: l.name.clone(), body: fine[&l.shape].clone(), transform: l.transform, color: l.color.clone() }).collect();
                match &*format {
                    "stl" => files::stl(&items),
                    "obj" => files::obj(&items).into_bytes(),
                    _ => files::three_mf(&items)?,
                }
            }
            "dxf" | "svg" | "html" | "drawing" => {
                let [leaf] = leaves[..] else { return Err("choose one part for a drawing".into()) };
                let body = self.engine.body(&scene.shapes[leaf.shape].steps).map_err(text)?;
                let face = args["face"].as_u64().map(|f| f as usize);
                let shape = &scene.shapes[leaf.shape];
                if format == "html" {
                    self.page(&document, &body, shape, args["turkish"] == true, |info| sheet::html(&body, face, info))?.into_bytes()
                } else if format == "drawing" {
                    let views = self.engine.views(&shape.steps, &drawing::VIEWS).map_err(text)?;
                    self.page(&document, &body, shape, args["turkish"] == true, |info| drawing::html(&body, &views, info))?.into_bytes()
                } else {
                    let (_, lines) = files::drawing(&body, face)?;
                    if format == "dxf" { files::dxf(&lines).into_bytes() } else { files::svg(&lines).into_bytes() }
                }
            }
            // The window draws it
            "png" => STANDARD.decode(args["png"].as_str().ok_or("only the window can make a picture")?).ok().filter(|d| d.starts_with(b"\x89PNG")).ok_or("this is not a picture")?,
            "guide" => {
                let pictures: HashMap<Id, String> = if args["pictures"].is_null() { HashMap::new() } else { arg(args, "pictures")? };
                if pictures.values().any(|p| !p.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))) {
                    return Err("this is not a picture".into());
                }
                let bodies = scene.bodies(&self.engine);
                let turkish = args["turkish"] == true;
                let wires = list::html(&document, &self.wire_lengths(&document, &bodies), turkish);
                guide::html(&document, &self.library(), &scene, &bodies, &pictures, turkish).replace("</html>", &(wires + "</html>")).into_bytes()
            }
            "wires" => list::csv(&document, &self.wire_lengths(&document, &scene.bodies(&self.engine))).into_bytes(),
            "csv" => {
                let bodies = scene.bodies(&self.engine);
                bom::csv(&bom::lines(&document, &self.library(), &scene, &bodies)).into_bytes()
            }
            other => return Err(format!("the format {other:?} is not supported")),
        };
        std::fs::write(&path, &data).map_err(|e| format!("{}: {e}", path.display()))?;
        self.note("info", format!("{} written, {} bytes", path.display(), data.len()));
        Ok(Reply::Json(json!({ "path": path, "bytes": data.len() })))
    }

    /// The whole robot with its assemblies
    pub(crate) fn robot_step(&self, document: &Document, library: &Library) -> Result<Vec<u8>, String> {
        let scene = Scene::of(document, library, &HashMap::new());
        let leaves: Vec<&Leaf> = scene.leaves.iter().filter(|l| !l.hidden && !scene.shapes[l.shape].steps.is_empty()).collect();
        if leaves.is_empty() {
            return Err("there is nothing to export".into());
        }
        let (products, nodes) = tree(document, &scene, &leaves);
        self.engine.robot_file(&products, &nodes).map_err(text)
    }

    /// A page about a part; the count is the one of the whole robot
    fn page(&self, document: &Document, body: &Body, shape: &Shape, turkish: bool, make: impl Fn(&sheet::Info) -> Result<String, String>) -> Result<String, String> {
        let Origin::Part(id) = shape.origin else { return Err("choose one part for a drawing".into()) };
        let part = document.part(id).ok_or("the part does not exist")?;
        let library = self.library();
        let robot = Scene::of(document, &library, &HashMap::new());
        let count = robot.leaves.iter().filter(|l| robot.shapes[l.shape].origin == shape.origin).count().max(1);
        make(&sheet::Info {
            name: &part.name,
            project: &document.name,
            material: materials::material_of(&part.material).map_or("?", |m| m.name),
            count,
            mass_kg: mass::mass_of(&shape.origin, Some(body), document, &library),
            turkish,
        })
    }

    /// The file goes into the data directory under its SHA-256. The project has only the reference, so a file of a
    /// manufacturer never gets into a project that is shared.
    fn keep_step(&self, data: &[u8]) -> Result<String, String> {
        let sha256: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        let place = self.places.data.join("assets").join(format!("{sha256}.step"));
        if !place.exists() {
            crate::write_whole(&place, data).map_err(text)?;
        }
        Ok(sha256)
    }

    pub(crate) fn import_step(&self, path: &Path) -> Answer {
        let data = read(path)?;
        let file_name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let command = self.step_command(&data, &file_name, &|_| None)?;
        self.run(&command)
    }

    /// The command that adds a STEP file. An assembly keeps its tree, and a product that is used often is one part.
    /// `known` gives more about a product by its name.
    pub(crate) fn step_command(&self, data: &[u8], file_name: &str, known: &dyn Fn(&str) -> Option<More>) -> Result<Command, String> {
        if !data.starts_with(b"ISO-10303-21") {
            return Err("this is not a STEP file".into());
        }
        let root = self.document().root;
        let stem = file_name.rsplit_once('.').map_or(file_name, |(n, _)| n);
        let stem = if stem.is_empty() { "Imported" } else { stem };
        let sha256 = self.keep_step(data)?;
        // SolidWorks has Y up and its front at Z. In a project with other items the person places the file.
        let empty = self.document().assembly(root).is_none_or(|a| a.instances.is_empty());
        let solidworks = data[..data.len().min(4000)].windows(6).any(|w| w == b"SwSTEP");
        let place = if empty && solidworks { Transform::turn([1.0, 1.0, 1.0], std::f64::consts::TAU / 3.0) } else { Transform::default() };
        // A file with one part, or one that cannot be divided, is one part
        if data.windows(29).any(|w| w == b"NEXT_ASSEMBLY_USAGE_OCCURRENC") {
            match self.engine.split(&sha256).map_err(text).and_then(|(split, files)| {
                if several(&split) { self.products(root, stem, &split, &files, known, place).map(Some) } else { Ok(None) }
            }) {
                Ok(Some(command)) => return Ok(command),
                Ok(None) => {}
                Err(e) => self.note("warning", format!("{file_name} is one part, because its products could not be read: {e}")),
            }
        }
        let step = FeatureKind::Step { sha256, file_name: file_name.to_owned(), place: None };
        let body = self.engine.body(std::slice::from_ref(&step)).map_err(text)?;
        let mut part = Part::new(stem, "", vec![Feature::new(file_name, step)]);
        if let Some(more) = known(stem) {
            more.put(&mut part, body.solid.volume);
        }
        Ok(Command::PutPart { part, place: Some(Placement { assembly: root, transform: Transform::default() }) })
    }

    fn products(&self, root: Id, stem: &str, split: &Split, files: &[Vec<u8>], known: &dyn Fn(&str) -> Option<More>, place: Transform) -> Result<Command, String> {
        let color = |c: u32| (c != 0).then(|| format!("#{:06x}", c & 0xff_ffff));
        let title = |text: &str, other: &str| {
            let text: String = text.chars().filter(|c| !c.is_control()).take(100).collect();
            if text.trim().is_empty() { other.to_owned() } else { text.trim().to_owned() }
        };
        let mut commands = vec![];
        let (mut sources, mut assemblies) = (vec![], HashMap::new());
        for (i, (p, file)) in split.products.iter().zip(files).enumerate() {
            let name = title(&p.name, &format!("{stem} {}", i + 1));
            if p.assembly {
                let assembly = Assembly::new(name);
                sources.push(Source::Assembly { id: assembly.id });
                assemblies.insert(i, assembly);
                continue;
            }
            // With a place it is a bought part: a mesh decides about overlaps, and surfaces without a solid are allowed
            let step = FeatureKind::Step { sha256: self.keep_step(file)?, file_name: format!("{name}.step"), place: Some(Transform::default()) };
            let mut part = Part { color: color(p.color), ..Part::new(&name, "", vec![Feature::new(&name, step.clone())]) };
            if let Some(more) = known(&name) {
                let volume = self.engine.body(&[step]).map_or(0.0, |b| b.solid.volume);
                more.put(&mut part, volume);
            }
            sources.push(Source::Part { id: part.id });
            commands.push(Command::PutPart { part, place: None });
        }
        let mut top = vec![];
        for u in &split.uses {
            // SolidWorks writes only a number as the name of an item
            let numbered = u.name.strip_prefix("NAUO").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
            let own = title(if numbered { "" } else { &u.name }, &title(&split.products[u.child].name, stem));
            let instance = Instance { color: color(u.color).filter(|_| !split.products[u.child].assembly), ..Instance::new(own, sources[u.child].clone(), u.transform) };
            match u.parent {
                Some(p) => assemblies.get_mut(&p).ok_or("a part has items inside")?.instances.push(Arc::new(instance)),
                None => top.push(Instance { transform: place.then_local(&instance.transform), ..instance }),
            }
        }
        // An assembly must be there before it is used
        let mut left: Vec<usize> = assemblies.keys().copied().collect();
        left.sort_unstable();
        while !left.is_empty() {
            let waits = |i: &usize| split.uses.iter().any(|u| u.parent == Some(*i) && left.contains(&u.child));
            let (later, now): (Vec<usize>, Vec<usize>) = left.iter().partition(|i| waits(i));
            if now.is_empty() {
                return Err("the assemblies of the file contain each other".into());
            }
            commands.extend(now.iter().filter_map(|i| assemblies.remove(i)).map(|assembly| Command::PutAssembly { assembly, place: None }));
            left = later;
        }
        commands.extend(top.into_iter().map(|instance| Command::PutInstance { assembly: root, instance }));
        Ok(Command::Batch { label: format!("Import {stem}"), commands })
    }

    /// Adds components of the team and keeps them for the next start
    pub(crate) fn import_library(&self, path: &Path) -> Answer {
        let new = String::from_utf8(read(path)?).map_err(|_| "the file is not text")?;
        let mut present = self.library.write().unwrap_or_else(|e| e.into_inner());
        let mut library = (**present).clone();
        let count = library.add(&new)?;
        let own: Vec<Value> = library.all().filter(|c| c.status == frc_engine::library::Status::Local).map(|c| json!(c)).collect();
        crate::write_whole(&self.places.data.join("library.json"), json!(own).to_string().as_bytes()).map_err(text)?;
        *present = Arc::new(library);
        Ok(Reply::Json(json!({ "added": count })))
    }
}

/// More than one part after all assemblies are opened
fn several(split: &Split) -> bool {
    let (mut parts, mut open) = (0, vec![(None, 0)]);
    while let Some((parent, depth)) = open.pop() {
        for u in split.uses.iter().filter(|u| u.parent == parent) {
            if !split.products[u.child].assembly {
                parts += 1;
            } else if depth < 100 {
                open.push((Some(u.child), depth + 1));
            }
        }
        if parts > 1 {
            return true;
        }
    }
    false
}

fn product(document: &Document, scene: &Scene, leaf: &Leaf) -> Product {
    let shape = &scene.shapes[leaf.shape];
    let name = match &shape.origin {
        Origin::Part(id) => document.part(*id).map_or_else(|| leaf.name.clone(), |p| p.name.clone()),
        Origin::Component(key) | Origin::Missing(key) => key.clone(),
    };
    let color_of = match &shape.origin {
        Origin::Part(id) => document.part(*id).and_then(|p| p.color.clone().or_else(|| materials::material_of(&p.material).map(|m| m.color.into()))),
        _ => None,
    };
    Product { name, steps: shape.steps.clone(), color: color(color_of.as_deref().unwrap_or(&leaf.color)) }
}

/// Products of the used shapes, and the place of each shape in that list
fn products(document: &Document, scene: &Scene, leaves: &[&Leaf]) -> (Vec<Product>, HashMap<usize, usize>) {
    let (mut list, mut at) = (vec![], HashMap::new());
    for l in leaves {
        at.entry(l.shape).or_insert_with(|| {
            list.push(product(document, scene, l));
            list.len() - 1
        });
    }
    (list, at)
}

fn flat(scene: &Scene, leaves: &[&Leaf]) -> (Vec<Product>, Vec<Node>) {
    let (products, at) = products(&Document::new("Export"), scene, leaves);
    let children = leaves.iter().map(|l| Child { name: l.name.clone(), index: at[&l.shape], transform: l.transform }).collect();
    (products, vec![Node { name: "Export".into(), children }])
}

/// The assemblies of the document as assemblies of the file, each one once
fn tree(document: &Document, scene: &Scene, leaves: &[&Leaf]) -> (Vec<Product>, Vec<Node>) {
    let (products, at) = products(document, scene, leaves);
    let shape_of: HashMap<Id, usize> = leaves.iter().filter_map(|l| Some((*l.path.last()?, at[&l.shape]))).collect();
    let mut nodes: Vec<Node> = vec![];
    let mut done: HashMap<Id, usize> = HashMap::new();
    fn visit(id: Id, document: &Document, first: usize, shape_of: &HashMap<Id, usize>, nodes: &mut Vec<Node>, done: &mut HashMap<Id, usize>) -> usize {
        if let Some(known) = done.get(&id) {
            return *known;
        }
        let assembly = document.assembly(id).expect("the document is valid");
        let poses = assembly.poses(&HashMap::new());
        let mut children = vec![];
        for i in assembly.instances.iter().filter(|i| !i.hidden) {
            let index = match i.source {
                Source::Assembly { id } => Some(visit(id, document, first, shape_of, nodes, done)),
                _ => shape_of.get(&i.id).copied(),
            };
            children.extend(index.map(|index| Child { name: i.name.clone(), index, transform: poses[&i.id] }));
        }
        nodes.push(Node { name: assembly.name.clone(), children });
        done.insert(id, first + nodes.len() - 1);
        first + nodes.len() - 1
    }
    visit(document.root, document, products.len(), &shape_of, &mut nodes, &mut done);
    (products, nodes)
}
