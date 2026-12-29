//! Where a wire ends at a component. The known places were measured in the files of the makers, see the sources in
//! `data/library/terminals.json`; all other ends are at the nearest face of the component and are marked as estimated.

use super::devices::Device;
use super::world::World;
use crate::scene::Origin;
use frc_model::math::{Vec3, add, scale, sub};
use frc_model::{Wire, WireEnd};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Ends of one component or of some with the same housing
#[derive(Deserialize)]
struct Known {
    components: Vec<String>,
    source: String,
    ends: Vec<Port>,
    #[serde(default)]
    channels: Vec<Row>,
}

#[derive(Deserialize)]
struct Port {
    ports: Vec<String>,
    at: Vec3,
    out: Vec3,
}

/// Terminals in a line, one for each channel
#[derive(Deserialize)]
struct Row {
    first: u8,
    last: u8,
    at: Vec3,
    step: Vec3,
    out: Vec3,
}

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| serde_json::from_str(include_str!("../../../../data/library/terminals.json")).expect("tested by `the_terminals_are_usable`"));

fn of(key: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.components.iter().any(|c| c == key))
}

/// In the coordinates of the component: the place and the direction away from it
fn known(key: &str, port: &str, channel: Option<u8>) -> Option<(Vec3, Vec3)> {
    let k = of(key)?;
    if let Some(r) = channel.and_then(|c| k.channels.iter().find(|r| (r.first..=r.last).contains(&c)).map(|r| (r, c))) {
        return Some((add(r.0.at, scale(r.0.step, (r.1 - r.0.first) as f64)), r.0.out));
    }
    k.ends.iter().find(|e| e.ports.iter().any(|p| p == port)).map(|e| (e.at, e.out))
}

/// Source of the places for one component
pub fn source(key: &str) -> Option<&'static str> {
    of(key).map(|k| &*k.source)
}

/// Place of a channel in the robot
pub fn channel(d: &Device, n: u8) -> Option<Vec3> {
    known(&d.key, "", Some(n)).map(|(at, _)| d.place.point(at))
}

#[derive(Clone, Copy, Debug)]
pub struct End {
    pub leaf: usize,
    pub at: Vec3,
    pub out: Vec3,
    pub estimated: bool,
}

/// Wire ends on the same side of a device stand beside each other
const BESIDE: f64 = 9.0;

