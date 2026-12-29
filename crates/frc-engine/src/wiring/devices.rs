//! The electrical devices of a robot, found from the library data and, for parts of the team, from the names.

use crate::library::Component;
use crate::scene::{Leaf, Origin, Scene};
use crate::Library;
use frc_geometry::Body;
use frc_model::math::{Vec3, add, length, scale, sub};
use frc_model::{Document, Electrical, Id, MechanismKind, Transform, WireEnd};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Battery,
    /// In FTC the main power switch
    MainBreaker,
    Distribution,
    /// roboRIO, Systemcore or a Control Hub
    Controller,
    /// Expansion Hub of FTC
    Hub,
    Radio,
    SignalLight,
    MotorController,
    Motor,
    Module,
    Pneumatics,
    Compressor,
    /// Gives another CAN bus
    CanBridge,
    /// Splits one channel into small ones
    PowerModule,
    ServoHub,
    Servo,
    Lights,
    Camera,
    /// Small device that gets power
    Sensor,
    /// Encoder without CAN
    Encoder,
    /// Switch or another small input without CAN
    Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Drive {
    /// The motor has its own controller
    Integrated,
    Brushless,
    Brushed,
    /// The controller sits on the motor and needs no wire to it
    Docked,
}

#[derive(Clone, Debug, Serialize)]
pub struct Device {
    #[serde(skip)]
    pub leaf: usize,
    /// Without a port
    #[serde(flatten)]
    pub end: WireEnd,
    pub name: String,
    pub role: Role,
    pub can: bool,
    /// Of a motor, or of the two motors in a swerve module
    pub drive: Option<Drive>,
    #[serde(skip)]
    pub key: String,
    /// Names and numbers of the product, in small letters
    #[serde(skip)]
    pub what: String,
    #[serde(skip)]
    pub center: Vec3,
    /// Of the item in the robot
    #[serde(skip)]
    pub place: Transform,
    #[serde(skip)]
    pub set: Electrical,
}

/// Small letters without the marks of Turkish
fn plain(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| *c != '\u{307}').map(|c| match c { 'ı' => 'i', 'ü' => 'u', 'ö' => 'o', 'ş' => 's', 'ç' => 'c', 'ğ' => 'g', '_' => ' ', c => c }).collect()
}

/// Things that hold or join a device and are not the device
const NOT_A_DEVICE: &[&str] = &[
    "holder", "mount", "bracket", "plate", "adapt", "connector", "plug", "cable", "spacer", "gear", "pulley", "cover", "strap", "tray", "clamp", "yuva", "tutucu", "braket", "plaka",
    "fis", "kablo", "disli", "kasnak", "kapak", "kayis", "somun", "screw", "bolt", "vida", "shaft", "saft",
];

/// The first line with a word in the name wins
const NAMES: &[(Role, bool, &[&str])] = &[
    (Role::MainBreaker, false, &["main breaker", "cb185", "cb285", "ana sigorta", "120 a breaker", "120a breaker", "power switch", "main switch", "ana salter", "rev-31-1387", "3103-0005-0001"]),
    (Role::Battery, false, &["battery", "batarya", "aku", "es17-12"]),
    (Role::PowerModule, false, &["mini power module"]),
    (Role::Distribution, true, &["power distribution hub", "pdh", "powerhub"]),
    (Role::Distribution, false, &["pdp 2", "distribution panel 2"]),
    (Role::Distribution, true, &["power distribution", "pdp", "guc dagitim", "ampd"]),
    (Role::Hub, false, &["expansion hub"]),
    (Role::Controller, false, &["control hub"]),
    (Role::Controller, true, &["roborio", "systemcore", "robot controller"]),
    (Role::Radio, false, &["vh-109", "robot radio"]),
    (Role::SignalLight, false, &["signal light", "855pb", "rsl"]),
    (Role::CanBridge, true, &["canivore"]),
    (Role::Pneumatics, true, &["pneumatic hub", "pneumatics control module"]),
    (Role::Compressor, false, &["compressor", "kompresor"]),
    (Role::ServoHub, true, &["servo hub"]),
    (Role::Lights, true, &["candle"]),
    (Role::Camera, false, &["limelight", "camera", "kamera"]),
    (Role::Sensor, true, &["cancoder", "canrange", "pigeon", "can encoder"]),
    (Role::Encoder, false, &["encoder"]),
    (Role::Input, false, &["limit switch", "color sensor", "proximity", "beam break", "navx"]),
];

