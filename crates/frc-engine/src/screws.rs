//! Screws and nuts of the library for holes that continue each other.

use crate::Library;
use crate::holes::Stack;
use crate::library::Component;

/// A hole for a screw is at most this much wider than the thread
const LOOSE: f64 = 1.0;
/// A longer screw stands out too far
const LONGEST_REST: f64 = 16.0;

#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    pub screw: &'a Component,
    pub nut: &'a Component,
}

/// The largest thread that goes through, and of it the shortest screw that fills the nut
pub fn choose<'a>(library: &'a Library, stack: &Stack) -> Result<Choice<'a>, String> {
    let of = |key: &'static str| library.all().filter(move |c| c.category == "fastener" && c.shape.is_some() && c.number(key).is_some());
    let thread = |c: &Component| c.number("threadDiameterMm").zip(c.number("threadsPerInch"));
    let mut best: Option<(f64, f64, Choice)> = None;
    let mut fits = false;
    for screw in of("lengthMm") {
        let (Some((d, per_inch)), Some(length)) = (thread(screw), screw.number("lengthMm")) else { continue };
        if !(d - 0.05..=d + LOOSE).contains(&stack.diameter) {
            continue;
        }
        fits = true;
        // A thin nut holds less, so it is only for the person to choose
        let full = |n: &&Component| !n.specs.get("nutType").and_then(|v| v.as_str()).is_some_and(|t| t.contains("jam"));
        for nut in of("heightMm").filter(full).filter(|n| thread(n) == Some((d, per_inch))) {
            // One turn of the thread stands out of the nut
            let rest = length - stack.grip - nut.number("heightMm").unwrap_or(0.0) - 25.4 / per_inch;
            // A socket head before other heads
            let rest = rest + if screw.specs.get("headType").is_some_and(|h| h == "socket") { 0.0 } else { 0.01 };
            let better = |b: &(f64, f64, Choice)| d > b.0 || d == b.0 && rest < b.1;
            if (0.0..=LONGEST_REST).contains(&rest) && best.as_ref().is_none_or(better) {
                best = Some((d, rest, Choice { screw, nut }));
            }
        }
    }
    let (d, grip) = (stack.diameter, stack.grip);
    best.map(|b| b.2).ok_or_else(|| {
        if fits { format!("no screw of the library has the length for {grip:.1} mm") } else { format!("no screw of the library fits a hole of {d:.2} mm") }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortest_screw_that_fills_the_nut() {
        let mut library = Library::builtin();
        let screw = |id: &str, d: f64, l: f64| {
            serde_json::json!({ "id": id, "name": id, "category": "fastener", "status": "local", "shape": { "kind": "screw", "diameter": d, "length": l, "headDiameter": 8.0, "headHeight": 4.0 },
                "specs": { "threadDiameterMm": d, "threadsPerInch": 20.5, "lengthMm": l, "headType": "socket" } })
        };
        let nut = |id: &str, d: f64| {
            serde_json::json!({ "id": id, "name": id, "category": "fastener", "status": "local", "shape": { "kind": "nut", "acrossFlats": 8.0, "height": 4.0, "diameter": d },
                "specs": { "threadDiameterMm": d, "threadsPerInch": 20.5, "heightMm": 4.0 } })
        };
        let own = serde_json::json!([screw("a10", 3.1, 10.0), screw("a16", 3.1, 16.0), screw("a20", 3.1, 20.0), nut("n", 3.1)]);
        library.add(&own.to_string()).unwrap();
        let stack = |diameter, grip| Stack { head: [0.0; 3], out: [0.0, 0.0, 1.0], grip, diameter, items: vec![0, 1] };
        // 4 mm nut and 1.24 mm of thread
        let name = |d, g| choose(&library, &stack(d, g)).map(|c| (c.screw.id.clone(), c.nut.id.clone()));
        assert_eq!(name(3.4, 4.7).unwrap(), ("a10".into(), "n".into()));
        assert_eq!(name(3.4, 4.8).unwrap().0, "a16");
        assert!(name(3.4, 60.0).unwrap_err().contains("length for 60.0 mm"));
        assert!(name(2.5, 5.0).unwrap_err().contains("hole of 2.50 mm"));
    }
}
