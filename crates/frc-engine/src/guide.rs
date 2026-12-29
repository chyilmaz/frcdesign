//! Assembly guide to print: every assembly after the ones that it needs, with its items in the order of the joints.

use crate::materials::material_of;
use crate::scene::Origin;
use crate::sheet::escape;
use crate::{Library, Scene};
use frc_geometry::Body;
use frc_model::{Assembly, Document, Id, JointKind, Source};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// Assemblies in the robot with their number, the inner ones first
pub fn order(document: &Document) -> Vec<(&Assembly, usize)> {
    fn visit<'a>(document: &'a Document, id: Id, times: usize, count: &mut HashMap<Id, usize>, list: &mut Vec<&'a Assembly>) {
        let Some(a) = document.assembly(id) else { return };
        *count.entry(id).or_default() += times;
        for i in &a.instances {
            if let Source::Assembly { id } = i.source {
                visit(document, id, times, count, list);
            }
        }
        if !list.iter().any(|x| x.id == id) {
            list.push(a);
        }
    }
    let (mut count, mut list) = (HashMap::new(), vec![]);
    visit(document, document.root, 1, &mut count, &mut list);
    list.into_iter().map(|a| (a, count[&a.id])).collect()
}

/// One line of the guide: equal items that go on the same item in the same way
pub struct Step {
    pub source: Source,
    pub parent: Option<Id>,
    pub kind: JointKind,
    pub items: Vec<Id>,
}

/// An item comes after the one that carries it
pub fn steps(assembly: &Assembly) -> Vec<Step> {
    let on: HashMap<Id, (Id, JointKind)> = assembly.joints.iter().map(|j| (j.child, (j.parent, j.kind))).collect();
    let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
    for i in assembly.instances.iter().filter(|i| !i.hidden) {
        if let Some((parent, _)) = on.get(&i.id) {
            children.entry(*parent).or_default().push(i.id);
        }
    }
    let mut out: Vec<Step> = vec![];
    let mut put = |id: Id| {
        let Some(i) = assembly.instance(id).filter(|i| !i.hidden) else { return };
        let (parent, kind) = on.get(&id).map_or((None, JointKind::Fixed), |(p, k)| (Some(*p), *k));
        match out.iter_mut().find(|s| s.source == i.source && s.parent == parent && s.kind == kind) {
            Some(s) => s.items.push(id),
            None => out.push(Step { source: i.source.clone(), parent, kind, items: vec![id] }),
        }
    };
    let mut level: Vec<Id> = assembly.instances.iter().map(|i| i.id).filter(|id| !on.contains_key(id)).collect();
    while !level.is_empty() {
        level.iter().for_each(|id| put(*id));
        level = level.iter().flat_map(|id| children.get(id).cloned().unwrap_or_default()).collect();
    }
    out
}