const MOTORS: &[(Drive, &[&str])] = &[
    (Drive::Integrated, &["kraken", "falcon 500", "talon fx "]),
    (Drive::Docked, &["vortex"]),
    (Drive::Brushless, &["neo", "minion", "pulsar"]),
    (Drive::Brushed, &["cim", "775", "bag motor", "redline", "yellow jacket", "hd hex", "core hex", "neverest", "torquenado"]),
];

fn drive(text: &str) -> Option<Drive> {
    MOTORS.iter().find(|(_, words)| words.iter().any(|w| text.contains(w))).map(|(d, _)| *d)
}

/// Of a component with documented ports
fn motor_of(c: &Component) -> Option<Drive> {
    // The file of a Vortex often has the SPARK Flex on it
    if c.cad.as_ref().is_some_and(|f| plain(&f.file_name).contains("flex")) {
        return Some(Drive::Integrated);
    }
    let port = |kind: &str| c.ports.iter().find(|p| p["type"] == kind);
    if port("power_in").is_some() {
        return Some(Drive::Integrated);
    }
    let Some(phase) = port("motor_phase") else { return drive(&plain(&format!("{} {}", c.id, c.name))) };
    Some(match phase["count"].as_u64() {
        Some(3) => Drive::Brushless,
        _ if phase.to_string().contains("dock") => Drive::Docked,
        _ => Drive::Brushed,
    })
}

fn words(name: &str, c: Option<&Component>) -> String {
    c.map_or_else(|| plain(name), |c| plain(&format!("{} {} {}", c.id, c.name, c.part_number.as_deref().unwrap_or(""))))
}

/// Role, on the CAN bus, and how the motor is connected
fn role(name: &str, c: Option<&Component>) -> Option<(Role, bool, Option<Drive>)> {
    let text = words(name, c);
    match c.map(|c| &*c.category) {
        Some("motor") if c.is_some_and(|c| !c.ports.is_empty() && c.ports.iter().all(|p| p["type"] == "pwm")) || (text.contains("servo") && drive(&text).is_none()) => {
            return Some((Role::Servo, false, None));
        }
        Some("motor") => {
            let d = motor_of(c?)?;
            return Some((Role::Motor, d == Drive::Integrated, Some(d)));
        }
        Some("motor_controller") => return Some((Role::MotorController, true, None)),
        // The motor can also be in the name of the item in the robot
        Some("swerve_module") => return Some((Role::Module, false, drive(&text).or_else(|| drive(&plain(name))))),
        Some("power" | "electronics" | "sensor" | "pneumatics") | None => {}
        Some(_) => return None,
    }
    // The documented parts of the library never hold something else
    if c.is_none_or(|c| c.ports.is_empty()) && NOT_A_DEVICE.iter().any(|w| text.contains(w)) {
        return None;
    }
    let whole = |word: &str| text.match_indices(word).any(|(i, _)| {
        let letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
        word.len() > 4 || (!letter(text[..i].chars().next_back()) && !letter(text[i + word.len()..].chars().next()))
    });
    if let Some((r, can, _)) = NAMES.iter().find(|(_, _, words)| words.iter().any(|w| whole(w))) {
        return Some((*r, *can, None));
    }
    let c = match c {
        Some(c) => c,
        // Only the full names of motors, because "neo" can be a part of many words
        None if ["kraken x60", "kraken x44", "neo vortex", "neo 550", "neo v1", "neo 2", "falcon 500"].iter().any(|w| text.contains(w)) => {
            let d = drive(&text)?;
            return Some((Role::Motor, d == Drive::Integrated, Some(d)));
        }
        None if ["spark max", "spark flex", "talon srx", "talon fxs", "victor spx", "thrifty nova"].iter().any(|w| text.contains(w)) => return Some((Role::MotorController, true, None)),
        None => return None,
    };
    c.is_can_device().then_some((Role::Sensor, true, None))
}

pub(crate) fn middle(leaf: &Leaf, body: Option<&Body>) -> Vec3 {
    leaf.transform.point(body.map_or([0.0; 3], |b| scale(add(b.solid.low, b.solid.high), 0.5)))
}

