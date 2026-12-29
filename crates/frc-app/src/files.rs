//! Import and export.

use crate::{Answer, App, Reply, arg, text};
use frc_engine::scene::{Leaf, Origin, Shape};
use frc_engine::{Scene, bom, drawing, guide, mass, materials, sheet};
use frc_geometry::Body;
use frc_geometry::files::{self, Item};
use frc_geometry::protocol::{Child, Node, Product};
use frc_model::{Command, Document, Feature, FeatureKind, Id, Part, Placement, Source, Transform};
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
        if leaves.is_empty() && format != "csv" && format != "guide" {
            return Err("there is nothing to export".into());
        }
        let data: Vec<u8> = match &*format {
            "step" if part || !chosen.is_empty() => {
                let (products, nodes) = flat(&scene, &leaves);
                self.engine.robot_file(&products, &nodes).map_err(text)?
            },
            "step" => {
                let (products, nodes) = tree(&document, &scene, &leaves);
                self.engine.robot_file(&products, &nodes).map_err(text)?
            },
            "stl" | "obj" | "3mf" => {
                let names: std::collections::BTreeMap<usize, &str> = leaves.iter().map(|l| (l.shape, &*l.name)).collect();
                let (jobs, next) = (names.into_iter().collect::<Vec<_>>(), AtomicUsize::new(0));
                let work = || {
                    let mut done = vec![];
                    while let Some((shape, name)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        done.push((*shape, Arc::new(self.engine.fine_body(&scene.shapes[*shape].steps).map_err(|e| format!("{name}: {e}"))?)));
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
            "guide" => {
                let bodies = scene.bodies(&self.engine);
                guide::html(&document, &self.library(), &scene, &bodies, args["turkish"] == true).into_bytes()
            }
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
    pub(crate) fn import_step(&self, path: &Path) -> Answer {
        let data = read(path)?;
        if !data.starts_with(b"ISO-10303-21") {
            return Err("this is not a STEP file".into());
        }
        let sha256: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        let place = self.places.data.join("assets").join(format!("{sha256}.step"));
        if !place.exists() {
            crate::write_whole(&place, &data).map_err(text)?;
        }
        let file_name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let step = FeatureKind::Step { sha256, file_name: file_name.clone(), place: None };
        self.engine.body(std::slice::from_ref(&step)).map_err(text)?;
        let name = file_name.rsplit_once('.').map_or(&*file_name, |(n, _)| n).to_owned();
        let part = Part::new(if name.is_empty() { "Imported" } else { &name }, "", vec![Feature::new(file_name, step)]);
        let place = Some(Placement { assembly: self.document().root, transform: Transform::default() });
        self.run(&Command::PutPart { part, place })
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