/// `pictures` are PNG files as base64, by assembly
pub fn html(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>], pictures: &HashMap<Id, String>, turkish: bool) -> String {
    let t = |english: &'static str, turkisch: &'static str| if turkish { turkisch } else { english };
    let number = |v: f64| if turkish { format!("{v:.1}").replace('.', ",") } else { format!("{v:.1}") };
    let mut sizes: HashMap<Id, String> = HashMap::new();
    for (shape, body) in scene.shapes.iter().zip(bodies) {
        if let (Origin::Part(id), Some(b)) = (&shape.origin, body) {
            let size: [f64; 3] = std::array::from_fn(|i| b.solid.high[i] - b.solid.low[i]);
            sizes.insert(*id, size.map(number).join(" × ") + " mm");
        }
    }
    let what = |source: &Source| -> (String, String) {
        match source {
            Source::Assembly { id } => (document.assembly(*id).map_or(String::new(), |a| a.name.clone()), t("assembly, see above", "montaj, yukarıya bak").into()),
            Source::Part { id } => {
                let Some(p) = document.part(*id) else { return Default::default() };
                let material = material_of(&p.material).map_or("", |m| m.name);
                let facts = [t("own part", "kendi parçamız"), material, sizes.get(id).map_or("", |s| s)];
                (p.name.clone(), facts.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "))
            }
            Source::Component { key, length } => {
                let c = library.get(key);
                let cut = length.map(|l| format!("{} {} mm", t("cut to", "kesim boyu"), number(l)));
                let facts = [c.map(|c| c.manufacturer.clone()), c.and_then(|c| c.part_number.clone()), cut];
                (c.map_or_else(|| format!("{key} ({})", t("not in the library", "kütüphanede yok")), |c| c.name.clone()), facts.into_iter().flatten().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "))
            }
        }
    };
    let mut out = String::new();
    for (n, (a, times)) in order(document).into_iter().enumerate() {
        let list = steps(a);
        if list.is_empty() {
            continue;
        }
        let title = if a.id == document.root { t("Robot", "Robot").to_owned() } else { escape(&a.name) };
        let many = if times > 1 { format!(" <small>{} {times}×</small>", t("make", "yapılacak:")) } else { String::new() };
        let picture = pictures.get(&a.id).map_or(String::new(), |p| format!("<img alt=\"\" src=\"data:image/png;base64,{p}\">\n"));
        let _ = writeln!(out, "<h2>{}. {title}{many}</h2>\n{picture}<table><thead><tr><th></th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>", n + 1, t("Item", "Öge"), t("Goes on", "Nereye"), t("How", "Nasıl"));
        for s in list {
            let (name, facts) = what(&s.source);
            // The own name helps only if it says more
            let own = a.instance(s.items[0]).map(|i| &i.name).filter(|i| s.items.len() == 1 && **i != name).map_or(String::new(), |i| format!("{}: ", escape(i)));
            let parent = s.parent.and_then(|p| a.instance(p)).map_or(String::new(), |p| escape(&p.name));
            let how = match s.kind {
                _ if s.parent.is_none() => "–",
                JointKind::Fixed => t("fixed", "sabit"),
                JointKind::Revolute => t("turns", "döner"),
                JointKind::Slider => t("slides", "kayar"),
            };
            let _ = writeln!(out, "<tr><td class=\"box\"></td><td><b>{}×</b> {own}{}<br><small>{}</small></td><td>{parent}</td><td>{how}</td></tr>", s.items.len(), escape(&name), escape(&facts));
        }
        out.push_str("</tbody></table>\n");
    }
    let note = t(
        "Work from the top to the bottom. The order comes from the joints of the drawing; an item with “–” is not joined to anything. Check before you drill: the guide does not know which side a tool can reach.",
        "Yukarıdan aşağıya doğru çalış. Sıra, çizimdeki bağlantılardan gelir; “–” olan öge hiçbir şeye bağlı değil. Delmeden önce kontrol et: kılavuz, takımın hangi taraftan ulaşabileceğini bilmez.",
    );
    format!(
        "<!doctype html>\n<html lang=\"{}\"><meta charset=\"utf-8\"><title>{name}</title>\n<style>\n@page {{ margin: 12mm }}\n\
         body {{ font: 10pt system-ui, sans-serif; color: #000; background: #fff; margin: 0 auto; max-width: 186mm }}\nh1 {{ font-size: 16pt; margin: 0 0 2mm }}\n\
         h2 {{ font-size: 12pt; margin: 7mm 0 2mm; break-after: avoid }}\nimg {{ display: block; width: 110mm; margin: 0 auto 2mm; break-inside: avoid; break-after: avoid }}\nsmall {{ color: #555; font-weight: 400 }}\ntable {{ border-collapse: collapse; width: 100% }}\n\
         th, td {{ border: .2mm solid #999; padding: 1mm 2mm; text-align: left; vertical-align: top }}\ntd:nth-child(3) {{ width: 45mm }}\ntd:last-child {{ width: 16mm }}\n.box {{ width: 6mm }}\ntr {{ break-inside: avoid }}\n</style>\n\
         <h1>{name}</h1><p>{note}</p>\n{out}</html>\n",
        if turkish { "tr" } else { "en" },
        name = escape(&document.name),
    )
}
