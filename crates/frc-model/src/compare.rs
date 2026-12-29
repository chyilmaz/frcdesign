//! Differences between two documents, item by item. An item is found again by its ID, so a new name or another order is
//! not an exchange. A joint is found by the instance that it moves, because an instance has at most one.
//!
//! [`Table`] is also the base of `merge`.

use crate::math::{Transform, length, sub};
use crate::{Assembly, Document, Id, Instance, Joint, JointKind, Mechanism, Note, Part, Source, Units, Wire, WireEnd};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// Name of an item that both documents can have
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Key {
    Name,
    Season,
    /// A field of the project that this version does not know
    Extra(String),
    Part(Id),
    Assembly(Id),
    Instance(Id),
    /// By the child
    Joint(Id),
    Mechanism(Id),
    Wire(Id),
    Note(Id),
}

/// Content of an item. Instances and joints have the assembly that owns them.
#[derive(Clone, Debug)]
pub(crate) enum Item {
    Name(String),
    Season(Option<u16>),
    Extra(Value),
    Part(Arc<Part>),
    /// Without its instances and joints
    Assembly(Arc<Assembly>),
    Instance(Id, Arc<Instance>),
    Joint(Id, Joint),
    Mechanism(Arc<Mechanism>),
    Wire(Arc<Wire>),
    Note(Arc<Note>),
}

/// The items of one document, in its order
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    pub order: Vec<Key>,
    pub items: HashMap<Key, Item>,
}

/// Distance in millimetres and angle in degrees between two places
fn moved(a: &Transform, b: &Transform) -> (f64, f64) {
    let between = a.rotation.iter().zip(b.rotation).map(|(x, y)| x * y).sum::<f64>().abs().min(1.0);
    (length(sub(a.at, b.at)), 2.0 * between.acos().to_degrees())
}

/// Calculations change the last digits of a place. That is not a change of the design.
fn same_place(a: &Transform, b: &Transform) -> bool {
    let turned = (0..4).map(|i| (a.rotation[i] - b.rotation[i]).abs()).fold(0.0, f64::max);
    let opposite = (0..4).map(|i| (a.rotation[i] + b.rotation[i]).abs()).fold(0.0, f64::max);
    length(sub(a.at, b.at)) < 1e-6 && turned.min(opposite) < 1e-9
}

impl Item {
    pub fn same(&self, other: &Item) -> bool {
        match (self, other) {
            (Item::Name(a), Item::Name(b)) => a == b,
            (Item::Season(a), Item::Season(b)) => a == b,
            (Item::Extra(a), Item::Extra(b)) => a == b,
            (Item::Part(a), Item::Part(b)) => a == b,
            (Item::Assembly(a), Item::Assembly(b)) => a.name == b.name && a.loops == b.loops && a.extra == b.extra,
            (Item::Instance(in_a, a), Item::Instance(in_b, b)) => {
                in_a == in_b && same_place(&a.transform, &b.transform) && **a == Instance { transform: a.transform, ..(**b).clone() }
            }
            (Item::Joint(in_a, a), Item::Joint(in_b, b)) => {
                let fixed = a.kind == JointKind::Fixed && b.kind == JointKind::Fixed && a.parent == b.parent && a.extra == b.extra;
                in_a == in_b && (fixed || a == b)
            }
            (Item::Mechanism(a), Item::Mechanism(b)) => a == b,
            (Item::Wire(a), Item::Wire(b)) => a == b,
            (Item::Note(a), Item::Note(b)) => a == b,
            _ => false,
        }
    }
}