/// Hidden devices count too; the person can hide them for a better view
pub fn find(document: &Document, library: &Library, scene: &Scene, bodies: &[Option<Arc<Body>>]) -> Vec<Device> {
    let mut uses: HashMap<Id, usize> = HashMap::new();
    for l in &scene.leaves {
        l.path.last().map(|id| *uses.entry(*id).or_default() += 1);
    }
    let instances: HashMap<Id, _> = document.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| (i.id, i))).collect();
    let mut out: Vec<Device> = vec![];
    for (n, leaf) in scene.leaves.iter().enumerate() {
        let Some((&id, outer)) = leaf.path.split_last() else { continue };
        let (c, key) = match &scene.shapes[leaf.shape].origin {
            Origin::Component(k) => (library.get(k), k.clone()),
            Origin::Part(_) => (None, String::new()),
            Origin::Missing(_) => continue,
        };
        let Some((role, can, drive)) = role(&leaf.name, c) else { continue };
        let twice = uses[&id] > 1;
        // The name of the use, because all uses have the same inner name
        let name = match outer.last().and_then(|o| instances.get(o)).filter(|_| twice) {
            Some(o) => format!("{} {}", o.name, leaf.name),
            None => leaf.name.clone(),
        };
        out.push(Device {
            leaf: n, end: WireEnd { instance: id, port: String::new(), path: if twice { outer.to_vec() } else { vec![] } }, name, role, can, drive, key, what: words(&leaf.name, c),
            center: middle(leaf, bodies[leaf.shape].as_deref()), place: leaf.transform, set: instances.get(&id).and_then(|i| i.electrical.clone()).unwrap_or_default(),
        });
    }
    // A module without a motor in its name has the one of the drivetrain
    let of_drivetrain = document.mechanisms.iter().find(|m| matches!(m.kind, MechanismKind::Drivetrain { .. })).and_then(|m| motor_of(library.get(&m.motor)?));
    for d in out.iter_mut().filter(|d| d.role == Role::Module) {
        d.drive = d.drive.or(of_drivetrain);
        // On the bus if its motors are
        d.can = d.drive == Some(Drive::Integrated);
    }
    out
}

impl Device {
    pub fn is_control_hub(&self) -> bool {
        self.role == Role::Controller && self.what.contains("control hub")
    }
}

/// The hubs of FTC do the work of the power distribution
pub fn is_ftc(devices: &[Device]) -> bool {
    devices.iter().any(|d| d.is_control_hub() || d.role == Role::Hub) && !devices.iter().any(|d| d.role == Role::Distribution)
}

/// The robots of a project, each with its devices. A rule allows one power distribution (R609 of FRC 2026) and one robot controller
/// (R701 of FTC), so a project with more than one of both has more robots that stand beside each other. A device belongs to the nearest.
pub fn robots(devices: &[Device]) -> Vec<Vec<usize>> {
    let of = |role: Role| -> Vec<usize> { (0..devices.len()).filter(|i| devices[*i].role == role).collect() };
    let (power, brains, batteries) = (of(Role::Distribution), of(Role::Controller), of(Role::Battery));
    let middles = match (power.len(), brains.len(), batteries.len()) {
        (2.., 2.., _) | (2.., _, 2..) => &power,
        (0, 2.., 2..) => &brains,
        _ => return vec![(0..devices.len()).collect()],
    };
    let mut out = vec![vec![]; middles.len()];
    for (i, d) in devices.iter().enumerate() {
        let far = |m: usize| length(sub(devices[m].center, d.center));
        let near = (0..middles.len()).min_by(|a, b| far(middles[*a]).total_cmp(&far(middles[*b]))).unwrap_or(0);
        out[near].push(i);
    }
    out
}

/// Loads and limits of the channels of a power distribution
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// Channel and the largest breaker
    pub channels: Vec<(u8, f64)>,
    /// Can be switched off by the program, so it is not for the robot controller and the radio (R615, R616 of 2026)
    pub switched: Option<u8>,
    /// Own terminals with a 10 A fuse for the robot controller
    pub controller: bool,
    /// The maker documents the numbers
    pub numbered: bool,
    pub can: bool,
}

