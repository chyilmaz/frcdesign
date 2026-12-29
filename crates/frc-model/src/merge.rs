//! Puts the work of two people together. `base` is the version from which both started.
//!
//! - An item that only one side changed comes from that side.
//! - An item that both sides changed in a different way is a conflict, and the person chooses.
//! - What a kept item needs is kept too, also when the other side deleted it. Nothing that somebody made is lost without
//!   a choice; [`Merged::notices`] names each such item.
//! - Joints or assemblies that make a circle only together are one conflict.
//!
//! The function has no state. The window calls it again with each new choice.

use crate::compare::{Change, Item, Key, Table, change, details, kind};
use crate::{Assembly, Document, Error, Id, JointKind, Result, Source, WireEnd};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Ours,
    Theirs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Both sides changed the same item
    Both,
    /// The changes make a circle together
    Circle,
}

#[derive(Clone, Debug, Serialize)]
pub struct Conflict {
    /// Name of the conflict in the choices
    pub key: String,
    pub reason: Reason,
    /// What each side did
    pub ours: Vec<Change>,
    pub theirs: Vec<Change>,
    /// `None` until the person chose. The document has our form until then.
    pub chosen: Option<Side>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// One side deleted it, but something that is kept needs it
    Kept,
    /// The joint that it used is gone
    JointGone,
    /// The joint is left out because its two ends are not in one assembly any more
    LeftOut,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Noticed {
    pub kind: &'static str,
    pub name: String,
    pub notice: Notice,
}

#[derive(Clone, Debug)]
pub struct Merged {
    pub document: Document,
    pub conflicts: Vec<Conflict>,
    /// What comes from the other side without a question
    pub theirs: Vec<Change>,
    pub notices: Vec<Noticed>,
}

/// The names of all items that an item needs
fn needs(item: &Item) -> Vec<Key> {
    match item {
        Item::Instance(owner, i) => {
            let source = match i.source {
                Source::Part { id } => Some(Key::Part(id)),
                Source::Assembly { id } => Some(Key::Assembly(id)),
                Source::Component { .. } => None,
            };
            [Key::Assembly(*owner)].into_iter().chain(source).collect()
        }
        Item::Joint(owner, j) => vec![Key::Assembly(*owner), Key::Instance(j.parent), Key::Instance(j.child)],
        Item::Wire(w) => [&w.from, &w.to].into_iter().flat_map(|e: &WireEnd| e.path.iter().chain([&e.instance]).map(|id| Key::Instance(*id))).collect(),
        _ => vec![],
    }
}

fn key_text(keys: &BTreeSet<Key>) -> String {
    let one = |k: &Key| match k {
        Key::Name => "name".into(),
        Key::Season => "season".into(),
        Key::Extra(name) => format!("field:{name}"),
        Key::Part(id) | Key::Assembly(id) | Key::Instance(id) | Key::Joint(id) | Key::Mechanism(id) | Key::Wire(id) | Key::Note(id) => format!("{}:{id}", kind(k)),
    };
    keys.iter().map(one).collect::<Vec<String>>().join("+")
}

/// Items with one common decision
struct Group {
    keys: BTreeSet<Key>,
    reason: Reason,
    /// The other side does not work, so there is no choice
    only: Option<Side>,
}

impl Group {
    fn chosen(&self, choices: &BTreeMap<String, Side>) -> Option<Side> {
        self.only.or_else(|| choices.get(&key_text(&self.keys)).copied())
    }
}

struct Work<'a> {
    base: &'a Table,
    ours: &'a Table,
    theirs: &'a Table,
}

type Chosen = BTreeMap<Key, Item>;

