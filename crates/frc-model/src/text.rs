//! Outlines of a line of text. The font is Barlow SemiBold (SIL Open Font License 1.1, see `data/fonts`); its curves are
//! kept as they are, so the letters are exact.

use crate::sketch::{Region, Segment, nest};
use crate::{Error, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Font {
    /// Height of the letter H
    capital: f64,
    /// Advance and outlines. The first entry of an outline is its start; the others are `x y` or `cx cy x y`.
    glyphs: HashMap<char, (f64, Vec<Vec<Vec<f64>>>)>,
}

static FONT: LazyLock<Font> = LazyLock::new(|| serde_json::from_str(include_str!("../../../data/fonts/barlow-semibold.json")).expect("tested by `the_font_is_usable`"));

/// Longest text of one step
pub const LONGEST: usize = 60;

/// Width of a text whose capital letters are `height` high
pub fn width(text: &str, height: f64) -> f64 {
    text.chars().filter_map(|c| FONT.glyphs.get(&c)).map(|g| g.0).sum::<f64>() * height / FONT.capital
}

pub fn check(text: &str) -> Result<()> {
    let bad = |t: String| Err(Error::Validation(t));
    if text.trim().is_empty() {
        return bad("write a text".into());
    }
    if text.chars().count() > LONGEST {
        return bad(format!("a text can have at most {LONGEST} characters"));
    }
    match text.chars().find(|c| !FONT.glyphs.contains_key(c)) {
        Some(c) => bad(format!("the font has no character {c:?}")),
        None => Ok(()),
    }
}

/// The text with the middle of its capital letters at the origin. The text must be checked.
pub fn regions(text: &str, height: f64) -> Vec<Region> {
    let k = height / FONT.capital;
    let mut left = -width(text, height) / 2.0;
    let mut out = vec![];
    for g in text.chars().filter_map(|c| FONT.glyphs.get(&c)) {
        let place = |x: f64, y: f64| [left + x * k, y * k - height / 2.0];
        let loops: Vec<Vec<Segment>> = g.1.iter().map(|outline| {
            let mut from = place(outline[0][0], outline[0][1]);
            let start = from;
            let mut line = vec![];
            for p in &outline[1..] {
                if let [cx, cy, x, y] = p[..] {
                    // The same curve with two control points
                    let (c, to) = (place(cx, cy), place(x, y));
                    let near = |p: [f64; 2]| std::array::from_fn(|i| p[i] + (c[i] - p[i]) * 2.0 / 3.0);
                    line.push(Segment::Bezier { from, c1: near(from), c2: near(to), to });
                    from = to;
                } else {
                    let to = place(p[0], p[1]);
                    line.push(Segment::Line { from, to });
                    from = to;
                }
            }
            if (from[0] - start[0]).hypot(from[1] - start[1]) > 1e-9 {
                line.push(Segment::Line { from, to: start });
            }
            line
        }).collect();
        out.extend(nest(loops).unwrap_or_default());
        left += g.0 * k;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::{area, flatten};

    #[test]
    fn the_font_is_usable() {
        for c in FONT.glyphs.keys().filter(|c| !c.is_whitespace()) {
            let r = regions(&c.to_string(), 10.0);
            assert!(!r.is_empty(), "{c}");
            for r in &r {
                assert!(area(&flatten(&r.outer)).abs() > 0.05, "{c}");
            }
        }
    }

    #[test]
    fn letters_have_their_height_holes_and_places() {
        let r = regions("HOB", 20.0);
        assert_eq!(r.iter().map(|r| r.holes.len()).collect::<Vec<_>>(), [0, 1, 2]);
        let h = flatten(&r[0].outer);
        let range = |i: usize| h.iter().map(|p| p[i]).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        assert!((range(1).0 + 10.0).abs() < 1e-6 && (range(1).1 - 10.0).abs() < 1e-6, "{:?}", range(1));
        assert!(range(0).0 > -width("HOB", 20.0) / 2.0);
        // A cedilla is one outline with its letter; a dot is another one
        assert_eq!((regions("Ş", 10.0).len(), regions("ğ", 10.0).len(), regions("İ", 10.0).len()), (1, 2, 2));
    }

    #[test]
    fn a_text_without_letters_is_refused() {
        assert!(check("8042 FENRİR").is_ok());
        assert!(check("  ").is_err() && check("日本").is_err() && check(&"x".repeat(61)).is_err());
    }
}
