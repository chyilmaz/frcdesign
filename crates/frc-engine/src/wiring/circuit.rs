//! Checks of the power circuit of each robot: devices without power, the main breaker or switch, and what the robot controller needs.
//!
//! FRC rules: manual of 2026 (firstfrc.blob.core.windows.net/frc2026/Manual/HTML/2026GameManual.htm). The controller of 2027:
//! firstinspires.org/community-blog/2026-systemcore-pricing-and-availability. FTC rules: see `ftc.rs`.

use super::devices::{Device, Drive, Role, is_ftc, robots};
use super::ftc;
use crate::checks::{Finding, Level, finding};
use frc_model::{Id, Wire, WireEnd, WireKind};
use std::collections::HashSet;

/// Fuse of the robot controller (R615) and of the radio (R617)
const SMALL_FUSE: f64 = 10.0;

fn at(e: &WireEnd, d: &Device) -> bool {
    e.instance == d.end.instance && (e.path.is_empty() || d.end.path.is_empty() || e.path == d.end.path)
}

/// The end of a wire at this device, and the other one
fn ends<'a>(w: &'a Wire, d: &Device) -> Option<(&'a WireEnd, &'a WireEnd)> {
    if at(&w.from, d) { Some((&w.from, &w.to)) } else if at(&w.to, d) { Some((&w.to, &w.from)) } else { None }
}

struct Robot<'a> {
    devices: Vec<&'a Device>,
    wires: &'a [&'a Wire],
    ftc: bool,
}

impl Robot<'_> {
    fn of(&self, role: Role) -> impl Iterator<Item = &Device> {
        self.devices.iter().copied().filter(move |d| d.role == role)
    }

    fn at(&self, e: &WireEnd) -> Option<&Device> {
        self.devices.iter().copied().find(|d| at(e, d))
    }

    /// A wire that brings power or, for a motor, the current of its controller
    fn powered(&self, d: &Device) -> bool {
        let brings = |w: &&Wire| {
            let Some((_, other)) = ends(w, d) else { return false };
            let other = self.at(other).map(|o| o.role);
            match (d.role, w.kind) {
                (Role::Motor | Role::Module, WireKind::Phase) => true,
                (Role::Distribution, WireKind::Positive) => true,
                // What this device gives to others is not its own power
                (Role::MotorController, WireKind::Power) => !matches!(other, Some(Role::Motor | Role::Module)),
                (Role::Hub, WireKind::Power) => !matches!(other, Some(Role::Motor | Role::Servo)),
                (Role::Controller, WireKind::Power) => !matches!(other, Some(Role::Motor | Role::Servo | Role::SignalLight)),
                (Role::Pneumatics, WireKind::Power) => other != Some(Role::Compressor),
                (Role::Servo, WireKind::Signal | WireKind::Power) => true,
                // A camera can get its power over the Ethernet cable, but only the radio gives it
                (Role::Camera, WireKind::Network) => other == Some(Role::Radio),
                (_, WireKind::Power | WireKind::Positive) => true,
                _ => false,
            }
        };
        self.wires.iter().any(brings)
    }

    fn needs_power(&self, d: &Device) -> bool {
        match d.role {
            Role::Battery | Role::MainBreaker | Role::Encoder | Role::Input | Role::CanBridge => false,
            Role::Motor | Role::Module => d.drive.is_some_and(|k| k != Drive::Docked),
            // A USB camera has no other wire
            Role::Camera => !self.ftc && d.what.contains("limelight"),
            _ => true,
        }
    }

    /// Wires from a battery that reach something without going through the main breaker, and the devices there
    fn around(&self) -> (Vec<&Wire>, Vec<Id>) {
        let (mut found, mut items) = (vec![], vec![]);
        for b in self.of(Role::Battery) {
            // A device is the end. Other items, for example a connector, only lead on.
            let mut open: Vec<(&WireEnd, Vec<&Wire>)> = vec![(&b.end, vec![])];
            let mut seen: HashSet<(Id, &[Id])> = HashSet::new();
            while let Some((here, way)) = open.pop() {
                if !seen.insert((here.instance, &here.path)) {
                    continue;
                }
                for w in self.wires.iter().filter(|w| matches!(w.kind, WireKind::Positive | WireKind::Power)) {
                    let same = |e: &WireEnd| e.instance == here.instance && (e.path.is_empty() || here.path.is_empty() || e.path == here.path);
                    let next = if same(&w.from) { &w.to } else if same(&w.to) { &w.from } else { continue };
                    if way.iter().any(|x| x.id == w.id) {
                        continue;
                    }
                    let way: Vec<&Wire> = way.iter().copied().chain([*w]).collect();
                    match self.at(next) {
                        Some(d) if matches!(d.role, Role::MainBreaker | Role::Battery) => {}
                        Some(d) => {
                            items.extend([b.end.instance, d.end.instance]);
                            found.extend(way.into_iter().filter(|w| !found.contains(w)).collect::<Vec<_>>());
                        }
                        None => open.push((next, way)),
                    }
                }
            }
        }
        items.sort();
        items.dedup();
        (found, items)
    }
}