/// Both ends of every wire; `leaf` finds the item of an end
pub fn ends(world: &World, wires: &[&Wire], leaf: impl Fn(&WireEnd) -> Option<usize>) -> Vec<Option<[End; 2]>> {
    let middle = |i: usize| world.bounds[i].map(|b| scale(add(b.0, b.1), 0.5));
    // Item, axis of the face and its side
    type Side = (usize, usize, bool);
    let mut sides: HashMap<Side, Vec<(f64, usize, usize)>> = HashMap::new();
    let mut out: Vec<Option<[End; 2]>> = vec![];
    for (n, w) in wires.iter().enumerate() {
        let (Some(a), Some(b)) = (leaf(&w.from), leaf(&w.to)) else {
            out.push(None);
            continue;
        };
        let (Some(ma), Some(mb)) = (middle(a), middle(b)) else {
            out.push(None);
            continue;
        };
        let mut make = |side: usize, me: usize, port: &str, other: Vec3| -> End {
            let l = &world.scene.leaves[me];
            let key = if let Origin::Component(k) = &world.scene.shapes[l.shape].origin { &**k } else { "" };
            if let Some((at, dir)) = known(key, port, w.channel.filter(|_| side == 0 && port.is_empty())) {
                return End { leaf: me, at: l.transform.point(at), out: l.transform.direction(dir), estimated: false };
            }
            let (at, dir, face) = nearest(world, me, other);
            sides.entry((me, face.0, face.1)).or_default().push((0.0, n, side));
            End { leaf: me, at, out: dir, estimated: true }
        };
        let one = make(0, a, &w.from.port, mb);
        let two = make(1, b, &w.to.port, ma);
        out.push(Some([one, two]));
    }
    for ((me, axis, _), mut list) in sides {
        if list.len() < 2 {
            continue;
        }
        // Along the longer horizontal side of the face
        let (low, high) = world.local(me);
        let along = (0..3).filter(|i| *i != axis).max_by(|a, b| (high[*a] - low[*a]).total_cmp(&(high[*b] - low[*b])).then(b.cmp(a))).unwrap_or(0);
        let t = world.scene.leaves[me].transform;
        let back = t.inverse();
        for e in &mut list {
            let there = out[e.1].map_or([0.0; 3], |p| p[1 - e.2].at);
            e.0 = back.point(there)[along];
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let step = BESIDE.min((high[along] - low[along]) / list.len() as f64);
        for (k, (_, wire, side)) in list.iter().enumerate() {
            let Some(pair) = &mut out[*wire] else { continue };
            let mut p = back.point(pair[*side].at);
            p[along] = (low[along] + high[along]) / 2.0 + (k as f64 - (list.len() - 1) as f64 / 2.0) * step;
            pair[*side].at = t.point(p);
        }
    }
    out
}

/// The middle of the free face of the item that looks to the target most, with its axis and side
fn nearest(world: &World, me: usize, target: Vec3) -> (Vec3, Vec3, (usize, bool)) {
    let l = &world.scene.leaves[me];
    let (low, high) = world.local(me);
    let c = scale(add(low, high), 0.5);
    let to = sub(l.transform.inverse().point(target), c);
    let mut faces: Vec<(f64, usize, bool)> = (0..3).flat_map(|i| [(i, false), (i, true)]).map(|(i, up)| {
        let half = ((high[i] - low[i]) / 2.0).max(1.0);
        ((if up { to[i] } else { -to[i] }) / half, i, up)
    }).collect();
    faces.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let place = |axis: usize, up: bool| {
        let mut p = c;
        p[axis] = if up { high[axis] } else { low[axis] };
        let mut n = [0.0; 3];
        n[axis] = if up { 1.0 } else { -1.0 };
        (l.transform.point(p), l.transform.direction(n))
    };
    for (_, axis, up) in &faces {
        let (at, out) = place(*axis, *up);
        // A side that stands on another item takes no wire
        if world.hit(add(at, scale(out, 0.5)), add(at, scale(out, 25.0)), |i| i != me).is_none() && at[2] > world.floor + 20.0 {
            return (at, out, (*axis, *up));
        }
    }
    let (_, axis, up) = faces[0];
    let (at, out) = place(axis, up);
    (at, out, (axis, up))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Library;
    use frc_model::math::length;

    #[test]
    fn the_terminals_are_usable() {
        let library = Library::builtin();
        for (key, k) in KNOWN.iter().flat_map(|k| k.components.iter().map(move |c| (c, k))) {
            assert!(k.source.starts_with("Measured") && !k.ends.is_empty(), "{key}");
            for (at, out) in k.ends.iter().map(|e| (e.at, e.out)).chain(k.channels.iter().flat_map(|r| [(r.at, r.out), (add(r.at, scale(r.step, (r.last - r.first) as f64)), r.out)])) {
                assert!((length(out) - 1.0).abs() < 1e-3, "{key}");
                // Near the outside of the documented envelope
                if let Some(size) = library.get(key).and_then(|c| c.envelope_mm).filter(|_| !key.starts_with("rev-neo") && !key.contains("kraken")) {
                    let far = (0..2).map(|i| at[i].abs() - size[i] / 2.0).chain([at[2] - size[2]]).fold(f64::MIN, f64::max);
                    assert!((-22.0..3.0).contains(&far), "{key}: {at:?} is {far} mm outside");
                }
            }
        }
        // Label of the PDH: 0 to 9 on one side from the left to the right, 10 to 19 back on the other side
        let x = |c| known("rev-pdh", "", Some(c)).unwrap().0[0].round();
        assert_eq!([0, 4, 5, 9, 10, 14, 15, 19, 20, 23].map(x), [-46.0, 14.0, 32.0, 92.0, 93.0, 33.0, 15.0, -46.0, -59.0, -80.0]);
        assert!(known("rev-pdh", "", None).is_none() && source("rev-pdh").is_some());
    }
}
