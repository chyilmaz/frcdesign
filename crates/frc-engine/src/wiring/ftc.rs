//! Automatic wiring of an FTC robot: battery, main power switch, Control Hub, Expansion Hub, motors and servos.
//!
//! Rules of the manual of 2026-27 (version TU15, https://ftc-resources.firstinspires.org/ftc/game/manual): all power goes through one main
//! power switch (R603) behind the fuse of 20 A of the battery (R601); the hubs get it at their XT30 sockets (R608); 18 AWG for the battery
//! and the motors, 22 AWG for servos and the Core Hex motor, 28 AWG for signals (R609); one Control Hub and one more hub (R701).

use super::auto::{Missing, Note, Plan, Proposal};
use super::devices::{Device, Role};
use frc_model::math::{length, sub};
use frc_model::{Document, WireKind};

pub const MAIN_AWG: u8 = 18;
const SERVO_AWG: u8 = 22;
const FUSE: f64 = 20.0;
/// Sockets of a hub, docs.revrobotics.com/duo-control/control-system-overview
pub const MOTORS: usize = 4;
pub const SERVOS: usize = 6;
/// Legal switch that the library does not have
const SWITCH: &str = "REV-31-1387, Switch Cable and Bracket";

/// Thinnest wire of a motor (R609)
pub fn motor_awg(d: &Device) -> u8 {
    if d.what.contains("core hex") { SERVO_AWG } else { MAIN_AWG }
}

pub(super) fn propose(document: &Document, devices: &[Device]) -> Proposal {
    let mut out = Proposal::default();
    let mut plan = Plan::new(document, devices, vec![]);
    let all = |role: Role| -> Vec<usize> { (0..devices.len()).filter(|i| devices[*i].role == role).collect() };
    let far = |a: usize, b: usize| length(sub(devices[a].center, devices[b].center));
    let (battery, switch, brain) = (all(Role::Battery).first().copied(), all(Role::MainBreaker).first().copied(), all(Role::Controller).first().copied());
    let hubs: Vec<usize> = brain.into_iter().chain(all(Role::Hub)).collect();
    for (found, role, key) in [(battery, Role::Battery, "rev-slim-battery"), (switch, Role::MainBreaker, SWITCH), (brain, Role::Controller, "rev-control-hub")] {
        if found.is_none() {
            out.missing.push(Missing { role, count: 1, key });
        }
    }
    let name = |i: usize| devices[i].name.clone();
    let main = (Some(MAIN_AWG), Some(FUSE));
    if let (Some(b), Some(s)) = (battery, switch) {
        plan.put("Battery".into(), WireKind::Power, (b, "XT30"), (s, "Battery"), main.0, main.1, None);
    }
    if let (Some(from), Some(h)) = (switch.or(battery), hubs.first()) {
        plan.put(format!("{} power", name(*h)), WireKind::Power, (from, if switch.is_some() { "Load" } else { "XT30" }), (*h, "Battery XT30"), main.0, main.1, None);
    }
    for w in hubs.windows(2) {
        plan.put(format!("{} power", name(w[1])), WireKind::Power, (w[0], "Battery XT30"), (w[1], "Battery XT30"), main.0, main.1, None);
        plan.put(format!("{} data", name(w[1])), WireKind::Signal, (w[0], "RS485"), (w[1], "RS485"), None, None, None);
    }
    let servo_hubs = all(Role::ServoHub);
    for s in &servo_hubs {
        // Its power comes from the battery and not from a hub (R608)
        if let Some(from) = switch.or(battery) {
            plan.put(format!("{} power", name(*s)), WireKind::Power, (from, if switch.is_some() { "Load" } else { "XT30" }), (*s, "Power"), main.0, main.1, None);
        }
        if let Some(b) = brain {
            plan.put(format!("{} data", name(*s)), WireKind::Signal, (b, "RS485"), (*s, "RS485"), None, None, None);
        }
    }

    // The nearest pairs first; a hub that is full gives the rest to the next one
    let share = |plan: &mut Plan, role: Role, kind: WireKind, hubs: &[usize], room: usize| -> (Vec<(usize, usize)>, usize) {
        let mut left: Vec<usize> = vec![room; hubs.len()];
        let mut open = all(role);
        let mut pairs = vec![];
        open.retain(|d| match plan.joined(kind, *d).and_then(|h| hubs.iter().position(|x| *x == h)) {
            Some(h) => { left[h] = left[h].saturating_sub(1); pairs.push((*d, hubs[h])); false }
            None => true,
        });
        while !open.is_empty() {
            let best = (0..open.len()).flat_map(|d| (0..hubs.len()).map(move |h| (d, h))).filter(|(_, h)| left[*h] > 0).min_by(|a, b| far(open[a.0], hubs[a.1]).total_cmp(&far(open[b.0], hubs[b.1])));
            let Some((d, h)) = best else { break };
            left[h] -= 1;
            pairs.push((open.remove(d), hubs[h]));
        }
        pairs.sort_unstable();
        (pairs, open.len())
    };
    let (motors, no_motor) = share(&mut plan, Role::Motor, WireKind::Power, &hubs, MOTORS);
    let places: Vec<usize> = hubs.iter().chain(&servo_hubs).copied().collect();
    let (servos, no_servo) = share(&mut plan, Role::Servo, WireKind::Signal, &places, SERVOS);
    for (m, h) in motors {
        plan.put(format!("{} power", name(m)), WireKind::Power, (h, "Motor JST-VH"), (m, "Motor (3.5 mm bullet)"), Some(motor_awg(&devices[m])), None, None);
        plan.put(format!("{} encoder", name(m)), WireKind::Signal, (h, "Encoder JST-PH 4-pin"), (m, "Encoder JST-XH 4-pin"), None, None, None);
    }
    for (s, h) in servos {
        plan.put(format!("{} servo cable", name(s)), WireKind::Signal, (h, "Servo"), (s, "Servo connector 3-pin"), Some(SERVO_AWG), None, None);
    }
    let more = no_motor.div_ceil(MOTORS).max(no_servo.div_ceil(SERVOS));
    if more > 0 && hubs.len() < 2 {
        out.missing.push(Missing { role: Role::Hub, count: 1, key: "rev-expansion-hub" });
    } else if more > 0 {
        out.notes.push(Note { code: "hub_full", items: hubs.iter().map(|h| devices[*h].end.instance).collect(), detail: (no_motor + no_servo).to_string() });
    }
    if let Some(b) = brain {
        for c in all(Role::Camera) {
            plan.put(format!("{}: USB", name(c)), WireKind::Network, (b, "USB"), (c, "USB"), None, None, None);
        }
        for i in all(Role::Input).into_iter().chain(all(Role::Encoder)) {
            plan.put(format!("{}: signal", name(i)), WireKind::Signal, (b, "Digital"), (i, "Signal"), None, None, None);
        }
    }
    out.wires = plan.wires;
    out
}
