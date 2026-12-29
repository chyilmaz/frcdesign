//! Drill sheet: one page for the workshop with the outline of a flat side, its size and the place of every hole. It is an
//! HTML file, which every browser prints in the right size.

use crate::holes::{Rim, rims};
use frc_geometry::Body;
use frc_geometry::files::{Line, drawing, shapes};
use frc_geometry::protocol::Surface;
use frc_model::math::{Vec3, dot, sub};
use std::fmt::Write;

/// What the page says about the part
pub struct Info<'a> {
    pub name: &'a str,
    pub project: &'a str,
    pub material: &'a str,
    pub count: usize,
    pub mass_kg: Option<f64>,
    pub turkish: bool,
}

/// Width of the line of 50 mm with its text
const RULER: f64 = 130.0;
/// Space for the drawing on A4 and on Letter
const PAGE: [f64; 2] = [170.0, 150.0];
const SCALES: [f64; 7] = [1.0, 2.0, 3.0, 4.0, 5.0, 8.0, 10.0];

struct Hole {
    at: [f64; 2],
    diameter: f64,
    /// `None` goes through
    depth: Option<f64>,
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Head of a page about one part; `size` in millimetres
pub(crate) fn facts(info: &Info, size: String) -> String {
    let t = |en: &'static str, tr: &'static str| if info.turkish { tr } else { en };
    let number = |text: String| if info.turkish { text.replace('.', ",") } else { text };
    let all = [
        (t("Project", "Proje"), escape(info.project)),
        (t("Count", "Adet"), info.count.to_string()),
        (t("Material", "Malzeme"), escape(info.material)),
        (t("Size", "Ölçü"), number(format!("{size} mm"))),
        (t("Mass", "Kütle"), info.mass_kg.map_or("?".into(), |m| number(format!("{m:.3} kg")))),
    ];
    all.iter().map(|(k, v)| format!("<div><dt>{k}</dt><dd>{v}</dd></div>")).collect()
}

/// A, B, ... Z, AA
fn letters(n: usize) -> String {
    let last = char::from(b'A' + (n % 26) as u8);
    if n < 26 { last.into() } else { format!("{}{last}", letters(n / 26 - 1)) }
}

/// The large flat side with the most hole ends, because a hole that is not through is only on one side
fn best_side(body: &Body, ends: &[Rim]) -> Option<usize> {
    let sides: Vec<(usize, f64, Vec3, Vec3)> = body
        .solid
        .faces
        .iter()
        .enumerate()
        .filter_map(|(i, f)| if let Surface::Plane { center, normal, .. } = f.surface { Some((i, f.area, center, normal)) } else { None })
        .collect();
    let largest = sides.iter().map(|s| s.1).fold(0.0, f64::max);
    let count = |s: &(usize, f64, Vec3, Vec3)| ends.iter().filter(|r| dot(r.out, s.3) > 0.9999 && dot(sub(r.center, s.2), s.3).abs() < 1e-3).count();
    let up = |s: &(usize, f64, Vec3, Vec3)| s.3[2] + 0.1 * s.3[1] + 0.01 * s.3[0];
    sides.iter().filter(|s| s.1 > 0.5 * largest).max_by(|a, b| count(a).cmp(&count(b)).then(up(a).total_cmp(&up(b)))).map(|s| s.0)
}

/// `face` is the side to show; `None` takes the best one
pub fn html(body: &Body, face: Option<usize>, info: &Info) -> Result<String, String> {
    let ends = rims(&body.solid);
    let (frame, lines) = drawing(body, face.or_else(|| best_side(body, &ends)))?;
    let (outline, low, high) = shapes(&lines);
    let t = |en: &'static str, tr: &'static str| if info.turkish { tr } else { en };
    let mm = |v: f64| {
        let text = format!("{v:.2}");
        if info.turkish { text.replace('.', ",") } else { text }
    };
    // Extent of the part along the normal of this side
    let corners = (0..8).map(|n| dot(std::array::from_fn(|i| if n >> i & 1 == 0 { body.solid.low[i] } else { body.solid.high[i] }), frame.z));
    let square = frame.z.iter().filter(|v| v.abs() > 1e-6).count() == 1;
    let thickness = square.then(|| corners.clone().fold(f64::MIN, f64::max) - corners.fold(f64::MAX, f64::min));

    let mut holes: Vec<Hole> = lines
        .iter()
        .filter_map(|l| {
            let Line::Circle { center, radius } = *l else { return None };
            let rim = ends.iter().find(|r| {
                let v = sub(r.center, frame.origin);
                dot(r.out, frame.z) > 0.9999 && dot(v, frame.z).abs() < 1e-3 && (dot(v, frame.x) - center[0]).hypot(dot(v, frame.y()) - center[1]) < 1e-3 && (r.radius - radius).abs() < 1e-3
            })?;
            let through = thickness.is_some_and(|t| rim.depth > t - 0.01);
            Some(Hole { at: [center[0] - low[0], center[1] - low[1]], diameter: 2.0 * radius, depth: (!through).then_some(rim.depth) })
        })
        .collect();
    // One letter for each size, then from left to right
    let kind = |h: &Hole| ((h.diameter * 100.0).round() as i64, h.depth.map(|d| (d * 100.0).round() as i64));
    holes.sort_by(|a, b| kind(a).cmp(&kind(b)).then((a.at[0] * 100.0).round().total_cmp(&(b.at[0] * 100.0).round())).then(a.at[1].total_cmp(&b.at[1])));
    let mut names: Vec<String> = vec![];
    let (mut group, mut number) = (0, 0);
    for (i, h) in holes.iter().enumerate() {
        if i > 0 && kind(h) != kind(&holes[i - 1]) {
            (group, number) = (group + 1, 0);
        }
        number += 1;
        names.push(format!("{}{number}", letters(group)));
    }

    let (w, h) = (high[0] - low[0], high[1] - low[1]);
    let scale = SCALES.into_iter().find(|s| w / s <= PAGE[0] && h / s <= PAGE[1]).unwrap_or_else(|| (w / PAGE[0]).max(h / PAGE[1]).ceil());
    // Room for the dimensions, on the paper in millimetres
    let (left, top, under, right) = (14.0, 5.0, 26.0, 8.0);
    let (x, y) = (|v: f64| left + v / scale, |v: f64| top + (h - v) / scale);
    let mut marks = String::new();
    for (hole, name) in holes.iter().zip(&names) {
        let r = hole.diameter / 2.0 / scale;
        let (cx, cy) = (x(hole.at[0]), y(hole.at[1]));
        let _ = write!(marks, "<path class=\"thin\" d=\"M{:.3} {cy:.3}H{:.3}M{cx:.3} {:.3}V{:.3}\"/>", cx - r - 1.0, cx + r + 1.0, cy - r - 1.0, cy + r + 1.0);
        let _ = writeln!(marks, "<text x=\"{:.3}\" y=\"{:.3}\">{name}</text>", cx + r * 0.72 + 0.6, cy - r * 0.72 - 0.6);
    }
    let base = y(0.0);
    let _ = write!(
        marks,
        "<path class=\"thin\" d=\"M{0:.3} {1:.3}V{2:.3}M{3:.3} {1:.3}V{2:.3}M{0:.3} {4:.3}H{3:.3}\"/><text class=\"mid\" x=\"{5:.3}\" y=\"{6:.3}\">{7}</text>\
         <path class=\"thin\" d=\"M{8:.3} {9:.3}H2M{8:.3} {1:.3}H2M4 {9:.3}V{1:.3}\"/><text class=\"mid\" transform=\"translate(3 {10:.3}) rotate(-90)\">{11}</text>\
         <circle class=\"zero\" cx=\"{0:.3}\" cy=\"{1:.3}\" r=\"0.8\"/><text x=\"{12:.3}\" y=\"{13:.3}\">0</text>\
         <path d=\"M{0:.3} {14:.3}v2h50v-2\"/><text x=\"{15:.3}\" y=\"{16:.3}\">{17}</text>",
        left, base, base + 9.0, x(w), base + 7.0, x(w / 2.0), base + 6.2, mm(w), left - 1.0, y(h), y(h / 2.0), mm(h), left - 4.0, base + 4.0,
        base + 14.0, left + 52.0, base + 16.0, t("50 mm on paper. Measure it after printing.", "Kâğıtta 50 mm. Yazdırınca ölç."),
    );

    let mut rows = String::new();
    for (hole, name) in holes.iter().zip(&names) {
        let depth = hole.depth.map_or(t("through", "boydan boya").to_owned(), mm);
        let _ = writeln!(rows, "<tr><td>{name}</td><td>{}</td><td>{}</td><td>{}</td><td>{depth}</td><td></td></tr>", mm(hole.at[0]), mm(hole.at[1]), mm(hole.diameter));
    }
    let table = if holes.is_empty() {
        format!("<p>{}</p>", t("This side has no round holes.", "Bu yüzde yuvarlak delik yok."))
    } else {
        format!(
            "<table><thead><tr><th>{}</th><th>X</th><th>Y</th><th>Ø</th><th>{}</th><th>{}</th></tr></thead><tbody>\n{rows}</tbody></table>",
            t("Hole", "Delik"), t("Depth", "Derinlik"), t("Done", "Yapıldı")
        )
    };
    // Every hole has two ends; the other end of a hole in the list is not another hole
    let hidden = ends.len() / 2 - holes.len().min(ends.len() / 2);
    let warning = match hidden {
        0 => String::new(),
        n if info.turkish => format!("<p><b>Dikkat: {n} delik bu listede yok; başka bir yüzde ya da başka bir deliğin içinde.</b></p>"),
        n => format!("<p><b>Attention: {n} holes are not in this list; they are on another side or inside another hole.</b></p>"),
    };
    let size = format!("{} × {}{}", mm(w), mm(h), thickness.map(|v| format!(" × {}", mm(v))).unwrap_or_default());
    let mut facts = facts(info, size);
    let _ = write!(facts, "<div><dt>{}</dt><dd>1:{scale}</dd></div>", t("Scale", "Ölçek"));
    let (width, height) = (left + (w / scale + right).max(RULER), top + h / scale + under);
    Ok(format!(
        "<!doctype html>\n<html lang=\"{lang}\"><meta charset=\"utf-8\"><title>{name}</title>\n<style>\n\
         @page {{ margin: 12mm }}\nbody {{ font: 10pt system-ui, sans-serif; color: #000; background: #fff; margin: 0 auto; max-width: 186mm }}\n\
         h1 {{ font-size: 16pt; margin: 0 0 3mm }}\ndl {{ display: flex; flex-wrap: wrap; gap: 1mm 8mm; margin: 0 0 4mm }}\ndt {{ font-size: 8pt; color: #555 }}\ndd {{ margin: 0 }}\n\
         svg {{ display: block; max-width: none }}\nsvg path, svg circle {{ fill: none; stroke: #000; stroke-width: .25 }}\nsvg .part * {{ vector-effect: non-scaling-stroke; stroke-width: 1px }}\n\
         svg .thin {{ stroke-width: .12; stroke: #555 }}\nsvg .zero {{ fill: #000 }}\nsvg text {{ font-size: 3px }}\nsvg .mid {{ text-anchor: middle }}\n\
         table {{ border-collapse: collapse; margin-top: 4mm; font-variant-numeric: tabular-nums }}\nth, td {{ border: .2mm solid #999; padding: .8mm 4mm; text-align: right }}\n\
         th:first-child, td:first-child {{ text-align: left }}\ntr {{ break-inside: avoid }}\np {{ font-size: 9pt }}\n</style>\n\
         <h1>{name}</h1><dl>{facts}</dl>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.3}mm\" height=\"{height:.3}mm\" viewBox=\"0 0 {width:.3} {height:.3}\">\n\
         <g class=\"part\" fill=\"none\" transform=\"translate({dx:.4} {dy:.4}) scale({k:.6})\">\n{outline}</g>\n{marks}\n</svg>\n<p>{note}</p>{warning}\n{table}\n</html>\n",
        lang = if info.turkish { "tr" } else { "en" },
        name = escape(info.name),
        dx = left - low[0] / scale,
        dy = top + high[1] / scale,
        k = 1.0 / scale,
        note = t(
            "All numbers are millimetres. X and Y start at the point 0, the low left corner. Print at 100 %.",
            "Bütün sayılar milimetredir. X ve Y, sol alt köşedeki 0 noktasından başlar. %100 ölçekte yazdır."
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_go_on_after_z() {
        assert_eq!([0, 25, 26, 27, 52].map(letters), ["A", "Z", "AA", "AB", "BA"]);
        assert_eq!(escape("<a & \"b\">"), "&lt;a &amp; &quot;b&quot;&gt;");
    }
}
