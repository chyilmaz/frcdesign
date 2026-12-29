//! Drawing of a part: three views in the third angle and a picture, with hidden lines. The numbers are ordinates: every
//! straight edge and every hole centre has its distance from the low corner of its view.

use crate::holes::{Rim, rims};
use crate::sheet::{Info, escape, facts};
use frc_geometry::Body;
use frc_geometry::protocol::{Curve, View};
use frc_model::math::{Vec3, cross, dot};
use std::fmt::Write;

/// Direction to the viewer, and the direction to the right: front, top, right side, corner
pub const VIEWS: [(Vec3, Vec3); 4] =
    [([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]), ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), ([1.0, -1.0, 1.0], [1.0, 1.0, 0.0])];

/// A4 and Letter across, without the margin and the room of the title
const PAGE: [f64; 2] = [254.0, 158.0];
/// Room for the numbers at the left of a view and under it
const SIDE: f64 = 17.0;
/// Between two numbers, on the paper
const STEP: f64 = 3.3;
const SCALES: [f64; 12] = [0.2, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 20.0];

fn known(list: &mut Vec<f64>, v: f64) {
    if !list.iter().any(|x| (x - v).abs() < 0.005) {
        list.push(v);
    }
}

/// Places of the numbers: as near as possible to `at`, but not over each other. Both lists go up.
fn spread(at: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = vec![];
    // Groups that touch move together to the middle of their members
    let mut groups: Vec<(f64, usize)> = vec![];
    for v in at {
        let mut group = (*v, 1);
        while let Some((middle, n)) = groups.last().copied() {
            let reach = (n + group.1) as f64 / 2.0 * STEP;
            if group.0 - middle >= reach {
                break;
            }
            groups.pop();
            // The group keeps the sum of the wishes of its members
            let total = (middle * n as f64 + group.0 * group.1 as f64) / (n + group.1) as f64;
            group = (total, n + group.1);
        }
        groups.push(group);
    }
    for (middle, n) in groups {
        out.extend((0..n).map(|i| middle + (i as f64 - (n - 1) as f64 / 2.0) * STEP));
    }
    out
}

struct Plan {
    low: [f64; 2],
    high: [f64; 2],
    /// Distances from the low corner, without the ones that have no room
    marks: [Vec<f64>; 2],
    /// Centre, diameter and number of the holes that look at the viewer
    holes: Vec<([f64; 2], f64, usize)>,
}