impl Table {
    pub fn of(doc: &Document) -> Table {
        // A new field of the document must get a place here
        let Document { name, units: Units::Mm, season, root: _, parts, assemblies, mechanisms, wires, notes, extra } = doc;
        let mut t = Table::default();
        t.put(Key::Name, Item::Name(name.clone()));
        t.put(Key::Season, Item::Season(*season));
        extra.iter().for_each(|(k, v)| t.put(Key::Extra(k.clone()), Item::Extra(v.clone())));
        parts.iter().for_each(|p| t.put(Key::Part(p.id), Item::Part(p.clone())));
        for a in assemblies {
            let bare = Assembly { id: a.id, name: a.name.clone(), instances: vec![], joints: vec![], loops: a.loops.clone(), extra: a.extra.clone() };
            t.put(Key::Assembly(a.id), Item::Assembly(Arc::new(bare)));
            a.instances.iter().for_each(|i| t.put(Key::Instance(i.id), Item::Instance(a.id, i.clone())));
            a.joints.iter().for_each(|j| t.put(Key::Joint(j.child), Item::Joint(a.id, j.clone())));
        }
        mechanisms.iter().for_each(|m| t.put(Key::Mechanism(m.id), Item::Mechanism(m.clone())));
        wires.iter().for_each(|w| t.put(Key::Wire(w.id), Item::Wire(w.clone())));
        notes.iter().for_each(|n| t.put(Key::Note(n.id), Item::Note(n.clone())));
        t
    }

    pub fn put(&mut self, key: Key, item: Item) {
        if self.items.insert(key.clone(), item).is_none() {
            self.order.push(key);
        }
    }

    /// Name of an item for a person
    pub fn name(&self, key: &Key) -> String {
        match self.items.get(key) {
            Some(Item::Name(n)) => n.clone(),
            Some(Item::Season(_) | Item::Extra(_)) | None => String::new(),
            Some(Item::Part(p)) => p.name.clone(),
            Some(Item::Assembly(a)) => a.name.clone(),
            Some(Item::Instance(_, i)) => i.name.clone(),
            Some(Item::Joint(_, j)) => format!("{} → {}", self.name(&Key::Instance(j.child)), self.name(&Key::Instance(j.parent))),
            Some(Item::Mechanism(m)) => m.name.clone(),
            Some(Item::Wire(w)) => w.name.clone(),
            Some(Item::Note(n)) => n.name.clone(),
        }
    }

    /// The ID that the window knows. A joint has its own one here.
    fn id(&self, key: &Key) -> Option<Id> {
        match (key, self.items.get(key)) {
            (_, Some(Item::Joint(_, j))) => Some(j.id),
            (Key::Part(id) | Key::Assembly(id) | Key::Instance(id) | Key::Joint(id) | Key::Mechanism(id) | Key::Wire(id) | Key::Note(id), _) => Some(*id),
            _ => None,
        }
    }

    fn joint_name(&self, id: Id) -> String {
        let of = |(k, i): (&Key, &Item)| matches!(i, Item::Joint(_, j) if j.id == id).then(|| self.name(k));
        self.items.iter().find_map(of).unwrap_or_default()
    }

    fn end(&self, end: &WireEnd) -> String {
        let name = self.name(&Key::Instance(end.instance));
        if end.port.is_empty() { name } else { format!("{name}, {}", end.port) }
    }

    fn source(&self, source: &Source) -> String {
        match source {
            Source::Part { id } => self.name(&Key::Part(*id)),
            Source::Assembly { id } => self.name(&Key::Assembly(*id)),
            Source::Component { key, .. } => key.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Added,
    Removed,
    Changed,
}

/// One value that is different. `null` means that there was no value.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Detail {
    /// Name of the field in the project format, or a word like `moved`
    pub field: String,
    /// Name of the step of a part
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    pub from: Value,
    pub to: Value,
    /// `mm`, `deg`, or empty
    pub unit: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    /// `project`, `part`, `assembly`, `instance`, `joint`, `mechanism`, `wire` or `note`
    pub kind: &'static str,
    pub id: Option<Id>,
    pub name: String,
    pub what: What,
    pub details: Vec<Detail>,
}

pub(crate) fn kind(key: &Key) -> &'static str {
    match key {
        Key::Name | Key::Season | Key::Extra(_) => "project",
        Key::Part(_) => "part",
        Key::Assembly(_) => "assembly",
        Key::Instance(_) => "instance",
        Key::Joint(_) => "joint",
        Key::Mechanism(_) => "mechanism",
        Key::Wire(_) => "wire",
        Key::Note(_) => "note",
    }
}