impl Work<'_> {
    fn side(&self, side: Side) -> &Table {
        match side {
            Side::Ours => self.ours,
            Side::Theirs => self.theirs,
        }
    }

    fn changed(&self, key: &Key, side: Side) -> bool {
        match (self.base.items.get(key), self.side(side).items.get(key)) {
            (Some(a), Some(b)) => !a.same(b),
            (None, None) => false,
            _ => true,
        }
    }

    fn all_keys(&self) -> impl Iterator<Item = &Key> {
        self.ours.order.iter().chain(self.theirs.order.iter().filter(|k| !self.ours.items.contains_key(*k)))
    }

    fn find(&self, key: &Key) -> Option<&Item> {
        [self.ours, self.theirs, self.base].iter().find_map(|t| t.items.get(key))
    }

    /// Brings back what kept items need, and what one side deleted only because it deleted the item that is kept now.
    /// Returns what is there against the decision of a side.
    fn complete(&self, chosen: &mut Chosen) -> BTreeSet<Key> {
        let mut back = BTreeSet::new();
        loop {
            let mut add: Vec<Key> = chosen.values().flat_map(needs).filter(|k| !chosen.contains_key(k)).collect();
            for key in self.base.order.iter().filter(|k| !chosen.contains_key(*k)) {
                let deleted = [Side::Ours, Side::Theirs].map(|s| !self.side(s).items.contains_key(key));
                if deleted == [true, true] {
                    continue;
                }
                let deleter = if deleted[0] { self.ours } else { self.theirs };
                let item = self.find(key).expect("the base has it");
                let needed = needs(item);
                // It was deleted with one of the items that it needs, and that one is kept
                let with_it = needed.iter().any(|n| !deleter.items.contains_key(n) && chosen.contains_key(n));
                // A joint with a position would move the child a second time, because the deletion kept its place
                let still = !matches!(item, Item::Joint(_, j) if j.value != 0.0 && !self.unchanged_place(j.child, chosen));
                if with_it && still && needed.iter().all(|n| chosen.contains_key(n)) && !self.changed(key, if deleted[0] { Side::Theirs } else { Side::Ours }) {
                    add.push(key.clone());
                }
            }
            if add.is_empty() {
                return back;
            }
            for key in add {
                let item = self.find(&key).expect("the side that needs it has it").clone();
                chosen.insert(key.clone(), item);
                back.insert(key);
            }
        }
    }

    fn unchanged_place(&self, child: Id, chosen: &Chosen) -> bool {
        let key = Key::Instance(child);
        matches!((self.base.items.get(&key), chosen.get(&key)), (Some(a), Some(b)) if a.same(b))
    }

    /// Items of one circle of joints, of joints that follow each other, or of assemblies
    fn circle(&self, chosen: &Chosen) -> Option<Vec<Key>> {
        let mut parent_of = HashMap::new();
        let mut leader_of = HashMap::new();
        let mut inside: HashMap<Id, Vec<(Id, &Key)>> = HashMap::new();
        for (key, item) in chosen {
            match item {
                Item::Joint(_, j) => {
                    parent_of.insert(j.child, j.parent);
                    leader_of.extend(j.follows.map(|f| (j.id, (f.joint, j.child))));
                }
                Item::Instance(owner, i) => {
                    if let Source::Assembly { id } = i.source {
                        inside.entry(*owner).or_default().push((id, key));
                    }
                }
                _ => {}
            }
        }
        let mut free = HashSet::new();
        for &start in parent_of.keys() {
            let (mut path, mut at) = (vec![], start);
            while !free.contains(&at) && !path.contains(&at) {
                path.push(at);
                match parent_of.get(&at) {
                    Some(p) => at = *p,
                    None => break,
                }
            }
            if parent_of.contains_key(&at) && !free.contains(&at) && let Some(from) = path.iter().position(|x| *x == at) {
                return Some(path[from..].iter().map(|id| Key::Joint(*id)).collect());
            }
            free.extend(path);
        }
        for &start in leader_of.keys() {
            let (mut path, mut at): (Vec<(Id, Id)>, Id) = (vec![], start);
            while let Some((leader, child)) = leader_of.get(&at) {
                if let Some(from) = path.iter().position(|(id, _)| *id == at) {
                    return Some(path[from..].iter().map(|(_, child)| Key::Joint(*child)).collect());
                }
                path.push((at, *child));
                at = *leader;
            }
        }
        // Depth first, without recursion because the depth is not known here
        let mut done = HashSet::new();
        for &start in inside.keys() {
            let mut path: Vec<(Id, usize, Option<&Key>)> = vec![(start, 0, None)];
            while let Some((id, next, _)) = path.last_mut() {
                let child = inside.get(id).filter(|_| !done.contains(id)).and_then(|c| c.get(*next)).copied();
                *next += 1;
                let Some((child, key)) = child else {
                    done.insert(*id);
                    path.pop();
                    continue;
                };
                if let Some(from) = path.iter().position(|(id, ..)| *id == child) {
                    return Some(path[from + 1..].iter().filter_map(|(_, _, k)| *k).chain([key]).cloned().collect());
                }
                path.push((child, 0, Some(key)));
            }
        }
        None
    }

    fn change(&self, key: &Key, side: Side) -> Option<Change> {
        let other = if side == Side::Ours { Side::Theirs } else { Side::Ours };
        let mut c = change(key, self.base, self.side(side))?;
        if self.base.items.get(key).is_none() {
            // Both sides made it, so the person needs the difference between them
            c.details = details(key, self.side(other), self.side(side));
        }
        Some(c)
    }
}

