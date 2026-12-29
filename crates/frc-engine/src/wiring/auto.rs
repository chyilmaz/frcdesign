//! Automatic wiring: a proposal for all wires of a robot. The person accepts it as one step of the history.
//!
//! Rules of the 2026 manual: battery, breaker and power distribution with 6 AWG (R609), the robot controller and the radio
//! alone on channels with 10 A that are not switched (R615 to R617), one wire for each terminal (R618), one motor controller
//! for each breaker (R621), and the size of the wire by the breaker (R622). For the robots of FTC see `ftc.rs`.

use super::devices::{Device, Drive, Panel, Role, is_ftc, panel, robots};
use super::ftc;
use super::terminals;
use crate::season::{Season, WireRow, seasons};
use frc_model::math::{Vec3, length, sub};
use frc_model::{Command, Document, Id, Wire, WireEnd, WireKind};
use serde::Serialize;
use std::collections::HashSet;

/// Smallest wire of the main circuit, and its breaker (R609)
pub const MAIN_AWG: u8 = 6;
pub const MAIN_BREAKER: f64 = 120.0;
const CONTROLLER_FUSE: f64 = 10.0;
/// Size of CAN and other signals. The rule allows 28 AWG; the terminals of a PDH and a roboRIO take 22 well.
const SIGNAL_AWG: u8 = 22;
/// An encoder belongs to a motor controller that is not farther away
const NEAR: f64 = 400.0;

/// A device that the robot needs and that is not in the drawing
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Missing {
    pub role: Role,
    pub count: usize,
    /// A component of the library that would do
    pub key: &'static str,
}

/// Something that the person must know or decide
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    /// Stable name; the window has the text for it in each language
    pub code: &'static str,
    pub items: Vec<Id>,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Proposal {
    /// All wires that the automatic wiring makes, with their devices in the order of the CAN bus
    pub wires: Vec<Wire>,
    /// How many of them are not in the document yet
    pub new: usize,
    /// Older automatic wires that go away
    pub removed: usize,
    pub kept_by_hand: usize,
    pub missing: Vec<Missing>,
    pub notes: Vec<Note>,
    pub devices: usize,
    /// Changes the document; `None` if nothing is different
    pub command: Option<Command>,
}

/// The rows of this season, or the newest published ones with their year
pub fn rows(season: Option<&Season>) -> (Vec<WireRow>, Option<u16>) {
    if let Some(s) = season.filter(|s| !s.wires.is_empty()) {
        return (s.wires.clone(), None);
    }
    seasons().into_iter().find(|s| !s.wires.is_empty()).map_or((vec![], None), |s| (s.wires, Some(s.year)))
}

/// Thinnest wire for a breaker
pub fn gauge(rows: &[WireRow], breaker: f64) -> Option<u8> {
    rows.iter().find(|r| breaker <= r.breaker_a).map(|r| r.awg)
}

/// Shortest open way through all the groups, from `start` and, if there is one, to `end`. A group is a chain that stays
/// together. Nearest neighbour first, then turning a part around while that helps.
fn chain(at: &[Vec3], start: usize, mut groups: Vec<Vec<usize>>, end: Option<usize>) -> Vec<usize> {
    let far = |a: usize, b: usize| length(sub(at[a], at[b]));
    let mut way: Vec<Vec<usize>> = vec![vec![start]];
    if let Some(i) = groups.iter().position(|g| g.contains(&start)) {
        let mut g = groups.remove(i);
        if g[0] != start {
            g.reverse();
        }
        way = vec![g];
    }
    let last = end.map(|e| groups.iter().position(|g| g.contains(&e)).map_or(vec![e], |i| {
        let mut g = groups.remove(i);
        if g.last() != Some(&e) {
            g.reverse();
        }
        g
    }));
    while !groups.is_empty() {
        let here = *way.last().unwrap().last().unwrap();
        let near = |g: &Vec<usize>| far(here, g[0]).min(far(here, *g.last().unwrap()));
        let i = (0..groups.len()).min_by(|a, b| near(&groups[*a]).total_cmp(&near(&groups[*b]))).unwrap();
        let mut g = groups.remove(i);
        if far(here, *g.last().unwrap()) < far(here, g[0]) {
            g.reverse();
        }
        way.push(g);
    }
    way.extend(last);
    let free = if end.is_some() { way.len() - 1 } else { way.len() };
    let mut better = true;
    while better {
        better = false;
        for i in 1..free {
            for j in i..free {
                let before = *way[i - 1].last().unwrap();
                let (first, second) = (way[i][0], *way[j].last().unwrap());
                let next = way.get(j + 1).map(|g| g[0]);
                let old = far(before, first) + next.map_or(0.0, |n| far(second, n));
                let new = far(before, second) + next.map_or(0.0, |n| far(first, n));
                if new < old - 1e-6 {
                    way[i..=j].reverse();
                    way[i..=j].iter_mut().for_each(|g| g.reverse());
                    better = true;
                }
            }
        }
    }
    way.concat()
}

