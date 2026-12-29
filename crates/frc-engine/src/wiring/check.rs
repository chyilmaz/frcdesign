//! Checks of the wires against the devices and the ways.

use super::auto::{MAIN_AWG, Missing};
use super::devices::{Device, Role, is_ftc, panel, robots};
use super::circuit;
use super::routes::{Cable, Routes};
use crate::checks::{Finding, Level, finding};
use crate::wires::{Length, copper};
use frc_model::{Document, Id, Wire, WireEnd, WireKind};
use std::collections::{HashMap, HashSet};

/// Volts that one wire may lose at the current of its breaker: 5 % of 12 V. This is advice of this program and not a rule.
const LOSS: f64 = 0.6;
/// A piece that lies on nothing for longer than this can get caught. This is advice of this program and not a rule.
const HANGS: f64 = 300.0;
/// Longest bus for 1 Mbit/s, can-cia.org "CANopen lower layers"
const CAN_MM: f64 = 25_000.0;

fn at(e: &WireEnd, d: &Device) -> bool {
    e.instance == d.end.instance && (e.path.is_empty() || d.end.path.is_empty() || e.path == d.end.path)
}

pub fn check(document: &Document, devices: &[Device], routes: &Routes, lengths: &[Length], missing: &[Missing], year: Option<u16>) -> Vec<Finding> {
    let mut out: Vec<Finding> = vec![];
    if document.wires.is_empty() {
        return out;
    }
    let find = |e: &WireEnd| devices.iter().position(|d| at(e, d));
    let ends = |w: &Wire| vec![w.from.instance, w.to.instance];
    let mut both = |code, level, list: Vec<&Wire>, value: Option<f64>, limit: Option<f64>, unit| {
        if !list.is_empty() {
            let mut items: Vec<Id> = list.iter().flat_map(|w| ends(w)).collect();
            items.sort();
            items.dedup();
            let detail = list.iter().map(|w| &*w.name).collect::<Vec<_>>().join(", ");
            out.push(Finding { items, value, limit, unit, detail, ..finding(code, level) });
        }
    };
    let wires: Vec<&Wire> = document.wires.iter().map(|w| &**w).collect();

    // Power
    let is = |i: Option<usize>, role: Role| i.is_some_and(|i| devices[i].role == role);
    let (mut open, mut unknown, mut small, mut switched) = (vec![], vec![], vec![], vec![]);
    for w in wires.iter().filter(|w| w.kind == WireKind::Power) {
        let (a, b) = (find(&w.from), find(&w.to));
        let (Some(p), other) = (if is(a, Role::Distribution) { (a, b) } else { (b, a) }) else { continue };
        if devices[p].role != Role::Distribution {
            continue;
        }
        if w.breaker_a.is_none() {
            open.push(*w);
        }
        let panel = panel(&devices[p]);
        let Some(c) = w.channel else { continue };
        match panel.channels.iter().find(|x| x.0 == c) {
            None => unknown.push(*w),
            // The low channels of a PDH take one fuse of 20 A for the pneumatics (R620 of 2026)
            Some((_, most)) if w.breaker_a.is_some_and(|b| b > *most && !(b == 20.0 && *most == 15.0 && is(other, Role::Pneumatics))) => small.push(*w),
            _ => {}
        }
        if panel.switched == Some(c) && (is(other, Role::Controller) || is(other, Role::Radio)) {
            switched.push(*w);
        }
    }
    both("wire_no_breaker", Level::Warning, open, None, None, "");
    both("channel_unknown", Level::Error, unknown, None, None, "");
    both("breaker_channel", Level::Error, small, None, None, "A");
    both("channel_switched", Level::Error, switched, None, None, "");
    let small: Vec<Id> = robots(devices).into_iter().map(|r| r.into_iter().map(|i| devices[i].clone()).collect::<Vec<_>>()).filter(|r| is_ftc(r)).flatten().map(|d| d.end.instance).collect();
    let main: Vec<&Wire> = wires.iter().copied().filter(|w| matches!(w.kind, WireKind::Positive | WireKind::Negative) && !small.contains(&w.from.instance) && w.awg.is_none_or(|a| a > MAIN_AWG)).collect();
    both("main_wire", if main.iter().any(|w| w.awg.is_some()) { Level::Error } else { Level::Unknown }, main, None, Some(MAIN_AWG as f64), "");
    let of: HashMap<Id, &Length> = lengths.iter().map(|l| (l.wire, l)).collect();
    let loss = |w: &Wire| of.get(&w.id).and_then(|l| l.loss_v).unwrap_or(0.0);
    let high: Vec<&Wire> = wires.iter().copied().filter(|w| loss(w) > LOSS).collect();
    let most = high.iter().map(|w| loss(w)).fold(0.0, f64::max);
    both("wire_loss", Level::Warning, high, Some(most), Some(LOSS), "V");

    // Ways
    let of_cable = |test: &dyn Fn(&Wire, &Cable) -> bool| wires.iter().copied().filter(|w| routes.cable(w.id).is_some_and(|c| test(w, c))).collect::<Vec<_>>();
    both("wire_pinched", Level::Warning, of_cable(&|_, c| !c.pinched.is_empty()), None, None, "");
    both("wire_through", Level::Error, of_cable(&|_, c| !c.buried.is_empty()), None, None, "");
    // Not even the copper has space to turn
    let gap = |c: &Cable| c.squeezed.unwrap_or(f64::INFINITY);
    let tight = of_cable(&|w, c| gap(c) < copper(w.awg.unwrap_or(18)));
    let least = tight.iter().filter_map(|w| routes.cable(w.id)).map(gap).fold(f64::INFINITY, f64::min);
    both("wire_tight", Level::Warning, tight, Some(least), None, "mm");
    let loose = of_cable(&|_, c| c.hangs > HANGS);
    let most = loose.iter().filter_map(|w| routes.cable(w.id)).map(|c| c.hangs).fold(0.0, f64::max);
    both("wire_hangs", Level::Warning, loose, Some(most), Some(HANGS), "mm");
    both("wire_via", Level::Warning, wires.iter().copied().filter(|w| routes.astray.contains(&w.id)).collect(), None, None, "");
    let lost = |code: &str| wires.iter().copied().filter(|w| routes.lost.iter().zip(&routes.why).any(|(id, y)| *id == w.id && y.code() == code)).collect::<Vec<_>>();
    // A measured length does not help a wire that a shaft winds up
    both("wire_joint_endless", Level::Error, lost("wire_joint_endless"), None, None, "");
    for code in ["wire_end_closed", "wire_no_route"] {
        both(code, Level::Warning, lost(code).into_iter().filter(|w| w.length_mm.is_none()).collect(), None, None, "");
    }

    if year == Some(2026) {
        for f in &mut out {
            // Numbers of the rules in the 2026 manual
            f.rule = match f.code { "wire_no_breaker" | "breaker_channel" => Some("R621"), "main_wire" => Some("R609"), "channel_switched" => Some("R615"), _ => None }.map(Into::into);
        }
    }
    if !missing.is_empty() {
        let detail = missing.iter().map(|m| if m.count > 1 { format!("{} × {}", m.count, m.key) } else { m.key.into() }).collect::<Vec<_>>().join(", ");
        out.push(Finding { value: Some(missing.iter().map(|m| m.count).sum::<usize>() as f64), detail, ..finding("device_missing", Level::Warning) });
    }
    circuit::check(devices, &wires, year, &mut out);
    can(devices, &wires, &of, &mut out);
    out
}