/// `year` is the season of FRC. An FTC robot is known by its hubs.
pub fn check(devices: &[Device], wires: &[&Wire], year: Option<u16>, out: &mut Vec<Finding>) {
    let mut say = |code, level, rule: Option<&str>, value: Option<f64>, limit: Option<f64>, unit, items: Vec<Id>, names: Vec<&str>| if !items.is_empty() {
        out.push(Finding { rule: rule.map(Into::into), value, limit, unit, items, detail: names.join(", "), ..finding(code, level) });
    };
    for robot in robots(devices) {
        let own: Vec<Device> = robot.iter().map(|i| devices[*i].clone()).collect();
        let r = Robot { devices: robot.iter().map(|i| &devices[*i]).collect(), wires, ftc: is_ftc(&own) };
        let frc = |rule: &'static str| (year == Some(2026) && !r.ftc).then_some(rule);
        let list = |d: &[&Device]| -> (Vec<Id>, Vec<String>) { (d.iter().map(|d| d.end.instance).collect(), d.iter().map(|d| d.name.clone()).collect()) };

        let dark: Vec<&Device> = r.devices.iter().copied().filter(|d| r.needs_power(d) && !r.powered(d)).collect();
        let (items, names) = list(&dark);
        say("device_no_power", Level::Warning, None, None, None, "", items, names.iter().map(|n| &**n).collect());

        // A robot without the breaker has another finding, for the missing device
        let (around, items) = if r.of(Role::MainBreaker).next().is_some() { r.around() } else { Default::default() };
        let code = if r.ftc { "main_switch_bypass" } else { "main_bypass" };
        say(code, Level::Error, if r.ftc { Some("FTC R603") } else { frc("R609") }, None, None, "", items, around.iter().map(|w| &*w.name).collect());

        let connected = |d: &&Device, kind: WireKind| wires.iter().any(|w| w.kind == kind && ends(w, d).is_some());
        let open: Vec<&Device> = r.of(Role::Distribution).filter(|d| connected(d, WireKind::Positive) && !connected(d, WireKind::Negative)).collect();
        let (items, names) = list(&open);
        say("main_minus", Level::Error, None, None, None, "", items, names.iter().map(|n| &**n).collect());

        if r.ftc {
            ftc_rules(&r, &mut say);
            continue;
        }
        for (role, rule) in [(Role::Controller, "R615"), (Role::Radio, "R617")] {
            let from_panel = |w: &&&Wire| r.of(role).any(|d| ends(w, d).is_some_and(|(_, o)| r.at(o).is_some_and(|o| o.role == Role::Distribution)));
            let wrong: Vec<&Wire> = wires.iter().filter(|w| w.kind == WireKind::Power && w.breaker_a.is_some_and(|a| a != SMALL_FUSE)).filter(from_panel).copied().collect();
            let items = wrong.iter().flat_map(|w| [w.from.instance, w.to.instance]).collect();
            if year == Some(2026) {
                say("small_fuse", Level::Error, Some(rule), wrong.first().and_then(|w| w.breaker_a), Some(SMALL_FUSE), "A", items, wrong.iter().map(|w| &*w.name).collect());
            }
        }
        // Only the years whose rule was read
        let (right, rule) = match year {
            Some(2026) => ("roborio", Some("R701")),
            Some(2027) => ("systemcore", None),
            _ => continue,
        };
        let old: Vec<&Device> = r.of(Role::Controller).filter(|d| !d.what.contains(right) && (d.what.contains("roborio") || d.what.contains("systemcore"))).collect();
        let (items, names) = list(&old);
        say(if year == Some(2026) { "controller_2026" } else { "controller_2027" }, Level::Error, rule, None, None, "", items, names.iter().map(|n| &**n).collect());
    }
}

type Say<'a> = dyn FnMut(&'static str, Level, Option<&str>, Option<f64>, Option<f64>, &'static str, Vec<Id>, Vec<&str>) + 'a;

fn ftc_rules(r: &Robot, say: &mut Say) {
    for (role, most) in [(Role::Controller, 1), (Role::Hub, 1)] {
        let hubs: Vec<&Device> = r.of(role).collect();
        if hubs.len() > most {
            say("hub_count", Level::Error, Some("FTC R701"), Some(hubs.len() as f64), Some(most as f64), "", hubs.iter().map(|d| d.end.instance).collect(), hubs.iter().map(|d| &*d.name).collect());
        }
    }
    let thin = |w: &&&Wire| {
        if w.kind != WireKind::Power && w.kind != WireKind::Positive {
            return false;
        }
        let motor = [&w.from, &w.to].into_iter().filter_map(|e| r.at(e)).find(|d| d.role == Role::Motor);
        let known = [&w.from, &w.to].into_iter().any(|e| r.at(e).is_some());
        known && w.awg.is_some_and(|a| a > motor.map_or(ftc::MAIN_AWG, ftc::motor_awg))
    };
    let wires: Vec<&Wire> = r.wires.iter().filter(thin).copied().collect();
    say("ftc_wire", Level::Error, Some("FTC R609"), None, Some(ftc::MAIN_AWG as f64), "", wires.iter().flat_map(|w| [w.from.instance, w.to.instance]).collect(), wires.iter().map(|w| &*w.name).collect());
    // Two motors and two servos for each port are the most
    for hub in r.of(Role::Controller).chain(r.of(Role::Hub)) {
        for (role, kind, ports) in [(Role::Motor, WireKind::Power, ftc::MOTORS), (Role::Servo, WireKind::Signal, ftc::SERVOS)] {
            let count = r.wires.iter().filter(|w| w.kind == kind && ends(w, hub).is_some_and(|(_, o)| r.at(o).is_some_and(|o| o.role == role))).count();
            if count > 2 * ports {
                say("hub_ports", Level::Error, Some("FTC R505"), Some(count as f64), Some(2.0 * ports as f64), "", vec![hub.end.instance], vec![&hub.name]);
            }
        }
    }
}