/// Without a `base`, everything that is different is a conflict, and an item that only one side has stays.
pub fn merge(base: Option<&Document>, ours: &Document, theirs: &Document, choices: &BTreeMap<String, Side>) -> Result<Merged> {
    if ours.root != theirs.root || base.is_some_and(|b| b.root != ours.root) {
        return Err(Error::Validation("these are two different projects and not two versions of one project".into()));
    }
    let (our_table, their_table) = (Table::of(ours), Table::of(theirs));
    let base_table = base.map_or_else(
        || {
            let equal = |(k, x): (&Key, &Item)| their_table.items.get(k).is_some_and(|y| x.same(y));
            let items: HashMap<Key, Item> = our_table.items.iter().filter(|x| equal((x.0, x.1))).map(|(k, x)| (k.clone(), x.clone())).collect();
            Table { order: our_table.order.iter().filter(|k| items.contains_key(*k)).cloned().collect(), items }
        },
        Table::of,
    );
    let w = Work { base: &base_table, ours: &our_table, theirs: &their_table };

    let (mut sides, mut groups): (BTreeMap<Key, Side>, Vec<Group>) = Default::default();
    for key in w.all_keys().chain(base_table.order.iter()).cloned().collect::<BTreeSet<_>>() {
        let equal = match (our_table.items.get(&key), their_table.items.get(&key)) {
            (Some(a), Some(b)) => a.same(b),
            (None, None) => true,
            _ => false,
        };
        if equal {
            // Equal joints can have two IDs. Both people must get the same one.
            let id = |t: &Table| if let Some(Item::Joint(_, j)) = t.items.get(&key) { Some(j.id) } else { None };
            sides.insert(key.clone(), if id(&their_table) < id(&our_table) { Side::Theirs } else { Side::Ours });
        } else if !w.changed(&key, Side::Theirs) {
            sides.insert(key, Side::Ours);
        } else if !w.changed(&key, Side::Ours) {
            sides.insert(key, Side::Theirs);
        } else {
            groups.push(Group { keys: BTreeSet::from([key]), reason: Reason::Both, only: None });
        }
    }

    // A circle can appear after each choice, so the groups grow until there is none
    let (chosen, back) = loop {
        let mut chosen = Chosen::new();
        let mut take = |key: &Key, side: Side| {
            if let Some(item) = w.side(side).items.get(key) {
                chosen.insert(key.clone(), item.clone());
            }
        };
        sides.iter().for_each(|(k, s)| take(k, *s));
        for g in &groups {
            let side = g.chosen(choices).unwrap_or(Side::Ours);
            g.keys.iter().for_each(|k| take(k, side));
        }
        let back = w.complete(&mut chosen);
        let Some(circle) = w.circle(&chosen) else { break (chosen, back) };
        let mut group: BTreeSet<Key> = circle.into_iter().filter(|k| w.changed(k, Side::Ours) || w.changed(k, Side::Theirs)).collect();
        if let Some(g) = groups.iter_mut().find(|g| !group.is_empty() && g.keys.is_superset(&group)) {
            // This side deleted an item that has to stay. The circle cannot be in the other side, because that one is valid.
            if g.only.is_some() {
                return Err(Error::Validation("these versions cannot be merged item by item; take one of them completely".into()));
            }
            g.only = Some(if g.chosen(choices) == Some(Side::Theirs) { Side::Ours } else { Side::Theirs });
            continue;
        }
        // An item is in one group only
        let (touching, rest): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| !g.keys.is_disjoint(&group));
        group.extend(touching.into_iter().flat_map(|g| g.keys));
        sides.retain(|k, _| !group.contains(k));
        groups = rest;
        groups.push(Group { keys: group, reason: Reason::Circle, only: None });
    };

    let order: Vec<Key> = w.all_keys().chain(base_table.order.iter().filter(|k| !our_table.items.contains_key(*k) && !their_table.items.contains_key(*k))).cloned().collect();
    let result = Table { order: order.into_iter().filter(|k| chosen.contains_key(k)).collect(), items: chosen.into_iter().collect() };
    let mut notices: Vec<Noticed> = back.iter().map(|k| Noticed { kind: kind(k), name: result.name(k), notice: Notice::Kept }).collect();
    let document = build(&result, [ours, theirs], &mut notices);
    document.validate()?;

    let in_groups: HashSet<&Key> = groups.iter().flat_map(|g| &g.keys).collect();
    let theirs = w.all_keys().chain(base_table.order.iter().filter(|k| !our_table.items.contains_key(*k)));
    let theirs = their_table.order.iter().chain(theirs.filter(|k| !their_table.items.contains_key(*k))).filter(|k| !in_groups.contains(k) && !back.contains(k));
    let theirs = theirs.filter(|k| w.changed(k, Side::Theirs)).filter_map(|k| change(k, &our_table, &their_table)).collect();
    let conflicts = groups
        .iter()
        .map(|g| {
            let of = |side| g.keys.iter().filter_map(|k| w.change(k, side)).collect();
            Conflict { key: key_text(&g.keys), reason: g.reason, ours: of(Side::Ours), theirs: of(Side::Theirs), chosen: g.chosen(choices) }
        })
        .collect();
    Ok(Merged { document, conflicts, theirs, notices })
}