fn plan(body: &Body, view: &View, (to, x): (Vec3, Vec3)) -> Plan {
    let y = cross(to, x);
    let flat = |p: Vec3| [dot(p, x), dot(p, y)];
    let corners: Vec<[f64; 2]> = (0..8).map(|n| flat(std::array::from_fn(|i| if n >> i & 1 == 0 { body.solid.low[i] } else { body.solid.high[i] }))).collect();
    let end = |i: usize, f: fn(f64, f64) -> f64| corners.iter().map(|c| c[i]).reduce(f).unwrap_or(0.0);
    let (low, high) = ([end(0, f64::min), end(1, f64::min)], [end(0, f64::max), end(1, f64::max)]);
    let mut marks = [vec![], vec![]];
    for (i, m) in marks.iter_mut().enumerate() {
        known(m, 0.0);
        known(m, high[i] - low[i]);
    }
    let mut holes: Vec<([f64; 2], f64, usize)> = vec![];
    let mut centres: Vec<([f64; 2], f64)> = vec![];
    // Only full circles; a round corner is not a hole
    for Rim { center, out, radius, .. } in rims(&body.solid) {
        if dot(out, to).abs() < 0.9999 {
            continue;
        }
        let c = flat(center);
        // The other end of a hole is the same circle
        if centres.iter().any(|(o, r)| (o[0] - c[0]).hypot(o[1] - c[1]) < 0.005 && (r - radius).abs() < 0.005) {
            continue;
        }
        centres.push((c, radius));
        (0..2).for_each(|i| known(&mut marks[i], c[i] - low[i]));
        match holes.iter_mut().find(|h| (h.1 - 2.0 * radius).abs() < 0.005) {
            Some(h) => h.2 += 1,
            None => holes.push((c, 2.0 * radius, 1)),
        }
    }
    for e in body.solid.edges.iter().filter(|e| e.curve == Curve::Line) {
        let (a, b) = (flat(e.start), flat(e.end));
        // A hidden edge gets its numbers in the view that shows it
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let shown = view.lines.iter().filter(|l| !l.hidden).flat_map(|l| l.points.windows(2)).any(|w| {
            let (d, v) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [middle[0] - w[0][0], middle[1] - w[0][1]]);
            let t = ((v[0] * d[0] + v[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
            (v[0] - t * d[0]).hypot(v[1] - t * d[1]) < 0.005
        });
        if !shown {
            continue;
        }
        for i in 0..2 {
            // Only an edge along the other direction has one distance
            if (a[i] - b[i]).abs() < 0.005 && (a[1 - i] - b[1 - i]).abs() > 0.005 {
                known(&mut marks[i], a[i] - low[i]);
            }
        }
    }
    marks.iter_mut().for_each(|m| m.sort_by(f64::total_cmp));
    Plan { low, high, marks, holes }
}

/// `views` are the ones of [`VIEWS`]
pub fn html(body: &Body, views: &[View], info: &Info) -> Result<String, String> {
    let [front, top, right, corner] = views else { return Err("the drawing needs four views".into()) };
    let t = |en: &'static str, tr: &'static str| if info.turkish { tr } else { en };
    let mm = |v: f64| {
        let text = format!("{v:.2}");
        let text = text.trim_end_matches('0').trim_end_matches('.');
        if info.turkish { text.replace('.', ",") } else { text.to_owned() }
    };
    let plans: Vec<Plan> = VIEWS[..3].iter().zip(views).map(|(v, view)| plan(body, view, *v)).collect();
    let size = |i: usize| -> [f64; 2] { std::array::from_fn(|k| plans[i].high[k] - plans[i].low[k]) };
    let ([w, h], [_, d]) = (size(0), size(1));
    let gap = SIDE + 9.0;
    let fits = |s: f64| (w + d) / s + 2.0 * gap <= PAGE[0] && (h + d) / s + 2.0 * gap + 4.0 <= PAGE[1];
    let scale = SCALES.into_iter().find(|s| fits(*s)).unwrap_or_else(|| ((w + d) / (PAGE[0] - 2.0 * gap)).max((h + d) / (PAGE[1] - 2.0 * gap - 4.0)).ceil());
    let paper = |v: f64| v / scale;
    // Left and upper end of each view
    let upper = 10.0;
    let places = [[SIDE, upper + paper(d) + gap], [SIDE, upper], [SIDE + paper(w) + gap, upper + paper(d) + gap]];
    let mut out = String::new();
    let mut omitted = false;
    let lines = |out: &mut String, view: &View, at: [f64; 2], low: f64, high: f64, scale: f64, hidden: bool| {
        for line in view.lines.iter().filter(|l| l.hidden == hidden) {
            let class = if hidden { "hidden" } else { "part" };
            let points: Vec<String> = line.points.iter().map(|p| format!("{:.3} {:.3}", at[0] + (p[0] - low) / scale, at[1] + (high - p[1]) / scale)).collect();
            let _ = writeln!(out, "<path class=\"{class}\" d=\"M{}\"/>", points.join("L"));
        }
    };
    for (((p, view), at), name) in plans.iter().zip([front, top, right]).zip(places).zip([t("Front", "Ön"), t("Top", "Üst"), t("Right", "Sağ")]) {
        for hidden in [true, false] {
            lines(&mut out, view, at, p.low[0], p.high[1], scale, hidden);
        }
        let (width, height) = (paper(p.high[0] - p.low[0]), paper(p.high[1] - p.low[1]));
        let base = at[1] + height;
        for (i, all) in p.marks.iter().enumerate() {
            // Without room only the first and the last number stay, and those between them as far as they fit
            let room = ((if i == 0 { width } else { height } + 10.0) / STEP) as usize + 1;
            let shown: Vec<f64> = if all.len() <= room.max(2) {
                all.clone()
            } else {
                omitted = true;
                let last = all.len() - 1;
                (0..room.max(2)).map(|k| all[k * last / (room.max(2) - 1)]).collect()
            };
            let wish: Vec<f64> = shown.iter().map(|v| paper(*v)).collect();
            for (v, (mark, text)) in shown.iter().zip(wish.iter().zip(spread(&wish))) {
                let _ = if i == 0 {
                    let (x, tx) = (at[0] + mark, at[0] + text);
                    writeln!(
                        out,
                        "<path class=\"thin\" d=\"M{x:.3} {:.3}V{:.3}L{tx:.3} {:.3}V{:.3}\"/><text class=\"end\" transform=\"translate({:.3} {:.3}) rotate(-90)\">{}</text>",
                        base + 0.8, base + 2.5, base + 5.0, base + 6.0, tx + 0.9, base + 6.5, mm(*v)
                    )
                } else {
                    let (y, ty) = (base - mark, base - text);
                    writeln!(
                        out,
                        "<path class=\"thin\" d=\"M{:.3} {y:.3}H{:.3}L{:.3} {ty:.3}H{:.3}\"/><text class=\"end\" x=\"{:.3}\" y=\"{:.3}\">{}</text>",
                        at[0] - 0.8, at[0] - 2.5, at[0] - 5.0, at[0] - 6.0, at[0] - 6.5, ty + 0.9, mm(*v)
                    )
                };
            }
        }
        for (k, (c, diameter, n)) in p.holes.iter().enumerate() {
            // From the edge of the circle up and to the right, each a little higher than the one before
            let r = paper(diameter / 2.0) * std::f64::consts::FRAC_1_SQRT_2;
            let (x, y) = (at[0] + paper(c[0] - p.low[0]) + r, at[1] + paper(p.high[1] - c[1]) - r);
            let away = 3.0 + 2.5 * (k % 3) as f64;
            let count = if *n > 1 { format!("{n}× ") } else { String::new() };
            let _ = writeln!(out, "<path class=\"thin\" d=\"M{x:.3} {y:.3}l{away:.3} -{away:.3}h2\"/><text class=\"note\" x=\"{:.3}\" y=\"{:.3}\">{count}Ø{}</text>", x + away + 2.4, y - away + 1.0, mm(*diameter));
        }
        let _ = writeln!(out, "<text class=\"name\" x=\"{:.3}\" y=\"{:.3}\">{name}</text>", at[0], at[1] - 1.8);
    }
    // The picture gets the free corner
    let points = || corner.lines.iter().filter(|l| !l.hidden).flat_map(|l| &l.points);
    let end = |i: usize, f: fn(f64, f64) -> f64| points().map(|p| p[i]).reduce(f).unwrap_or(0.0);
    let (low, high) = ([end(0, f64::min), end(1, f64::min)], [end(0, f64::max), end(1, f64::max)]);
    let free = [PAGE[0] - places[2][0], (paper(d) + 8.0).max(30.0)];
    let small = ((high[0] - low[0]) / free[0].min(90.0)).max((high[1] - low[1]) / free[1]).max(1e-9);
    lines(&mut out, corner, [places[2][0], 2.0], low[0], high[1], small, false);

    let height = places[0][1] + paper(h) + SIDE + 2.0;
    let mut facts = facts(info, [w, d, h].map(|v| format!("{v:.2}")).join(" × "));
    let ratio = if scale < 1.0 { format!("{}:1", 1.0 / scale) } else { format!("1:{scale}") };
    let _ = write!(facts, "<div><dt>{}</dt><dd>{ratio}</dd></div>", t("Scale", "Ölçek"));
    let warning = if omitted { format!(" <b>{}</b>", t("Attention: some numbers have no room and are left out.", "Dikkat: bazı sayılara yer yok, yazılmadı.")) } else { String::new() };
    Ok(format!(
        "<!doctype html>\n<html lang=\"{lang}\"><meta charset=\"utf-8\"><title>{name}</title>\n<style>\n\
         @page {{ size: landscape; margin: 12mm }}\nbody {{ font: 10pt system-ui, sans-serif; color: #000; background: #fff; margin: 0 auto; max-width: 254mm }}\n\
         h1 {{ font-size: 13pt; margin: 0 0 1mm }}\ndl {{ display: flex; flex-wrap: wrap; gap: 1mm 8mm; margin: 0 }}\ndt {{ font-size: 7pt; color: #555 }}\ndd {{ margin: 0 }}\np {{ font-size: 8pt; margin: 1mm 0 }}\n\
         svg {{ display: block; max-width: none }}\nsvg path {{ fill: none; stroke: #000; stroke-width: .3; stroke-linecap: round; stroke-linejoin: round }}\nsvg .hidden {{ stroke-width: .15; stroke-dasharray: 1.4 .9 }}\n\
         svg .thin {{ stroke-width: .1; stroke: #555 }}\nsvg text {{ font-size: 2.6px }}\nsvg .end {{ text-anchor: end }}\nsvg .note {{ paint-order: stroke; stroke: #fff; stroke-width: .8px }}\nsvg .name {{ font-size: 2.4px; fill: #555 }}\n</style>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.1}mm\" height=\"{height:.1}mm\" viewBox=\"0 0 {w:.1} {height:.1}\">\n{out}</svg>\n<h1>{name}</h1><dl>{facts}</dl>\n<p>{note}{warning}</p>\n</html>\n",
        lang = if info.turkish { "tr" } else { "en" },
        name = escape(info.name),
        w = PAGE[0],
        note = t(
            "All numbers are millimetres from the low left corner of the view. Third-angle views; thin broken lines are hidden. Slanted edges and round corners have no number. Print at 100 %.",
            "Bütün sayılar, görünüşün sol alt köşesinden milimetredir. Üçüncü açı görünüşleri; ince kesik çizgiler görünmeyen kenarlardır. Eğik kenarların ve yuvarlak köşelerin ölçüsü yazılmaz. %100 ölçekte yazdır."
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_do_not_cover_each_other() {
        let at = [0.0, 1.0, 1.5, 20.0, 40.0, 41.0];
        let out = spread(&at);
        assert!(out.windows(2).all(|w| w[1] - w[0] > STEP - 1e-9), "{out:?}");
        assert_eq!(out[3], 20.0);
        // A group stays in the middle of its places
        assert!((out[4] + out[5] - 81.0).abs() < 1e-9 && (out[0] + out[1] + out[2] - 2.5).abs() < 1e-9);
    }
}
