//! Where a wire ends at a component. The known places were measured in the files of the makers, see the sources in
//! `data/library/terminals.json`; all other ends are at the nearest face of the component and are marked as estimated.

use super::devices::Device;
use super::world::World;
use crate::scene::Origin;
use frc_model::math::{Vec3, add, scale, sub};
use frc_model::{Wire, WireEnd, WireKind};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Ends of one component or of some with the same housing
#[derive(Deserialize)]
struct Known {
    components: Vec<String>,
    /// Only for a shape of this height, because the file of the maker can lie on another side than the simple shape
    #[serde(default)]
    height: Option<f64>,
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

fn of(key: &str, height: f64) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.components.iter().any(|c| c == key) && k.height.is_none_or(|h| (h - height).abs() < 10.0))
}

/// In the coordinates of the component: the place and the direction away from it
fn known(key: &str, height: f64, port: &str, channel: Option<u8>) -> Option<(Vec3, Vec3)> {
    let k = of(key, height)?;
    if let Some(r) = channel.and_then(|c| k.channels.iter().find(|r| (r.first..=r.last).contains(&c)).map(|r| (r, c))) {
        return Some((add(r.0.at, scale(r.0.step, (r.1 - r.0.first) as f64)), r.0.out));
    }
    k.ends.iter().find(|e| e.ports.iter().any(|p| p == port)).map(|e| (e.at, e.out))
}