/// Makes the document. A link to a joint that is gone is removed; this does not delete the item that has the link.
fn build(table: &Table, sides: [&Document; 2], notices: &mut Vec<Noticed>) -> Document {
    let mut doc = Document { parts: vec![], assemblies: vec![], mechanisms: vec![], wires: vec![], notes: vec![], extra: Default::default(), ..sides[0].clone() };
    let mut at = HashMap::new();
    let owner_of: HashMap<Id, Id> = table.items.values().filter_map(|i| if let Item::Instance(owner, i) = i { Some((i.id, *owner)) } else { None }).collect();
    let mut joint_ids = HashSet::new();
    let ordered = || table.order.iter().map(|k| (k, &table.items[k]));
    for (_, item) in ordered() {
        if let Item::Assembly(a) = item {
            at.insert(a.id, doc.assemblies.len());
            doc.assemblies.push(a.clone());
        }
    }
    let own = |doc: &mut Document, id: &Id, change: &mut dyn FnMut(&mut Assembly)| change(Arc::make_mut(&mut doc.assemblies[at[id]]));
    for (key, item) in ordered() {
        match item {
            Item::Name(n) => doc.name = n.clone(),
            Item::Season(s) => doc.season = *s,
            Item::Extra(v) => {
                if let Key::Extra(name) = key {
                    doc.extra.insert(name.clone(), v.clone());
                }
            }
            Item::Part(p) => doc.parts.push(p.clone()),
            Item::Assembly(_) => {}
            Item::Instance(owner, i) => own(&mut doc, owner, &mut |a| a.instances.push(i.clone())),
            Item::Joint(owner, j) if [j.parent, j.child].iter().any(|i| owner_of.get(i) != Some(owner)) => {
                notices.push(Noticed { kind: "joint", name: table.name(key), notice: Notice::LeftOut });
            }
            Item::Joint(owner, j) => {
                let mut j = j.clone();
                if !joint_ids.insert(j.id) {
                    // Each side gave the same joint to another instance
                    j.id = Id::new();
                }
                own(&mut doc, owner, &mut |a| a.joints.push(j.clone()));
            }
            Item::Mechanism(m) => doc.mechanisms.push(m.clone()),
            Item::Wire(w) => doc.wires.push(w.clone()),
            Item::Note(n) => doc.notes.push(n.clone()),
        }
    }
    let joints: HashSet<Id> = doc.assemblies.iter().flat_map(|a| a.joints.iter().map(|j| j.id)).collect();
    // Each side can have its own joint for the same movement of the same item
    let replaced = |id: Id| {
        let old = sides.iter().flat_map(|d| &d.assemblies).find_map(|a| a.joints.iter().find(|j| j.id == id))?;
        let Some(Item::Joint(_, new)) = table.items.get(&Key::Joint(old.child)) else { return None };
        (new.kind == old.kind && joints.contains(&new.id)).then_some(new.id)
    };
    for m in doc.mechanisms.iter_mut().filter(|m| m.joint.is_some_and(|j| !joints.contains(&j))) {
        let m = Arc::make_mut(m);
        m.joint = m.joint.and_then(replaced);
        if m.joint.is_some() {
            continue;
        }
        notices.push(Noticed { kind: "mechanism", name: m.name.clone(), notice: Notice::JointGone });
    }
    for a in doc.assemblies.iter_mut().filter(|a| !a.loops.is_empty()) {
        // A chain without one of its joints is open
        let a = Arc::make_mut(a);
        let known: HashSet<Id> = a.instances.iter().map(|i| i.id).chain(a.joints.iter().map(|j| j.id)).collect();
        let name = a.name.clone();
        a.loops.retain(|l| {
            let whole = [l.parent, l.child].iter().chain(&l.sets).chain(l.at.keys()).all(|id| known.contains(id));
            if !whole {
                notices.push(Noticed { kind: "joint", name: format!("{name}: {}", l.name), notice: Notice::LeftOut });
            }
            whole
        });
    }
    for a in &mut doc.assemblies {
        // A release can take the leader of another joint only when a leader is fixed, and a fixed joint follows nothing
        let moving: HashSet<Id> = a.joints.iter().filter(|j| j.kind != JointKind::Fixed).map(|j| j.id).collect();
        if a.joints.iter().all(|j| j.follows.is_none_or(|f| moving.contains(&f.joint))) {
            continue;
        }
        for j in Arc::make_mut(a).joints.iter_mut().filter(|j| j.follows.is_some_and(|f| !moving.contains(&f.joint))) {
            // The joint keeps the position that it had
            let had = sides.iter().flat_map(|d| &d.assemblies).find_map(|a| Some(a.value(a.joints.iter().find(|x| x.id == j.id && x.follows == j.follows)?, &HashMap::new())));
            let value = had.unwrap_or(j.value);
            j.value = j.limits.map_or(value, |[low, high]| value.clamp(low, high));
            j.follows = None;
            notices.push(Noticed { kind: "joint", name: table.name(&Key::Joint(j.child)), notice: Notice::JointGone });
        }
    }
    doc
}