fn unit(field: &str) -> &'static str {
    match field {
        "width" | "height" | "wall" | "length" | "diameter" | "across_flats" | "depth" | "radius" | "distance" | "spacing" | "pitch" | "roller" | "size" | "module_mm" => "mm",
        f if f.ends_with("_mm") => "mm",
        "angle" | "pressure_angle" => "deg",
        f if f.ends_with("_deg") => "deg",
        _ => "",
    }
}

#[derive(Default)]
struct Details(Vec<Detail>);

impl Details {
    fn add(&mut self, field: &str, from: Value, to: Value, unit: &'static str) {
        if from != to {
            self.0.push(Detail { field: field.into(), step: None, from, to, unit });
        }
    }

    /// Fields of two objects. Lists and objects inside them are only named, because their numbers say nothing to a person.
    fn fields(&mut self, a: &Map<String, Value>, b: &Map<String, Value>, without: &[&str]) {
        let names = a.keys().chain(b.keys().filter(|k| !a.contains_key(*k)));
        for k in names.filter(|k| !without.contains(&k.as_str())) {
            let (from, to) = (a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null));
            let short = |v: &Value| match v {
                Value::Array(list) if list.len() <= 4 && list.iter().all(Value::is_number) => {
                    let text: Vec<String> = list.iter().map(|v| format!("{}", (v.as_f64().unwrap_or(0.0) * 1e4).round() / 1e4)).collect();
                    json!(text.join(" × "))
                }
                Value::Array(_) | Value::Object(_) => Value::Null,
                other => other.clone(),
            };
            if from != to {
                self.0.push(Detail { field: k.clone(), step: None, from: short(from), to: short(to), unit: unit(k) });
            }
        }
    }
}