/// Each bus must be one line from resistor to resistor with all devices on it
fn can(devices: &[Device], wires: &[&Wire], lengths: &HashMap<Id, &Length>, out: &mut Vec<Finding>) {
    let mut next: HashMap<usize, Vec<(usize, Id)>> = HashMap::new();
    for w in wires.iter().filter(|w| w.kind == WireKind::Can) {
        let find = |e: &WireEnd| devices.iter().position(|d| at(e, d));
        let (Some(a), Some(b)) = (find(&w.from), find(&w.to)) else { continue };
        next.entry(a).or_default().push((b, w.id));
        next.entry(b).or_default().push((a, w.id));
    }
    if next.is_empty() {
        return;
    }
    let ids = |list: &[usize]| list.iter().map(|i| devices[*i].end.instance).collect::<Vec<Id>>();
    let names = |list: &[usize]| list.iter().map(|i| &*devices[*i].name).collect::<Vec<_>>().join(", ");
    let mut say = |code, level, list: Vec<usize>| if !list.is_empty() { out.push(Finding { items: ids(&list), detail: names(&list), ..finding(code, level) }) };
    let mut order: Vec<usize> = next.keys().copied().collect();
    order.sort_unstable();
    say("can_not_connected", Level::Error, (0..devices.len()).filter(|i| devices[*i].can && !next.contains_key(i) && !matches!(devices[*i].role, Role::Distribution | Role::CanBridge)).collect());
    say("can_branch", Level::Error, order.iter().copied().filter(|i| next[i].len() > 2).collect());
    // The CANivore has a resistor that the program can switch; the robot controller, the PDP and the PDH have one too
    let resistor = |i: usize| match devices[i].role {
        Role::Controller | Role::CanBridge => true,
        Role::Distribution => panel(&devices[i]).can,
        _ => false,
    };
    say("can_end_open", Level::Warning, order.iter().copied().filter(|i| next[i].len() == 1 && !resistor(*i)).collect());
    let mut seen = HashSet::new();
    for first in order {
        let (mut open, mut wires, mut nodes) = (vec![first], HashSet::new(), vec![]);
        while let Some(n) = open.pop() {
            if seen.insert(n) {
                nodes.push(n);
                next[&n].iter().for_each(|(m, w)| { open.push(*m); wires.insert(*w); });
            }
        }
        let long: f64 = wires.iter().filter_map(|w| lengths.get(w)).map(|l| l.length_mm).sum();
        if long > CAN_MM {
            out.push(Finding { items: ids(&nodes), value: Some(long), limit: Some(CAN_MM), unit: "mm", ..finding("can_too_long", Level::Error) });
        }
    }
}
