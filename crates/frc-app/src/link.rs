//! Connection to a robot program that runs in the simulation of WPILib. The program has the extension "HALSim WebSockets
//! server", and this is the client. Each message has the type and the number of a device and its values:
//! https://github.com/wpilibsuite/allwpilib/blob/v2026.2.1/simulation/halsim_ws_core/doc/hardware_ws_api.md
//! The versions of 2026 and 2027 name some values differently; both are read here and both are sent.
//!
//! The physics runs in real time in a thread, because the program has its own clock.

use crate::lock;
use crate::sim::Running;
use frc_engine::sim::{Program, Sim, field::Alliance};
use serde::{Deserialize, Serialize};
use serde_json::{Map as Object, Value, json};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const ADDRESS: &str = "127.0.0.1:3300";
/// Counts for one turn, as in the examples of WPILib
const COUNTS: f64 = 4096.0;

/// A motor output of the program
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Out {
    /// Type and number, like "PWM/1"
    pub device: String,
    pub key: String,
    pub invert: bool,
}

/// A value that the program reads
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct In {
    pub device: String,
    pub key: String,
    /// Of the value for one turn of the output, or for one metre of a slider
    pub per_turn: f64,
    pub invert: bool,
}

impl Default for In {
    fn default() -> Self {
        In { device: String::new(), key: String::new(), per_turn: COUNTS, invert: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pair {
    pub motor: Option<Out>,
    pub sensor: Option<In>,
}

/// Which device of the program is which part of the robot
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Map {
    /// Front left, front right, back left, back right
    pub drive: [Pair; 4],
    pub steer: [Pair; 4],
    pub mechanisms: BTreeMap<String, Pair>,
    /// Degrees counter-clockwise; `per_turn` is 360
    pub gyro: Option<In>,
}

type Devices = BTreeMap<String, Object<String, Value>>;

#[derive(Default)]
struct Shared {
    status: &'static str,
    error: Option<String>,
    address: Option<String>,
    devices: Devices,
    received: u64,
    sent: u64,
    /// What the driver holds: axes, buttons and the direction pad
    pad: Value,
}

pub struct Link {
    shared: Mutex<Shared>,
    /// Without it the map is made from the devices
    pub map: Mutex<Option<Map>>,
    /// Number of the thread that may run; another number ends it
    run: AtomicU64,
}

impl Link {
    pub fn new(map: Option<Map>) -> Self {
        Link { shared: Default::default(), map: Mutex::new(map), run: AtomicU64::new(0) }
    }

    pub fn address(&self) -> Option<String> {
        lock(&self.shared).address.clone()
    }

    pub fn connected(&self) -> bool {
        lock(&self.shared).status == "connected"
    }

    pub fn stop(&self) {
        self.run.fetch_add(1, Ordering::SeqCst);
        *lock(&self.shared) = Shared::default();
    }

    /// `sim` gives the wheels and mechanisms for a map that nobody chose
    pub fn state(&self, sim: &Sim) -> Value {
        let own = lock(&self.map).clone();
        let s = lock(&self.shared);
        let chosen = own.is_some();
        let map = own.unwrap_or_else(|| for_robot(&s.devices, sim));
        let status = if s.status.is_empty() { "off" } else { s.status };
        json!({ "status": status, "error": s.error, "address": s.address, "devices": s.devices, "received": s.received, "sent": s.sent, "map": map, "chosen": chosen })
    }
}

pub fn person(r: &Running, pad: &Value) {
    if pad.is_object() {
        lock(&r.link.shared).pad = pad.clone();
    }
}

/// "PWM/10" comes after "PWM/9"
fn number(device: &str) -> (String, u64) {
    let digits = device.chars().rev().take_while(char::is_ascii_digit).count();
    let (name, n) = device.split_at(device.len() - digits);
    (name.into(), n.parse().unwrap_or(0))
}

/// Outputs and encoders in the usual order of the WPILib examples: a swerve program makes drive and steering of front left,
/// front right, back left and back right, a tank program makes the left side first and turns the right side around. Other
/// motors go to the mechanisms in their order.
fn automatic(devices: &Devices, swerve: bool, mechanisms: &[String]) -> Map {
    let on = |d: &Object<String, Value>| d.get("<init").is_none_or(|v| v != false);
    let sorted = |f: &dyn Fn(&str, &Object<String, Value>) -> Option<String>| {
        let mut all: Vec<(String, String)> = devices.iter().filter(|(_, d)| on(d)).filter_map(|(n, d)| Some((n.clone(), f(n, d)?))).collect();
        all.sort_by_key(|(n, _)| number(n));
        all
    };
    let motor = ["<speed", "<raw", "<percentOutput"];
    let motors = sorted(&|n, d| if n.starts_with("PWM/") || n.starts_with("CANMotor/") { motor.iter().find(|k| d.contains_key(**k)).map(|k| k.to_string()) } else { None });
    let encoders = sorted(&|n, d| {
        if n.starts_with("Encoder/") {
            return Some(">count".into());
        }
        (n.starts_with("CANEncoder/") && d.contains_key(">position")).then(|| ">position".into())
    });
    let out = |i: usize, invert: bool| motors.get(i).map(|(device, key)| Out { device: device.clone(), key: key.clone(), invert });
    let sensor = |i: usize, invert: bool| encoders.get(i).map(|(device, key)| In { device: device.clone(), key: key.clone(), per_turn: if key == ">count" { COUNTS } else { 1.0 }, invert });
    let mut map = Map::default();
    let (used, read);
    if swerve {
        (used, read) = (8, 8);
        for i in 0..4 {
            map.drive[i] = Pair { motor: out(2 * i, false), sensor: sensor(2 * i, false) };
            map.steer[i] = Pair { motor: out(2 * i + 1, false), sensor: sensor(2 * i + 1, false) };
        }
    } else {
        let each = if motors.len() >= 4 + mechanisms.len() || motors.len() == 4 { 2 } else { 1 };
        (used, read) = (2 * each, 2);
        for i in 0..4 {
            let right = i % 2;
            let nth = if each == 2 { right * 2 + i / 2 } else { right };
            map.drive[i] = Pair { motor: out(nth, right == 1), sensor: if i < 2 { sensor(right, false) } else { None } };
        }
    }
    for (i, id) in mechanisms.iter().enumerate() {
        map.mechanisms.insert(id.clone(), Pair { motor: out(used + i, false), sensor: sensor(read + i, false) });
    }
    map.gyro = devices.iter().find_map(|(name, d)| {
        let key = d.keys().find(|k| {
            let k = k.to_lowercase();
            k.contains("yaw") || k.ends_with("angle_z") || (name.starts_with("Gyro/") && k.ends_with("angle"))
        })?;
        // A navX counts clockwise
        Some(In { device: name.clone(), key: key.clone(), per_turn: 360.0, invert: name.to_lowercase().contains("navx") })
    });
    map
}

fn for_robot(devices: &Devices, sim: &Sim) -> Map {
    let ids: Vec<String> = sim.mechanisms().iter().map(|m| m.spec.id.clone()).collect();
    automatic(devices, sim.setup.robot.steer.is_some(), &ids)
}

/// From -1 to 1
fn output(devices: &Devices, out: Option<&Out>) -> f64 {
    let Some(o) = out else { return 0.0 };
    let Some(v) = devices.get(&o.device).and_then(|d| d.get(&o.key)).and_then(Value::as_f64) else { return 0.0 };
    // 2027 has only the length of the pulse in µs; 0 is no pulse, 1500 stops
    let v = if o.key != "<raw" { v } else if v == 0.0 { 0.0 } else { (v - 1500.0) / 500.0 };
    v.clamp(-1.0, 1.0) * if o.invert { -1.0 } else { 1.0 }
}

fn program(devices: &Devices, map: &Map) -> Program {
    let wheels = [0, 1, 2, 3].map(|i| [output(devices, map.drive[i].motor.as_ref()), output(devices, map.steer[i].motor.as_ref())]);
    Program { wheels, mechanisms: map.mechanisms.iter().map(|(id, p)| (id.clone(), output(devices, p.motor.as_ref()))).collect() }
}

fn message(device: &str, data: Value) -> Value {
    let (kind, id) = device.split_once('/').unwrap_or((device, ""));
    json!({ "type": kind, "device": id, "data": data })
}

/// `at` and `speed` in turns
fn sensor(out: &mut Vec<Value>, s: Option<&In>, at: f64, speed: f64) {
    let Some(s) = s.filter(|s| !s.device.is_empty()) else { return };
    let k = s.per_turn * if s.invert { -1.0 } else { 1.0 };
    if s.key == ">count" {
        // The program calculates the speed from the time between two counts and its own distance for a count
        let rate = speed * k;
        let period = if rate.abs() < 0.01 { 1e9 } else { 1.0 / rate };
        out.push(message(&s.device, json!({ ">count": (at * k).round() as i64, ">period": period })));
        return;
    }
    let mut data = Object::new();
    data.insert(s.key.clone(), json!(at * k));
    let velocity = s.key.replace("position", "velocity").replace("Position", "Velocity");
    if velocity != s.key {
        data.insert(velocity, json!(speed * k));
    }
    out.push(message(&s.device, Value::Object(data)));
}

fn sensors(map: &Map, sim: &Sim) -> Vec<Value> {
    let mut out = vec![];
    let round = TAU * sim.setup.robot.wheel_radius;
    for (i, w) in sim.wheels().iter().enumerate() {
        sensor(&mut out, map.drive[i].sensor.as_ref(), w.way / round, w.speed / round);
        sensor(&mut out, map.steer[i].sensor.as_ref(), w.angle / TAU, w.turning / TAU);
    }
    for m in sim.mechanisms() {
        let turn = if m.spins() || m.spec.arm > 0.0 { TAU } else { 1.0 };
        sensor(&mut out, map.mechanisms.get(&m.spec.id).and_then(|p| p.sensor.as_ref()), m.at / turn, m.speed / turn);
    }
    let ([_, _, yaw], [_, _, rate]) = sim.gyro();
    if let Some(g) = &map.gyro {
        let k = g.per_turn / TAU * if g.invert { -1.0 } else { 1.0 };
        let mut data = Object::new();
        data.insert(g.key.clone(), json!(yaw * k));
        let other = g.key.replace("angle", "rate");
        if other != g.key {
            data.insert(other, json!(rate * k));
        }
        out.push(message(&g.device, Value::Object(data)));
    }
    // The type is RoboRIO in 2026 and Systemcore in the newest versions of 2027
    for kind in ["RoboRIO", "Systemcore"] {
        out.push(message(kind, json!({ ">vin_voltage": sim.battery() })));
    }
    out
}

/// What a driver station sends
fn station(sim: &Sim, pad: &Value, new: bool) -> Vec<Value> {
    let (enabled, auto) = (sim.enabled(), sim.autonomous());
    let list = |k: &str| pad[k].as_array().cloned().unwrap_or_default();
    // Degrees in 2026; bits for up, right, down and left in 2027
    let pov = pad["pov"].as_i64().unwrap_or(-1);
    let pov = if !new { pov } else if pov < 0 { 0 } else { [1, 3, 2, 6, 4, 12, 8, 9][(pov / 45 % 8) as usize] };
    // The window gives the order of the browsers: left X, left Y, right X, right Y, left and right trigger; buttons A B X Y,
    // bumpers, triggers, back, start, sticks, direction pad, guide. The programs use `Gamepad` in 2027 and `XboxController`
    // in 2026: https://github.com/wpilibsuite/allwpilib/blob/v2027.0.0-alpha-8/wpilibj/src/main/java/org/wpilib/driverstation/Gamepad.java
    let (axis, button) = (list("axes"), list("buttons"));
    let axes: Vec<f64> = (if new { [0, 1, 2, 3, 4, 5] } else { [0, 1, 4, 5, 2, 3] }).iter().map(|i| axis.get(*i).and_then(Value::as_f64).unwrap_or(0.0).clamp(-1.0, 1.0)).collect();
    let order: &[usize] = if new { &[0, 1, 2, 3, 8, 16, 9, 10, 11, 4, 5, 12, 13, 14, 15] } else { &[0, 1, 2, 3, 4, 5, 8, 9, 10, 11] };
    let buttons: Vec<bool> = order.iter().map(|i| button.get(*i).is_some_and(|v| v == true)).collect();
    let alliance = if sim.setup.alliance == Alliance::Red { "red1" } else { "blue1" };
    vec![
        message("Joystick/0", json!({ ">axes": axes, ">buttons": buttons, ">povs": [pov] })),
        message("DriverStation", json!({
            ">ds": true, ">enabled": enabled, ">autonomous": auto, ">test": false, ">robotMode": if auto { 1 } else { 2 }, ">estop": false, ">fms": false, ">station": alliance,
            ">match_time": sim.clock(), ">new_data": true,
        })),
    ]
}

// ---- WebSocket, RFC 6455 --------------------------------------------------------------------------------------------------

struct Socket {
    stream: TcpStream,
    left: Vec<u8>,
    whole: Vec<u8>,
    /// For the masks of our frames; the standard wants them against old proxies, and this connection has none
    mask: u32,
}

impl Socket {
    fn open(address: &str) -> Result<Socket, String> {
        let address = address.trim().trim_start_matches("ws://");
        let (host, path) = address.split_once('/').unwrap_or((address, "wpilibws"));
        let host = if host.contains(':') { host.to_string() } else { format!("{host}:3300") };
        let to = host.to_socket_addrs().map_err(|e| format!("{host}: {e}"))?.next().ok_or("the address has no computer")?;
        let mut stream = TcpStream::connect_timeout(&to, Duration::from_secs(2)).map_err(|e| format!("{host}: {e}"))?;
        let set = |s: &TcpStream| s.set_nodelay(true).and_then(|()| s.set_read_timeout(Some(Duration::from_secs(2)))).and_then(|()| s.set_write_timeout(Some(Duration::from_secs(2))));
        set(&stream).map_err(|e| e.to_string())?;
        let ask = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: ZnJjZGVzaWduIHNpbXVsYQ==\r\nSec-WebSocket-Version: 13\r\n\r\n");
        stream.write_all(ask.as_bytes()).map_err(|e| e.to_string())?;
        let mut head = vec![];
        let mut one = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > 8192 || stream.read(&mut one).map_err(|e| format!("no answer: {e}"))? == 0 {
                return Err("the program closed the connection".into());
            }
            head.push(one[0]);
        }
        let first = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_string();
        if !first.contains(" 101") {
            return Err(format!("the program answered {first:?}"));
        }
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(Socket { stream, left: vec![], whole: vec![], mask: 0x5bd1_e995 })
    }

    fn send(&mut self, kind: u8, data: &[u8]) -> Result<(), String> {
        let mut out = vec![0x80 | kind];
        match data.len() {
            n @ 0..126 => out.push(0x80 | n as u8),
            n @ 126..65536 => {
                out.push(0x80 | 126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(0x80 | 127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        self.mask = self.mask.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mask = self.mask.to_be_bytes();
        out.extend(mask);
        out.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        let started = Instant::now();
        let mut rest = &out[..];
        while !rest.is_empty() {
            match self.stream.write(rest) {
                Ok(0) => return Err("the program closed the connection".into()),
                Ok(n) => rest = &rest[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock && started.elapsed().as_secs() < 2 => std::thread::sleep(Duration::from_micros(200)),
                Err(e) => return Err(ended(e)),
            }
        }
        Ok(())
    }

    /// Texts that came since the last call
    fn receive(&mut self) -> Result<Vec<Vec<u8>>, String> {
        let mut part = [0u8; 16384];
        loop {
            match self.stream.read(&mut part) {
                Ok(0) => return Err("the robot program ended".into()),
                Ok(n) => self.left.extend(&part[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(ended(e)),
            }
            if self.left.len() > 16 << 20 {
                return Err("the message is too long".into());
            }
        }
        let mut out = vec![];
        let mut at = 0;
        while let Some((first, last, data, next)) = frame(&self.left, at) {
            at = next;
            match first {
                8 => return Err("the robot program closed the connection".into()),
                9 => self.send(10, &data)?,
                0..=2 => {
                    self.whole.extend(data);
                    if last {
                        out.push(std::mem::take(&mut self.whole));
                    }
                }
                _ => {}
            }
        }
        self.left.drain(..at);
        Ok(out)
    }
}

/// A program that ends does not say goodbye
fn ended(e: std::io::Error) -> String {
    match e.kind() {
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe | ErrorKind::ConnectionAborted => "the robot program ended".into(),
        _ => e.to_string(),
    }
}

/// Kind, end of the message, data and the start of the next frame, when the whole frame is there
fn frame(bytes: &[u8], at: usize) -> Option<(u8, bool, Vec<u8>, usize)> {
    let b = bytes.get(at..)?;
    let (head, size) = (*b.first()?, *b.get(1)?);
    let (mut start, size, masked) = (2, size & 0x7f, size & 0x80 != 0);
    let long = |n: usize| Some(b.get(2..2 + n)?.iter().fold(0usize, |v, b| v << 8 | *b as usize));
    let size = match size {
        126 => { start += 2; long(2)? }
        127 => { start += 8; long(8)? }
        n => n as usize,
    };
    let mask = if masked { start += 4; b.get(start - 4..start)? } else { &[0; 4] };
    let data = b.get(start..start.checked_add(size)?)?;
    Some((head & 0x0f, head & 0x80 != 0, data.iter().enumerate().map(|(i, v)| v ^ mask[i % 4]).collect(), at + start + size))
}

// ---- the thread --------------------------------------------------------------------------------------------------------------

/// Connects and runs the simulation in real time until the program ends, another connection starts or the simulation stops
pub fn start(r: &Arc<Running>, address: &str) {
    r.link.stop();
    let me = r.link.run.load(Ordering::SeqCst);
    *lock(&r.link.shared) = Shared { status: "connecting", address: Some(address.into()), ..Default::default() };
    let (weak, address) = (Arc::downgrade(r), address.to_string());
    std::thread::spawn(move || {
        let socket = Socket::open(&address);
        let end = |text: String| {
            if let Some(r) = weak.upgrade().filter(|r| r.link.run.load(Ordering::SeqCst) == me) {
                let mut s = lock(&r.link.shared);
                (s.status, s.error) = ("off", Some(text));
                drop(s);
                lock(&r.sim).program = None;
            }
        };
        let mut socket = match socket {
            Ok(s) => s,
            Err(e) => return end(e),
        };
        if let Some(r) = weak.upgrade().filter(|r| r.link.run.load(Ordering::SeqCst) == me) {
            lock(&r.link.shared).status = "connected";
        }
        let (mut last, mut turn) = (Instant::now(), 0u32);
        loop {
            let Some(r) = weak.upgrade().filter(|r| r.link.run.load(Ordering::SeqCst) == me) else { break };
            if let Err(e) = exchange(&r, &mut socket, &mut last, turn) {
                return end(e);
            }
            drop(r);
            turn = turn.wrapping_add(1);
            std::thread::sleep(Duration::from_millis(4));
        }
        if let Some(r) = weak.upgrade().filter(|r| r.link.address().is_none()) {
            lock(&r.sim).program = None;
        }
        let _ = socket.send(8, &1000u16.to_be_bytes());
    });
}

fn exchange(r: &Arc<Running>, socket: &mut Socket, last: &mut Instant, turn: u32) -> Result<(), String> {
    let messages = socket.receive()?;
    let (devices, pad) = {
        let mut s = lock(&r.link.shared);
        for m in &messages {
            let Ok(m) = serde_json::from_slice::<Value>(m) else { continue };
            let (Some(kind), Some(data)) = (m["type"].as_str(), m["data"].as_object()) else { continue };
            let id = m["device"].as_str().unwrap_or_default();
            let name = if id.is_empty() { kind.to_string() } else { format!("{kind}/{id}") };
            if s.devices.len() < 5000 || s.devices.contains_key(&name) {
                s.devices.entry(name).or_default().extend(data.clone());
            }
            s.received += 1;
        }
        (s.devices.clone(), s.pad.clone())
    };
    let mut sim = lock(&r.sim);
    let map = lock(&r.link.map).clone().unwrap_or_else(|| for_robot(&devices, &sim));
    sim.program = Some(program(&devices, &map));
    let input = lock(&r.input).clone();
    sim.step(&input, last.elapsed().as_secs_f64());
    *last = Instant::now();
    let mut out = vec![];
    if turn.is_multiple_of(2) {
        out = sensors(&map, &sim);
    }
    if turn.is_multiple_of(4) {
        let new = devices.iter().any(|(n, d)| n.starts_with("PWM/") && d.contains_key("<raw") && !d.contains_key("<speed")) || devices.contains_key("Systemcore");
        out.extend(station(&sim, &pad, new));
    }
    drop(sim);
    let sent = out.len() as u64;
    for m in out {
        socket.send(1, m.to_string().as_bytes())?;
    }
    lock(&r.link.shared).sent += sent;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn devices(pwm: usize, encoders: usize) -> Devices {
        let make = |kind: &str, n: usize, key: &str| (format!("{kind}/{n}"), json!({ "<init": true, key: 0.0 }).as_object().unwrap().clone());
        (0..pwm).map(|n| make("PWM", n, "<speed")).chain((0..encoders).map(|n| make("Encoder", n, ">count"))).collect()
    }

    #[test]
    fn outputs_go_to_the_wheels_first_and_then_to_the_mechanisms() {
        let ids = ["arm".to_string()];
        let m = automatic(&devices(12, 9), true, &ids);
        let name = |p: &Pair| p.motor.as_ref().unwrap().device.clone();
        assert_eq!((name(&m.drive[3]), name(&m.steer[3]), name(&m.mechanisms["arm"])), ("PWM/6".into(), "PWM/7".into(), "PWM/8".into()));
        assert_eq!(m.mechanisms["arm"].sensor.as_ref().unwrap().device, "Encoder/8");
        let tank = automatic(&devices(5, 3), false, &ids);
        assert_eq!([0, 1, 2, 3].map(|i| name(&tank.drive[i])), ["PWM/0", "PWM/2", "PWM/1", "PWM/3"]);
        assert!(tank.drive[1].motor.as_ref().unwrap().invert && !tank.drive[0].motor.as_ref().unwrap().invert);
        assert_eq!(name(&tank.mechanisms["arm"]), "PWM/4");
        let small = automatic(&devices(2, 2), false, &[]);
        assert_eq!([0, 1, 2, 3].map(|i| name(&small.drive[i])), ["PWM/0", "PWM/1", "PWM/0", "PWM/1"]);
    }

    #[test]
    fn pulses_of_2027_and_speeds_of_2026_are_the_same_output() {
        let d: Devices = [("PWM/1".to_string(), json!({ "<raw": 1750 }).as_object().unwrap().clone()), ("PWM/2".to_string(), json!({ "<speed": 0.5 }).as_object().unwrap().clone())].into();
        let out = |device: &str, key: &str, invert| output(&d, Some(&Out { device: device.into(), key: key.into(), invert }));
        assert_eq!((out("PWM/1", "<raw", false), out("PWM/2", "<speed", true), out("PWM/3", "<raw", false)), (0.5, -0.5, 0.0));
    }

    #[test]
    fn an_encoder_gives_counts_and_the_time_between_them() {
        let mut out = vec![];
        let s = In { device: "Encoder/3".into(), key: ">count".into(), per_turn: 4096.0, invert: true };
        sensor(&mut out, Some(&s), 2.5, 0.5);
        assert_eq!((&out[0]["type"], &out[0]["device"], &out[0]["data"][">count"]), (&json!("Encoder"), &json!("3"), &json!(-10240)));
        assert!((out[0]["data"][">period"].as_f64().unwrap() + 1.0 / 2048.0).abs() < 1e-12);
    }

    #[test]
    fn frames_are_read_when_they_are_complete() {
        let long = [vec![0x81, 126, 1, 0], vec![b'a'; 256]].concat();
        assert!(frame(&long[..200], 0).is_none());
        let (kind, last, data, next) = frame(&long, 0).unwrap();
        assert_eq!((kind, last, data.len(), next), (1, true, 256, 260));
        assert_eq!(frame(&[0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58], 0).unwrap().2, b"Hello", "the example of RFC 6455");
    }
}