/// Chains from the wires that a person made. A device with more than two of them gives only the first two.
fn joined(nodes: &[usize], links: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = nodes.iter().map(|n| vec![*n]).collect();
    for (a, b) in links {
        let find = |groups: &[Vec<usize>], n: &usize| groups.iter().position(|g| g.first() == Some(n) || g.last() == Some(n));
        let (Some(i), Some(j)) = (find(&groups, a), find(&groups, b)) else { continue };
        if i == j {
            continue;
        }
        let mut one = std::mem::take(&mut groups[i]);
        let mut two = std::mem::take(&mut groups[j]);
        if one.last() != Some(a) {
            one.reverse();
        }
        if two[0] != *b {
            two.reverse();
        }
        one.append(&mut two);
        groups[i] = one;
        groups.remove(j);
    }
    groups
}

/// A motor in the drawing, or one of the two in a swerve module
struct Unit {
    device: usize,
    drive: Drive,
    /// "Drive motor" and "Steering motor" of a module
    port: &'static str,
}

pub(super) struct Plan<'a> {
    pub(super) devices: &'a [Device],
    rows: Vec<WireRow>,
    by_hand: Vec<&'a Wire>,
    pub(super) wires: Vec<Wire>,
}

impl<'a> Plan<'a> {
    pub(super) fn new(document: &'a Document, devices: &'a [Device], rows: Vec<WireRow>) -> Plan<'a> {
        Plan { devices, rows, by_hand: document.wires.iter().filter(|w| !w.auto).map(|w| &**w).collect(), wires: vec![] }
    }

    fn is(&self, end: &WireEnd, device: usize) -> bool {
        let e = &self.devices[device].end;
        end.instance == e.instance && (end.path.is_empty() || e.path.is_empty() || end.path == e.path)
    }

    /// A wire that a person made between the two devices
    fn made(&self, kinds: &[WireKind], a: usize, b: usize, port: &str) -> bool {
        self.by_hand.iter().any(|w| {
            let (there, back) = (self.is(&w.from, a) && self.is(&w.to, b), self.is(&w.from, b) && self.is(&w.to, a));
            let other = if there { &w.to.port } else { &w.from.port };
            kinds.contains(&w.kind) && (there || back) && (port.is_empty() || other.is_empty() || other == port)
        })
    }

    /// The device at the other end of a wire of a person
    pub(super) fn joined(&self, kind: WireKind, device: usize) -> Option<usize> {
        self.by_hand.iter().filter(|w| w.kind == kind).find_map(|w| {
            let other = if self.is(&w.from, device) { &w.to } else if self.is(&w.to, device) { &w.from } else { return None };
            (0..self.devices.len()).find(|i| self.is(other, *i))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn put(&mut self, name: String, kind: WireKind, from: (usize, &str), to: (usize, &str), awg: Option<u8>, breaker_a: Option<f64>, channel: Option<u8>) {
        if self.made(&[kind], from.0, to.0, to.1) {
            return;
        }
        let end = |(d, port): (usize, &str)| WireEnd { port: port.into(), ..self.devices[d].end.clone() };
        let wire = Wire { id: Id::new(), name, kind, from: end(from), to: end(to), channel, auto: true, awg, breaker_a, length_mm: None, ..Default::default() };
        self.wires.push(wire);
    }
}

pub fn propose(document: &Document, devices: &[Device], season: Option<&Season>) -> Proposal {
    let mut out = Proposal { devices: devices.len(), kept_by_hand: document.wires.iter().filter(|w| !w.auto).count(), ..Default::default() };
    let mut wires = vec![];
    for robot in robots(devices) {
        let own: Vec<Device> = robot.into_iter().map(|i| devices[i].clone()).collect();
        let one = if is_ftc(&own) { ftc::propose(document, &own) } else { propose_one(document, &own, season) };
        wires.extend(one.wires);
        for m in one.missing {
            match out.missing.iter_mut().find(|o| (o.role, o.key) == (m.role, m.key)) {
                Some(o) => o.count += m.count,
                None => out.missing.push(m),
            }
        }
        for n in one.notes {
            match out.notes.iter_mut().find(|o| (o.code, &o.detail) == (n.code, &n.detail)) {
                Some(o) => o.items.extend(n.items),
                None => out.notes.push(n),
            }
        }
    }
    finish(document, wires, &mut out);
    out
}

/// The wires of one robot, without the comparison with the wires that exist
fn propose_one(document: &Document, devices: &[Device], season: Option<&Season>) -> Proposal {
    let mut out = Proposal::default();
    let (rows, year) = rows(season);
    let mut plan = Plan::new(document, devices, rows);
    let all = |role: Role| -> Vec<usize> { (0..devices.len()).filter(|i| devices[*i].role == role).collect() };
    let one = |role: Role| all(role).first().copied();
    let ids = |list: &[usize]| list.iter().map(|i| devices[*i].end.instance).collect::<Vec<_>>();
    let note = |code, list: &[usize], detail: String| Note { code, items: ids(list), detail };
    let missing = |out: &mut Proposal, role, count, key| out.missing.push(Missing { role, count, key });
    let far = |a: usize, b: usize| length(sub(devices[a].center, devices[b].center));
    let new_controller = season.is_some_and(|s| s.year >= 2027);

    let (battery, breaker, power) = (one(Role::Battery), one(Role::MainBreaker), one(Role::Distribution));
    let (brain, radio, light) = (one(Role::Controller), one(Role::Radio), one(Role::SignalLight));
    for (found, role, key) in [
        (battery, Role::Battery, "mk-es17-12"),
        (breaker, Role::MainBreaker, "bussmann-cb285-120"),
        (power, Role::Distribution, "rev-pdh"),
        (brain, Role::Controller, if new_controller { "limelight-systemcore" } else { "ni-roborio-2" }),
        (radio, Role::Radio, "vivid-vh-109"),
        (light, Role::SignalLight, "allen-bradley-rsl-855pb"),
    ] {
        if found.is_none() {
            missing(&mut out, role, 1, key);
        }
    }
    if let (Some(y), false) = (year, devices.is_empty()) {
        out.notes.push(note("rule_year", &[], y.to_string()));
    }

    // Motors, also the ones in the modules
    let mut units: Vec<Unit> = vec![];
    for (i, d) in devices.iter().enumerate() {
        match (d.role, d.drive) {
            (Role::Motor, Some(drive)) => units.push(Unit { device: i, drive, port: "" }),
            // Motors that are drawn at the module are the ones of the module
            (Role::Module, _) if all(Role::Motor).iter().filter(|m| far(**m, i) < 150.0).count() >= 2 => {}
            (Role::Module, Some(drive)) => units.extend(["Drive motor", "Steering motor"].map(|port| Unit { device: i, drive, port })),
            (Role::Module, None) => match out.notes.iter_mut().find(|n| n.code == "module_motor_unknown") {
                Some(n) => n.items.push(d.end.instance),
                None => out.notes.push(note("module_motor_unknown", &[i], String::new())),
            },
            _ => {}
        }
    }
    let title = |u: &Unit| if u.port.is_empty() { devices[u.device].name.clone() } else { format!("{} {}", devices[u.device].name, u.port.to_lowercase()) };

    // Each motor without its own controller gets the nearest free one. The nearest pairs go first.
    let controllers = all(Role::MotorController);
    let need: Vec<usize> = (0..units.len()).filter(|u| units[*u].drive != Drive::Integrated).collect();
    let mut pairs: Vec<(f64, usize, usize)> = need.iter().flat_map(|u| controllers.iter().map(move |c| (*u, *c))).map(|(u, c)| (far(units[u].device, c), u, c)).collect();
    // A pair that a person joined comes first
    for p in &mut pairs {
        if plan.made(&[WireKind::Phase, WireKind::Power], units[p.1].device, p.2, units[p.1].port) {
            p.0 = -1.0;
        }
        let flex = devices[p.2].what.contains("flex");
        // A Vortex takes only a SPARK Flex, and a SPARK Flex only a Vortex
        if (units[p.1].drive == Drive::Docked) != flex {
            p.0 = f64::INFINITY;
        }
    }
    pairs.retain(|p| p.0.is_finite());
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut has, mut used) = (HashSet::new(), HashSet::new());
    let motor_row = |plan: &Plan, breaker: f64| gauge(&plan.rows, breaker);
    let mut signal_of: HashSet<usize> = HashSet::new();
    for (_, u, c) in pairs {
        if has.contains(&u) || used.contains(&c) {
            continue;
        }
        (has.insert(u), used.insert(c));
        let unit = &units[u];
        let awg = devices[c].set.wire_awg.or(motor_row(&plan, devices[c].set.breaker_a.unwrap_or(40.0)));
        match unit.drive {
            Drive::Docked => {}
            Drive::Brushed => plan.put(format!("{}: motor", title(unit)), WireKind::Power, (c, "Motor"), (unit.device, unit.port), awg, None, None),
            _ => {
                plan.put(format!("{}: phases", title(unit)), WireKind::Phase, (c, "Phases"), (unit.device, unit.port), awg, None, None);
                let port = if unit.port.is_empty() { "Encoder".to_owned() } else { format!("{} encoder", unit.port) };
                plan.put(format!("{}: encoder", title(unit)), WireKind::Signal, (c, "Encoder"), (unit.device, &port), None, None, None);
                signal_of.insert(c);
            }
        }
    }
    let without: Vec<&Unit> = need.iter().filter(|u| !has.contains(*u)).map(|u| &units[*u]).collect();
    for (docked, key) in [(false, "rev-spark-max"), (true, "rev-spark-flex")] {
        let count = without.iter().filter(|u| (u.drive == Drive::Docked) == docked).count();
        if count > 0 {
            missing(&mut out, Role::MotorController, count, key);
        }
    }
    let idle: Vec<usize> = controllers.iter().copied().filter(|c| !used.contains(c)).collect();
    if !idle.is_empty() {
        out.notes.push(note("controller_unused", &idle, String::new()));
    }

    if let Some(p) = power {
        main_circuit(&mut plan, battery, breaker, p);
        let mut loads: Vec<Load> = vec![];
        let own = |i: usize, usual: f64| devices[i].set.breaker_a.unwrap_or(usual);
        loads.extend(brain.map(|i| Load { device: i, port: "Power".into(), name: devices[i].name.clone(), breaker: CONTROLLER_FUSE, steady: true, fixed: devices[i].set.channel }));
        loads.extend(radio.map(|i| Load { device: i, port: "Power".into(), name: devices[i].name.clone(), breaker: CONTROLLER_FUSE, steady: true, fixed: devices[i].set.channel }));
        let load = |i: usize, breaker: f64| Load { device: i, port: "Power".into(), name: devices[i].name.clone(), breaker: own(i, breaker), steady: false, fixed: devices[i].set.channel };
        loads.extend(all(Role::Pneumatics).into_iter().map(|i| load(i, 20.0)));
        loads.extend(controllers.iter().map(|i| load(*i, 40.0)));
        for u in units.iter().filter(|u| u.drive == Drive::Integrated) {
            let port = if u.port.is_empty() { "Power".to_owned() } else { format!("{} power", u.port) };
            // The channel of a module belongs to its first motor
            let fixed = devices[u.device].set.channel.filter(|_| u.port != "Steering motor");
            loads.push(Load { port, name: title(u), fixed, ..load(u.device, 40.0) });
        }
        loads.extend(all(Role::ServoHub).into_iter().map(|i| load(i, 20.0)));
        loads.extend(all(Role::PowerModule).into_iter().map(|i| load(i, 40.0)));
        let camera = |i: &usize| devices[*i].what.contains("limelight");
        loads.extend(all(Role::Lights).into_iter().chain(all(Role::Camera).into_iter().filter(camera)).map(|i| load(i, 10.0)));
        power_wires(&mut plan, &mut out, p, loads);
    }

    // Data
    if let Some(b) = brain {
        if let Some(r) = radio {
            plan.put("Radio: Ethernet".into(), WireKind::Network, (b, "Ethernet"), (r, "RIO"), None, None, None);
        }
        for l in all(Role::SignalLight) {
            plan.put(format!("{}: lamp", devices[l].name), WireKind::Power, (b, "RSL"), (l, "Lamp"), Some(SIGNAL_AWG), None, None);
        }
        for c in all(Role::Camera) {
            // The radio has the free Ethernet sockets; a USB camera goes to the controller
            let (from, port) = if devices[c].what.contains("limelight") { (radio.unwrap_or(b), "Ethernet") } else { (b, "USB") };
            plan.put(format!("{}: {port}", devices[c].name), WireKind::Network, (from, port), (c, port), None, None, None);
        }
        for i in all(Role::Input) {
            plan.put(format!("{}: signal", devices[i].name), WireKind::Signal, (b, "DIO"), (i, "Signal"), None, None, None);
        }
    }
    for e in all(Role::Encoder) {
        let near = controllers.iter().copied().filter(|c| !signal_of.contains(c) && far(e, *c) < NEAR).min_by(|a, b| far(e, *a).total_cmp(&far(e, *b)));
        if let Some(c) = near.or(brain) {
            signal_of.insert(c);
            plan.put(format!("{}: signal", devices[e].name), WireKind::Signal, (c, if near.is_some() { "Data" } else { "DIO" }), (e, "Signal"), None, None, None);
        }
    }
    for c in all(Role::Compressor) {
        if let Some(h) = all(Role::Pneumatics).into_iter().min_by(|a, b| far(c, *a).total_cmp(&far(c, *b))) {
            let awg = gauge(&plan.rows, 20.0);
            plan.put(format!("{}: power", devices[c].name), WireKind::Power, (h, "Compressor"), (c, "Power"), awg, None, None);
        }
    }
    can(&mut plan, &mut out, brain, power.filter(|p| panel(&devices[*p]).can));
    out.wires = plan.wires;
    out
}

struct Load {
    device: usize,
    port: String,
    name: String,
    breaker: f64,
    /// Not on a switched channel
    steady: bool,
    fixed: Option<u8>,
}

fn main_circuit(plan: &mut Plan, battery: Option<usize>, breaker: Option<usize>, power: usize) {
    let main = (Some(MAIN_AWG), Some(MAIN_BREAKER));
    if let (Some(b), Some(s)) = (battery, breaker) {
        plan.put("Battery plus".into(), WireKind::Positive, (b, "+"), (s, "Battery"), main.0, main.1, None);
    }
    if let Some(s) = breaker {
        plan.put("Main breaker to power distribution".into(), WireKind::Positive, (s, "Load"), (power, "+"), main.0, main.1, None);
    }
    if let Some(b) = battery {
        plan.put("Battery minus".into(), WireKind::Negative, (b, "−"), (power, "−"), main.0, main.1, None);
    }
}

fn power_wires(plan: &mut Plan, out: &mut Proposal, power: usize, loads: Vec<Load>) {
    let devices = plan.devices;
    let Panel { channels, switched, controller, numbered, .. } = panel(&devices[power]);
    let place = |ch: u8| terminals::channel(&devices[power], ch);
    // Channels of wires by hand, and of devices with a channel that the person chose
    let mut taken: HashSet<u8> = plan.by_hand.iter().filter(|w| w.kind == WireKind::Power && (plan.is(&w.from, power) || plan.is(&w.to, power))).filter_map(|w| w.channel).collect();
    taken.extend(loads.iter().filter_map(|l| l.fixed));
    let mut full: Vec<usize> = vec![];
    let mut channel_for = |breaker: f64, steady: bool, at: Vec3| -> Option<u8> {
        let fits = |(ch, most): &&(u8, f64)| !taken.contains(ch) && Some(*ch) != switched && (*most >= breaker || (*most == 15.0 && breaker == 20.0 && !steady));
        // The smallest channel that is enough, then the nearest terminal, then the first number
        let best = channels.iter().filter(fits).min_by(|a, b| {
            let way = |ch: u8| place(ch).map_or(0.0, |p| (length(sub(p, at)) / 30.0).round());
            a.1.total_cmp(&b.1).then(way(a.0).total_cmp(&way(b.0))).then(a.0.cmp(&b.0))
        })?;
        taken.insert(best.0);
        Some(best.0)
    };
    let has_wire = |plan: &Plan, l: &Load| plan.by_hand.iter().any(|w| {
        let at = [&w.from, &w.to].into_iter().find(|e| plan.is(e, l.device));
        w.kind == WireKind::Power && at.is_some_and(|e| e.port.is_empty() || e.port == l.port) && (plan.is(&w.from, power) || plan.is(&w.to, power))
    });
    for l in loads {
        if has_wire(plan, &l) {
            continue;
        }
        let awg = devices[l.device].set.wire_awg.or(gauge(&plan.rows, l.breaker));
        let own_terminal = controller && devices[l.device].role == Role::Controller && l.fixed.is_none();
        let channel = if own_terminal { None } else { l.fixed.or_else(|| channel_for(l.breaker, l.steady, devices[l.device].center)) };
        if channel.is_none() && !own_terminal {
            full.push(l.device);
            continue;
        }
        plan.put(format!("{}: power", l.name), WireKind::Power, (power, if own_terminal { "Controller" } else { "" }), (l.device, &l.port), awg, Some(l.breaker), channel);
    }

    // Small sensors share one channel: the wire goes from one to the next, because a terminal takes only one (R618)
    let mut small: Vec<usize> = (0..devices.len()).filter(|i| matches!(devices[*i].role, Role::Sensor | Role::CanBridge)).collect();
    small.retain(|i| !plan.by_hand.iter().any(|w| w.kind == WireKind::Power && (plan.is(&w.from, *i) || plan.is(&w.to, *i))));
    if !small.is_empty() {
        let fuse = small.iter().find_map(|i| devices[*i].set.breaker_a).unwrap_or(5.0);
        let source = (0..devices.len()).find(|i| devices[*i].role == Role::PowerModule);
        let fixed = small.iter().find_map(|i| devices[*i].set.channel);
        let channel = if source.is_some() { None } else { fixed.or_else(|| channel_for(fuse, false, devices[small[0]].center)) };
        if source.is_none() && channel.is_none() {
            full.extend(&small);
        } else {
            let at: Vec<Vec3> = devices.iter().map(|d| d.center).collect();
            let way = chain(&at, source.unwrap_or(power), small.iter().map(|i| vec![*i]).collect(), None);
            let awg = gauge(&plan.rows, fuse);
            for (n, p) in way.windows(2).enumerate() {
                let name = format!("{}: power", devices[p[1]].name);
                plan.put(name, WireKind::Power, (p[0], if n == 0 { "" } else { "Power" }), (p[1], "Power"), awg, Some(fuse), channel.filter(|_| n == 0));
            }
        }
    }
    if !full.is_empty() {
        out.notes.push(Note { code: "no_channel", items: full.iter().map(|i| devices[*i].end.instance).collect(), detail: String::new() });
    }
    if !numbered {
        out.notes.push(Note { code: "panel_numbers", items: vec![devices[power].end.instance], detail: String::new() });
    }
}

/// One line through all devices of each bus. The robot controller, a CANivore, a PDP and a PDH have the resistor for an end.
fn can(plan: &mut Plan, out: &mut Proposal, brain: Option<usize>, power: Option<usize>) {
    let devices = plan.devices;
    let bus = |i: usize| devices[i].set.can_bus.clone().filter(|b| !matches!(&*b.to_lowercase(), "" | "rio" | "can0" | "can_s0")).unwrap_or_default();
    let mut names: Vec<String> = (0..devices.len()).filter(|i| devices[*i].can).map(bus).collect();
    names.sort();
    names.dedup();
    let mut bridges: Vec<usize> = (0..devices.len()).filter(|i| devices[*i].role == Role::CanBridge).collect();
    let many = brain.is_some_and(|b| devices[b].what.contains("systemcore"));
    let at: Vec<Vec3> = devices.iter().map(|d| d.center).collect();
    for name in names {
        let start = if name.is_empty() {
            brain
        } else {
            // The bridge with this name, else any free one
            let i = bridges.iter().position(|b| bus(*b) == name).or((!bridges.is_empty()).then_some(0));
            i.map(|i| bridges.remove(i)).or(brain.filter(|_| many))
        };
        let end = power.filter(|p| bus(*p) == name && Some(*p) != start);
        let on = |i: &usize| devices[*i].can && bus(*i) == name && !matches!(devices[*i].role, Role::Controller | Role::CanBridge | Role::Distribution);
        let nodes: Vec<usize> = (0..devices.len()).filter(on).collect();
        if nodes.is_empty() {
            continue;
        }
        let Some(start) = start else {
            if !name.is_empty() {
                out.missing.push(Missing { role: Role::CanBridge, count: 1, key: "ctre-canivore" });
            }
            continue;
        };
        let every: Vec<usize> = nodes.iter().copied().chain([start]).chain(end).collect();
        let find = |e: &WireEnd| every.iter().copied().find(|i| plan.is(e, *i));
        let links: Vec<(usize, usize)> = plan.by_hand.iter().filter(|w| w.kind == WireKind::Can).filter_map(|w| Some((find(&w.from)?, find(&w.to)?))).collect();
        let mut groups = joined(&every, &links);
        // The two ends stay at the ends, also if the person put them inside a chain
        groups.retain(|g| *g != [start] && end.is_none_or(|e| *g != [e]));
        let way = chain(&at, start, groups, end);
        let label = if name.is_empty() { "CAN".to_owned() } else { format!("CAN {name}") };
        for (n, p) in way.windows(2).enumerate() {
            plan.put(format!("{label} {}: {} to {}", n + 1, devices[p[0]].name, devices[p[1]].name), WireKind::Can, (p[0], "CAN"), (p[1], "CAN"), Some(SIGNAL_AWG), None, None);
        }
        if end.is_none() {
            out.notes.push(Note { code: "can_end_open", items: way.last().map(|i| devices[*i].end.instance).into_iter().collect(), detail: name.clone() });
        }
        if devices[start].role == Role::CanBridge {
            if let Some(b) = brain {
                plan.put(format!("{}: USB", devices[start].name), WireKind::Network, (b, "USB"), (start, "USB"), None, None, None);
            }
        }
    }
    if !bridges.is_empty() {
        out.notes.push(Note { code: "canivore_unused", items: bridges.iter().map(|i| devices[*i].end.instance).collect(), detail: String::new() });
    }
}

/// Old automatic wires with the same ends keep their identity, so a second run changes only what is different
fn finish(document: &Document, mut wires: Vec<Wire>, out: &mut Proposal) {
    let mut old: Vec<&Wire> = document.wires.iter().filter(|w| w.auto).map(|w| &**w).collect();
    let mut commands = vec![];
    for w in &mut wires {
        if let Some(i) = old.iter().position(|o| o.kind == w.kind && o.from == w.from && o.to == w.to) {
            let o = old.remove(i);
            (w.id, w.length_mm) = (o.id, o.length_mm);
            if o == w {
                continue;
            }
        }
        out.new += 1;
        commands.push(Command::PutWire { wire: w.clone() });
    }
    out.removed = old.len();
    if !old.is_empty() {
        commands.insert(0, Command::Delete { ids: old.iter().map(|w| w.id).collect() });
    }
    out.wires = wires;
    out.command = (!commands.is_empty()).then(|| Command::Batch { label: "Automatic wiring".into(), commands });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chain_is_short_and_keeps_its_ends() {
        let at: Vec<Vec3> = [0.0, 400.0, 100.0, 300.0, 200.0, 500.0].map(|x| [x, 0.0, 0.0]).to_vec();
        let single = |list: &[usize]| list.iter().map(|i| vec![*i]).collect::<Vec<_>>();
        assert_eq!(chain(&at, 0, single(&[1, 2, 3, 4]), Some(5)), [0, 2, 4, 3, 1, 5]);
        assert_eq!(chain(&at, 0, single(&[1, 2, 3, 4]), None), [0, 2, 4, 3, 1]);
        // A square where the nearest neighbour alone crosses the way back
        let at = vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 90.0, 0.0], [0.0, 95.0, 0.0], [0.0, 200.0, 0.0]];
        assert_eq!(chain(&at, 0, single(&[1, 2, 3]), Some(4)), [0, 1, 2, 3, 4]);
        // The person joined 1 and 3
        assert_eq!(joined(&[0, 1, 2, 3], &[(1, 3), (3, 1)]), [vec![0], vec![1, 3], vec![2]]);
        assert_eq!(chain(&at, 0, joined(&[1, 2, 3], &[(3, 1)]), Some(4)), [0, 2, 1, 3, 4]);
    }

    #[test]
    fn the_size_follows_the_published_rows() {
        let (rows, year) = rows(crate::season::season(2026).as_ref());
        assert_eq!(year, None);
        assert_eq!([5.0, 10.0, 20.0, 30.0, 40.0, 120.0].map(|a| gauge(&rows, a)), [Some(22), Some(18), Some(18), Some(14), Some(12), None]);
        assert_eq!(super::rows(crate::season::season(2027).as_ref()).1, Some(2026));
    }
}