fn object<T: Serialize>(value: &T) -> Map<String, Value> {
    match serde_json::to_value(value) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// Values of the dimensions of a sketch by the ID of the constraint
fn dimensions(sketch: &Value) -> HashMap<u64, (String, f64)> {
    let list = sketch["constraints"].as_array().into_iter().flatten();
    list.filter_map(|c| Some((c["id"].as_u64()?, (c["type"].as_str()?.to_owned(), c["value"].as_f64().or(c["degrees"].as_f64())?)))).collect()
}

fn part_details(a: &Part, b: &Part) -> Vec<Detail> {
    let mut d = Details::default();
    d.fields(&object(a), &object(b), &["id", "features"]);
    for f in &b.features {
        let Some(old) = a.features.iter().find(|o| o.id == f.id) else {
            d.add("step_added", Value::Null, json!(f.name), "");
            continue;
        };
        if old == f {
            continue;
        }
        let (from, to) = (object(old), object(f));
        let mut own = Details::default();
        own.fields(&from, &to, &["id", "sketch", "frame", "enabled", "feature", "points"]);
        own.add("enabled", json!(old.enabled), json!(f.enabled), "");
        let step_of = |p: &Part, m: &Map<String, Value>| json!(p.features.iter().find(|f| m.get("feature") == Some(&json!(f.id))).map(|f| &f.name));
        own.add("repeats", step_of(a, &from), step_of(b, &to), "");
        if from.get("points") != to.get("points") {
            let [x, y] = [&from, &to].map(|m| m.get("points").and_then(Value::as_array).map(Vec::len));
            if x == y { own.0.push(Detail { field: "points".into(), step: None, from: Value::Null, to: Value::Null, unit: "" }) } else { own.add("points", json!(x), json!(y), "") }
        }
        if from.get("frame") != to.get("frame") {
            let at = |m: &Map<String, Value>| m.get("frame").map_or(Value::Null, |f| f["origin"].clone());
            let mut place = Details::default();
            place.fields(&Map::from_iter([("place".into(), at(&from))]), &Map::from_iter([("place".into(), at(&to))]), &[]);
            if place.0.is_empty() {
                own.0.push(Detail { field: "direction".into(), step: None, from: Value::Null, to: Value::Null, unit: "" });
            }
            own.0.append(&mut place.0);
        }
        if let (Some(x), Some(y)) = (from.get("sketch"), to.get("sketch")) && x != y {
            let (x, y) = (dimensions(x), dimensions(y));
            let mut ids: Vec<&u64> = y.keys().filter(|k| x.get(k).is_some_and(|v| v != &y[k])).collect();
            ids.sort();
            if ids.is_empty() {
                own.0.push(Detail { field: "sketch".into(), step: None, from: Value::Null, to: Value::Null, unit: "" });
            }
            for id in ids {
                own.add("dimension", json!(x[id].1), json!(y[id].1), if y[id].0 == "angle" { "deg" } else { "mm" });
            }
        }
        d.0.extend(own.0.into_iter().map(|o| Detail { step: Some(f.name.clone()), ..o }));
    }
    for old in a.features.iter().filter(|o| b.features.iter().all(|f| f.id != o.id)) {
        d.add("step_removed", json!(old.name), Value::Null, "");
    }
    let order = |x: &Part, y: &Part| x.features.iter().map(|f| f.id).filter(|id| y.features.iter().any(|f| f.id == *id)).collect::<Vec<_>>();
    if order(a, b) != order(b, a) {
        d.0.push(Detail { field: "step_order".into(), step: None, from: Value::Null, to: Value::Null, unit: "" });
    }
    d.0
}

/// What is different between two forms of one item. `a` and `b` are the tables that have them, for the names.
pub(crate) fn details(key: &Key, a: &Table, b: &Table) -> Vec<Detail> {
    let mut d = Details::default();
    match (a.items.get(key), b.items.get(key)) {
        (Some(Item::Name(x)), Some(Item::Name(y))) => d.add("name", json!(x), json!(y), ""),
        (Some(Item::Season(x)), Some(Item::Season(y))) => d.add("season", json!(x), json!(y), ""),
        (Some(Item::Extra(x)), Some(Item::Extra(y))) => d.fields(&Map::from_iter([("value".into(), x.clone())]), &Map::from_iter([("value".into(), y.clone())]), &[]),
        (Some(Item::Part(x)), Some(Item::Part(y))) => return part_details(x, y),
        (Some(Item::Assembly(x)), Some(Item::Assembly(y))) => {
            d.fields(&object(&**x), &object(&**y), &["id", "loops"]);
            let names = |a: &Assembly| json!(a.loops.iter().map(|l| l.name.clone()).collect::<Vec<_>>().join(", "));
            d.add("closed_chains", names(x), names(y), "");
            if x.loops != y.loops && names(x) == names(y) {
                d.0.push(Detail { field: "closed_chains".into(), step: None, from: Value::Null, to: Value::Null, unit: "" });
            }
        }
        (Some(Item::Instance(in_x, x)), Some(Item::Instance(in_y, y))) => {
            d.add("name", json!(x.name), json!(y.name), "");
            d.add("shows", json!(a.source(&x.source)), json!(b.source(&y.source)), "");
            if let (Source::Component { length: from, .. }, Source::Component { length: to, .. }) = (&x.source, &y.source) {
                d.add("length", json!(from), json!(to), "mm");
            }
            d.add("assembly", json!(a.name(&Key::Assembly(*in_x))), json!(b.name(&Key::Assembly(*in_y))), "");
            if !same_place(&x.transform, &y.transform) {
                let (distance, angle) = moved(&x.transform, &y.transform);
                if distance >= 1e-6 {
                    d.add("moved", Value::Null, json!(distance), "mm");
                }
                if angle >= 1e-4 {
                    d.add("turned", Value::Null, json!(angle), "deg");
                }
            }
            d.add("hidden", json!(x.hidden), json!(y.hidden), "");
            d.add("color", json!(x.color), json!(y.color), "");
            let (from, to) = (x.electrical.clone().unwrap_or_default(), y.electrical.clone().unwrap_or_default());
            d.fields(&object(&from), &object(&to), &[]);
            d.fields(&x.extra, &y.extra, &[]);
        }
        (Some(Item::Joint(_, x)), Some(Item::Joint(_, y))) => {
            let unit = if y.kind == JointKind::Revolute { "deg" } else { "mm" };
            d.add("joined_to", json!(a.name(&Key::Instance(x.parent))), json!(b.name(&Key::Instance(y.parent))), "");
            d.add("kind", json!(x.kind), json!(y.kind), "");
            if y.kind != JointKind::Fixed {
                d.add("name", json!(x.name), json!(y.name), "");
                d.add("position", json!(x.value), json!(y.value), unit);
                let limit = |j: &Joint, i: usize| json!(j.limits.map(|l| l[i]));
                d.add("lowest", limit(x, 0), limit(y, 0), unit);
                d.add("highest", limit(x, 1), limit(y, 1), unit);
                d.add("follows", json!(x.follows.map(|f| a.joint_name(f.joint))), json!(y.follows.map(|f| b.joint_name(f.joint))), "");
                d.add("ratio", json!(x.follows.map(|f| f.ratio)), json!(y.follows.map(|f| f.ratio)), "");
                if (x.origin, x.axis) != (y.origin, y.axis) {
                    d.0.push(Detail { field: "axis".into(), step: None, from: Value::Null, to: Value::Null, unit: "" });
                }
            }
            d.fields(&x.extra, &y.extra, &[]);
        }
        (Some(Item::Mechanism(x)), Some(Item::Mechanism(y))) => {
            d.fields(&object(&**x), &object(&**y), &["id", "joint"]);
            d.add("joint", json!(x.joint.map(|j| a.joint_name(j))), json!(y.joint.map(|j| b.joint_name(j))), "");
        }
        (Some(Item::Wire(x)), Some(Item::Wire(y))) => {
            d.add("from", json!(a.end(&x.from)), json!(b.end(&y.from)), "");
            d.add("to", json!(a.end(&x.to)), json!(b.end(&y.to)), "");
            d.fields(&object(&**x), &object(&**y), &["id", "from", "to"]);
        }
        (Some(Item::Note(x)), Some(Item::Note(y))) => d.fields(&object(&**x), &object(&**y), &["id"]),
        _ => {}
    }
    d.0
}

/// The change of one item, or nothing if it is the same in both
pub(crate) fn change(key: &Key, a: &Table, b: &Table) -> Option<Change> {
    let (what, from) = match (a.items.get(key), b.items.get(key)) {
        (Some(x), Some(y)) if !x.same(y) => (What::Changed, b),
        (None, Some(_)) => (What::Added, b),
        (Some(_), None) => (What::Removed, a),
        _ => return None,
    };
    Some(Change { kind: kind(key), id: from.id(key), name: from.name(key), what, details: details(key, a, b) })
}

/// All changes from `a` to `b`: first what `b` has, in its order, then what is gone
pub fn compare(a: &Document, b: &Document) -> Vec<Change> {
    let (a, b) = (Table::of(a), Table::of(b));
    let gone = a.order.iter().filter(|k| !b.items.contains_key(k));
    b.order.iter().chain(gone).filter_map(|k| change(k, &a, &b)).collect()
}

/// True if nothing that a person can see is different
pub fn same(a: &Document, b: &Document) -> bool {
    let (a, b) = (Table::of(a), Table::of(b));
    a.items.len() == b.items.len() && a.items.iter().all(|(k, x)| b.items.get(k).is_some_and(|y| x.same(y)))
}