/// Numbers: PDH docs.wpilib.org (introduction to robot wiring: 20 to 22 are not switched) and
/// docs.revrobotics.com/ion-control/pdh/overview; PDP ctre.download "PDP User's Guide" 1.1 and 1.2; PDP 2.0 the label
/// in its CAD file. For the PowerHub no numbers were found, so they count from 0.
pub fn panel(d: &Device) -> Panel {
    let all = |list: &[(std::ops::Range<u8>, f64)]| list.iter().flat_map(|(r, a)| r.clone().map(|n| (n, *a))).collect::<Vec<_>>();
    let has = |words: &[&str]| words.iter().any(|w| d.what.contains(w));
    if has(&["pdh", "distribution hub"]) {
        Panel { channels: all(&[(0..20, 40.0), (20..24, 15.0)]), switched: Some(23), controller: false, numbered: true, can: true }
    } else if has(&["powerhub", "pdp-2", "pdp 2", "panel 2"]) || !has(&["pdp", "distribution panel"]) {
        Panel { channels: all(&[(0..24, 40.0)]), switched: None, controller: false, numbered: has(&["pdp-2", "pdp 2", "panel 2"]), can: has(&["powerhub"]) }
    } else {
        Panel { channels: all(&[(0..4, 40.0), (12..16, 40.0), (4..12, 30.0)]), switched: None, controller: true, numbered: true, can: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_from_the_library_and_from_names() {
        let library = Library::builtin();
        let of = |key: &str| role("", library.get(key)).map(|(r, can, d)| (r, can, d));
        for (key, want) in [
            ("mk-es17-12", (Role::Battery, false, None)),
            ("bussmann-cb285-120", (Role::MainBreaker, false, None)),
            ("rev-pdh", (Role::Distribution, true, None)),
            ("ctre-pdp", (Role::Distribution, true, None)),
            ("ctre-pdp-2", (Role::Distribution, false, None)),
            ("ttb-powerhub", (Role::Distribution, true, None)),
            ("rev-mpm", (Role::PowerModule, false, None)),
            ("ni-roborio-2", (Role::Controller, true, None)),
            ("limelight-systemcore", (Role::Controller, true, None)),
            ("vivid-vh-109", (Role::Radio, false, None)),
            ("allen-bradley-rsl-855pb", (Role::SignalLight, false, None)),
            ("rev-spark-max", (Role::MotorController, true, None)),
            ("wcp-kraken-x60", (Role::Motor, true, Some(Drive::Integrated))),
            ("rev-neo-v1-1", (Role::Motor, false, Some(Drive::Brushless))),
            ("rev-neo-vortex", (Role::Motor, false, Some(Drive::Docked))),
            ("cim", (Role::Motor, false, Some(Drive::Brushed))),
            ("ctre-pigeon-2", (Role::Sensor, true, None)),
            ("rev-through-bore-encoder-v2", (Role::Encoder, false, None)),
            ("ttb-through-bore-encoder", (Role::Sensor, true, None)),
            ("rev-pneumatic-hub", (Role::Pneumatics, true, None)),
            ("ctre-pcm", (Role::Pneumatics, true, None)),
            ("viair-90c", (Role::Compressor, false, None)),
            ("limelight-4", (Role::Camera, false, None)),
            ("rev-servo-hub", (Role::ServoHub, true, None)),
            ("rev-control-hub", (Role::Controller, false, None)),
            ("rev-expansion-hub", (Role::Hub, false, None)),
            ("rev-slim-battery", (Role::Battery, false, None)),
            ("gobilda-5203-312", (Role::Motor, false, Some(Drive::Brushed))),
            ("rev-core-hex", (Role::Motor, false, Some(Drive::Brushed))),
            ("gobilda-servo-2000-torque", (Role::Servo, false, None)),
        ] {
            assert_eq!(of(key), Some(want), "{key}");
        }
        assert_eq!(role("MAXSwerve modülü 3 in (NEO motorlu) 1", library.get("rev-maxswerve")).map(|r| r.2), Some(Some(Drive::Brushless)));
        assert_eq!(of("rev-radio-power-module"), None);
        let named = |name: &str| role(name, None).map(|r| r.0);
        assert_eq!(named("MK ES17-12 akü"), Some(Role::Battery));
        assert_eq!(named("Ana sigorta 120 A"), Some(Role::MainBreaker));
        assert_eq!(named("Kraken X60 #3"), Some(Role::Motor));
        assert_eq!(named("Ana şalter"), Some(Role::MainBreaker));
        for name in ["Yatay akü yuvası", "Akü fişi SB50", "Battery holder", "Kraken X60 plate", "Side rail 2x1", "Corsl", "Neoprene pad"] {
            assert_eq!(named(name), None, "{name}");
        }
    }
}
