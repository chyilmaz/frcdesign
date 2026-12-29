//! Cut list and copper of the wires.

use crate::sheet::escape;
use crate::wires::{Length, area};
use frc_model::math::Vec3;
use frc_model::{Document, Id, Wire, WireKind};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// kg/m³, CRC Handbook of Chemistry and Physics
const COPPER: f64 = 8960.0;

/// Colours of the conductors. R624 of 2026 asks for red, white, brown, yellow or black with a stripe for plus and black or
/// blue for minus; yellow and green are CAN high and low (docs.wpilib.org, CAN wiring basics).
pub fn colors(kind: WireKind) -> &'static [&'static str] {
    match kind {
        WireKind::Power => &["red", "black"],
        WireKind::Positive => &["red"],
        WireKind::Negative => &["black"],
        WireKind::Phase => &["red", "black", "white"],
        WireKind::Can => &["yellow", "green"],
        WireKind::Signal => &["cable"],
        WireKind::Network => &["network cable"],
    }
}

/// Of all conductors; unknown without a size, and for finished cables
pub fn copper_kg(w: &Wire, length_mm: f64) -> Option<f64> {
    Some(w.kind.conductors()? as f64 * area(w.awg?) * 1e-6 * length_mm / 1000.0 * COPPER)
}

/// Mass and middle of each wire
pub fn masses(document: &Document, lengths: &[Length], middle: impl Fn(Id) -> Option<Vec3>) -> Vec<(f64, Vec3)> {
    let of: HashMap<Id, &Length> = lengths.iter().map(|l| (l.wire, l)).collect();
    document.wires.iter().filter_map(|w| Some((of.get(&w.id)?.copper_kg?, middle(w.id)?))).collect()
}

struct Row {
    name: String,
    from: String,
    to: String,
    channel: String,
    awg: Option<u8>,
    colors: String,
    length: Option<f64>,
    how: &'static str,
    breaker: Option<f64>,
    copper: Option<f64>,
}

fn rows(document: &Document, lengths: &[Length]) -> Vec<Row> {
    let of: HashMap<Id, &Length> = lengths.iter().map(|l| (l.wire, l)).collect();
    let names: HashMap<Id, &str> = document.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| (i.id, &*i.name))).collect();
    let end = |e: &frc_model::WireEnd| {
        // The use of an assembly says which one it is
        let list = e.path.last().into_iter().chain([&e.instance]).map(|id| names.get(id).copied().unwrap_or("?"));
        let port = if e.port.is_empty() { String::new() } else { format!(" ({})", e.port) };
        list.collect::<Vec<_>>().join(" / ") + &port
    };
    document.wires.iter().map(|w| {
        let l = of.get(&w.id);
        Row {
            name: w.name.clone(), from: end(&w.from), to: end(&w.to), channel: w.channel.map_or(String::new(), |c| c.to_string()), awg: w.awg, colors: colors(w.kind).join(" + "),
            length: l.map(|l| l.length_mm), how: l.map_or("unknown", |l| l.how()), breaker: w.breaker_a, copper: l.and_then(|l| l.copper_kg),
        }
    }).collect()
}