/// Place of a channel in the robot
pub fn channel(d: &Device, n: u8) -> Option<Vec3> {
    known(&d.key, 0.0, "", Some(n)).map(|(at, _)| d.place.point(at))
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
    let middle = |i: usize| world.bounds[i].map_or(world.scene.leaves[i].transform.at, |b| scale(add(b.0, b.1), 0.5));
    // Item, axis of the face and its side
    type Side = (usize, usize, bool);
    let mut sides: HashMap<Side, Vec<(f64, usize, usize)>> = HashMap::new();
    let mut out: Vec<Option<[End; 2]>> = vec![];
    for (n, w) in wires.iter().enumerate() {
        let (Some(a), Some(b)) = (leaf(&w.from), leaf(&w.to)) else {
            out.push(None);
            continue;
        };
        let (ma, mb) = (middle(a), middle(b));
        let mut make = |side: usize, me: usize, port: &str, other: Vec3| -> End {
            let l = &world.scene.leaves[me];
            let key = if let Origin::Component(k) = &world.scene.shapes[l.shape].origin { &**k } else { "" };
            let high = world.local(me).1[2] - world.local(me).0[2];
            // A wire of a person can have no port; then the kind of the wire says it, if there is only one possibility
            let usual: &[&str] = match w.kind {
                _ if !port.is_empty() => &[],
                WireKind::Can => &["CAN"],
                WireKind::Phase => &["Phases"],
                WireKind::Positive => if side == 0 { &["+", "Load"] } else { &["+", "Battery"] },
                WireKind::Negative => &["−"],
                WireKind::Power if side == 1 => &["Power"],
                WireKind::Network => &["Ethernet"],
                _ => &[],
            };
            let port = usual.iter().find(|p| of(key, high).is_some_and(|k| k.ends.iter().any(|e| e.ports.iter().any(|x| x == *p)))).copied().unwrap_or(port);
            if let Some((at, dir)) = known(key, high, port, w.channel.filter(|_| side == 0 && port.is_empty())) {
                let (at, out) = (l.transform.point(outside(at, dir, world.local(me))), l.transform.direction(dir));
                // A device that is drawn in another part has its terminal there; then another side is better
                if world.within(add(at, scale(out, 0.6))).is_none_or(|i| i == me) {
                    return End { leaf: me, at, out, estimated: false };
                }
            }
            if world.bounds[me].is_none() {
                // The library has no size of it
                return End { leaf: me, at: l.transform.point([0.0, 0.0, 10.0]), out: l.transform.direction([0.0, 0.0, 1.0]), estimated: true };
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
    out.iter_mut().flatten().flatten().filter(|e| e.estimated).for_each(|e| e.at = on_shape(world, e));
    out
}

/// A side of the box can be in the air before the real shape. Deeper than this it is an opening, and the wire stays outside.
const DEEP: f64 = 40.0;

fn on_shape(world: &World, e: &End) -> Vec3 {
    let back = world.scene.leaves[e.leaf].transform.inverse();
    let (at, out) = (back.point(e.at), back.direction(e.out));
    let inside = |d: f64| add(at, scale(out, -d));
    let (mut near, mut far) = (0.0, DEEP);
    let Some(b) = world.body(e.leaf).filter(|b| b.tree().blocks(at, inside(far))) else { return e.at };
    while far - near > 0.5 {
        let half = (near + far) / 2.0;
        if b.tree().blocks(at, inside(half)) { far = half } else { near = half }
    }
    world.scene.leaves[e.leaf].transform.point(inside(near))
}

/// A terminal can be in the simple box of a component, or a little below the housing of the real shape
fn outside(at: Vec3, out: Vec3, (low, high): (Vec3, Vec3)) -> Vec3 {
    if (0..3).any(|i| at[i] <= low[i] || at[i] >= high[i]) {
        return at;
    }
    let far = (0..3).filter(|i| out[*i].abs() > 1e-6).map(|i| (if out[i] > 0.0 { high[i] - at[i] } else { low[i] - at[i] }) / out[i]).fold(f64::MAX, f64::min);
    add(at, scale(out, far))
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
        if world.hit(add(at, scale(out, 0.5)), add(at, scale(out, 25.0)), |i| i != me).is_none() && world.within(add(at, scale(out, 0.5))).is_none_or(|i| i == me) && at[2] > world.floor + 8.0 {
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
        let text: serde_json::Value = serde_json::from_str(include_str!("../../../../data/library/terminals.json")).unwrap();
        assert!(text.as_array().unwrap().iter().all(|k| k["source"].as_str().is_some_and(|s| s.starts_with("Measured"))));
        for (key, k) in KNOWN.iter().flat_map(|k| k.components.iter().map(move |c| (c, k))) {
            assert!(!k.ends.is_empty(), "{key}");
            for (at, out) in k.ends.iter().map(|e| (e.at, e.out)).chain(k.channels.iter().flat_map(|r| [(r.at, r.out), (add(r.at, scale(r.step, (r.last - r.first) as f64)), r.out)])) {
                assert!((length(out) - 1.0).abs() < 1e-3, "{key}");
                // Near the outside of the documented envelope
                if let Some(size) = library.get(key).and_then(|c| c.envelope_mm).filter(|s| !key.starts_with("rev-neo") && !key.contains("kraken") && k.height.is_none_or(|h| (h - s[2]).abs() < 10.0)) {
                    let far = (0..2).map(|i| at[i].abs() - size[i] / 2.0).chain([at[2] - size[2]]).fold(f64::MIN, f64::max);
                    assert!((-22.0..3.0).contains(&far), "{key}: {at:?} is {far} mm outside");
                }
            }
        }
        // Label of the PDH: 0 to 9 on one side from the left to the right, 10 to 19 back on the other side
        let x = |c| known("rev-pdh", 0.0, "", Some(c)).unwrap().0[0].round();
        assert_eq!([0, 4, 5, 9, 10, 14, 15, 19, 20, 23].map(x), [-46.0, 14.0, 32.0, 92.0, 93.0, 33.0, 15.0, -46.0, -59.0, -80.0]);
        // The battery stands in the library and lies in the file of the maker
        assert_eq!([167.0, 76.0].map(|h| known("mk-es17-12", h, "+", None).unwrap().1), [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]);
        assert!(known("rev-pdh", 0.0, "", None).is_none());
    }
}