/// How much of each wire to buy, in metres of one conductor or cable: size, colour, length, pieces
fn spools(document: &Document, lengths: &[Length]) -> Vec<(Option<u8>, &'static str, f64, usize)> {
    let of: HashMap<Id, f64> = lengths.iter().map(|l| (l.wire, l.length_mm)).collect();
    let mut sum: BTreeMap<(Option<u8>, &'static str), (f64, usize)> = BTreeMap::new();
    for w in &document.wires {
        let Some(l) = of.get(&w.id) else { continue };
        for c in colors(w.kind) {
            let s = sum.entry((w.awg, c)).or_default();
            (s.0, s.1) = (s.0 + l / 1000.0, s.1 + 1);
        }
    }
    sum.into_iter().map(|((awg, c), (l, n))| (awg, c, l, n)).collect()
}

pub fn csv(document: &Document, lengths: &[Length]) -> String {
    let cell = crate::bom::cell;
    let number = |v: Option<f64>, d: usize| v.map_or(String::new(), |v| format!("{v:.d$}"));
    let mut out = String::from("Name,From,To,Channel,AWG,Conductors,Length mm,Length from,Breaker A,Copper g\r\n");
    for r in rows(document, lengths) {
        let awg = r.awg.map_or(String::new(), |a| a.to_string());
        let row = [cell(&r.name), cell(&r.from), cell(&r.to), r.channel, awg, cell(&r.colors), number(r.length, 0), cell(r.how), number(r.breaker, 0), number(r.copper.map(|c| c * 1e3), 1)];
        out.push_str(&(row.join(",") + "\r\n"));
    }
    out.push_str("\r\nTotal for,AWG,Pieces,Length m\r\n");
    for (awg, color, length, n) in spools(document, lengths) {
        let _ = write!(out, "{},{},{n},{length:.1}\r\n", cell(color), awg.map_or(String::new(), |a| a.to_string()));
    }
    out
}

/// Part of the build guide
pub fn html(document: &Document, lengths: &[Length], turkish: bool) -> String {
    let t = |en: &'static str, tr: &'static str| if turkish { tr } else { en };
    if document.wires.is_empty() {
        return String::new();
    }
    let color = |c: &str| if !turkish { c.to_owned() } else {
        c.split(" + ").map(|c| match c { "red" => "kırmızı", "black" => "siyah", "white" => "beyaz", "yellow" => "sarı", "green" => "yeşil", "cable" => "kablo", _ => "ağ kablosu" }).collect::<Vec<_>>().join(" + ")
    };
    let how = |h: &str| match h { "measured" => t("measured", "ölçüldü"), "route" => "", "estimate" => t("estimate", "tahmin"), _ => t("unknown", "bilinmiyor") }.to_owned();
    let awg = |a: Option<u8>| a.map_or(String::new(), |a| format!("{a} AWG "));
    let mut out = format!("<h2>{}</h2>\n<table><thead><tr><th></th><th>{}</th><th>{}</th><th>mm</th></tr></thead><tbody>\n", t("Wires to cut", "Kesilecek kablolar"), t("Wire", "Kablo"), t("From – to", "Nereden – nereye"));
    for r in rows(document, lengths) {
        let channel = if r.channel.is_empty() { String::new() } else { format!(", {} {}", t("channel", "kanal"), r.channel) };
        let breaker = r.breaker.map_or(String::new(), |b| format!(", {b} A"));
        let _ = writeln!(
            out, "<tr><td class=\"box\"></td><td>{}<br><small>{}{}{channel}{breaker}</small></td><td>{} – {}</td><td><b>{}</b> <small>{}</small></td></tr>",
            escape(&r.name), awg(r.awg), color(&r.colors), escape(&r.from), escape(&r.to), r.length.map_or("?".into(), |l| format!("{l:.0}")), how(r.how),
        );
    }
    let total: Vec<String> = spools(document, lengths).into_iter().map(|(a, c, l, _)| format!("{}{} {l:.1} m", awg(a), color(c))).collect();
    let _ = writeln!(out, "</tbody></table>\n<p><small>{}: {}.</small></p>", t("In total", "Toplam"), total.join(", "));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copper_of_one_metre() {
        let wire = |kind, awg| Wire { id: Id::new(), name: "W".into(), kind, from: Default::default(), to: Default::default(), channel: None, auto: false, awg, breaker_a: None, length_mm: None, extra: Default::default() };
        // 12 AWG has 3.31 mm², so 29.6 g for each metre (tables of round copper wire)
        let g = copper_kg(&wire(WireKind::Positive, Some(12)), 1000.0).unwrap() * 1e3;
        assert!((g - 29.6).abs() < 0.2, "{g}");
        assert!((copper_kg(&wire(WireKind::Power, Some(12)), 500.0).unwrap() * 1e3 - g).abs() < 1e-9);
        assert_eq!(copper_kg(&wire(WireKind::Network, None), 1000.0), None);
    }
}
