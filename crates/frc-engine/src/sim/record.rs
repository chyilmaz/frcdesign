//! Everything that happened, to play again and to export

use super::wpilog::Log;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fmt::Write;

/// 50 pictures each second for six minutes: a match with time to spare. Older ones go away.
const LONGEST: usize = 18_000;

struct Frame {
    t: f64,
    /// The state as text; it is small and is read only when somebody wants it
    state: String,
    /// Places of the pieces in mm
    pieces: Vec<[i16; 3]>,
}

#[derive(Default)]
pub struct Recording {
    frames: VecDeque<Frame>,
}

impl Recording {
    pub fn add(&mut self, state: Value, pieces: &[[f32; 3]]) {
        let pieces = pieces.iter().map(|p| p.map(|v| (v * 1000.0).round() as i16)).collect();
        self.frames.push_back(Frame { t: state["t"].as_f64().unwrap_or(0.0), state: state.to_string(), pieces });
        if self.frames.len() > LONGEST {
            self.frames.pop_front();
        }
    }

    /// First and last time
    pub fn span(&self) -> [f64; 2] {
        [self.frames.front(), self.frames.back()].map(|f| f.map_or(0.0, |f| f.t))
    }

    fn state(f: &Frame) -> Value {
        serde_json::from_str(&f.state).unwrap_or(Value::Null)
    }

    /// The state at a time and the places of the pieces
    pub fn at(&self, t: f64) -> Option<(Value, Vec<[f32; 3]>)> {
        let i = self.frames.partition_point(|f| f.t < t).min(self.frames.len().checked_sub(1)?);
        let f = &self.frames[i];
        Some((Self::state(f), f.pieces.iter().map(|p| p.map(|v| v as f32 / 1000.0)).collect()))
    }

    /// Lines for a chart, at most `most` points each. Names: see [`columns`].
    pub fn series(&self, most: usize) -> Value {
        let every = self.frames.len().div_ceil(most.max(1)).max(1);
        let mut names: Vec<String> = vec![];
        let mut lines: Vec<Vec<Value>> = vec![];
        for f in self.frames.iter().step_by(every) {
            let row = columns(&Self::state(f));
            if names.is_empty() {
                names = row.iter().map(|c| c.0.clone()).collect();
                lines = vec![vec![]; names.len()];
            }
            for (line, (_, v)) in lines.iter_mut().zip(row) {
                line.push(v);
            }
        }
        json!({ "names": names, "lines": lines })
    }

    pub fn csv(&self) -> String {
        let mut out = String::new();
        for f in &self.frames {
            let row = columns(&Self::state(f));
            if out.is_empty() {
                out = row.iter().map(|c| c.0.replace([',', '"', '\n'], " ")).collect::<Vec<_>>().join(",") + "\n";
            }
            for (i, (_, v)) in row.iter().enumerate() {
                let text = v.as_str().map_or_else(|| v.to_string(), |s| s.replace([',', '"', '\n'], " "));
                let _ = write!(out, "{}{text}", if i > 0 { "," } else { "" });
            }
            out.push('\n');
        }
        out
    }

    /// A log for AdvantageScope in the format of WPILib
    pub fn wpilog(&self) -> Vec<u8> {
        let mut log = Log::new();
        for (i, f) in self.frames.iter().enumerate() {
            let (s, us) = (Self::state(f), (f.t * 1e6) as u64);
            let n = |v: &Value| v.as_f64().unwrap_or(0.0);
            for (k, robot) in s["robots"].as_array().into_iter().flatten().enumerate() {
                let (p, q) = (&robot["at"], &robot["rotation"]);
                let [x, y, z, w] = [0, 1, 2, 3].map(|i| n(&q[i]));
                let name = if k == 0 { "Robot" } else { "Opponent" };
                log.structure(&format!("/{name}/Pose3d"), "Pose3d", false, us, &[n(&p[0]), n(&p[1]), n(&p[2]), w, x, y, z]);
                let yaw = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
                log.structure(&format!("/{name}/Pose"), "Pose2d", false, us, &[n(&p[0]), n(&p[1]), yaw]);
            }
            let angles = s["robots"][0]["wheels"].as_array().cloned().unwrap_or_default();
            let modules: Vec<f64> = s["wheels"].as_array().into_iter().flatten().zip(&angles).flat_map(|(w, a)| [n(&w["speed"]), n(&a[0])]).collect();
            log.structure("/Drive/ModuleStates", "SwerveModuleState", true, us, &modules);
            log.boolean("/DriverStation/Enabled", us, s["enabled"] == true);
            log.boolean("/DriverStation/Autonomous", us, s["auto"] == true);
            for (name, v) in columns(&s) {
                match &v {
                    Value::String(t) => log.string(&path(&name), us, t),
                    Value::Bool(b) => log.boolean(&path(&name), us, *b),
                    v => log.double(&path(&name), us, n(v)),
                }
            }
            if i % 5 == 0 {
                let there: Vec<f64> = f.pieces.iter().filter(|p| p[2] > -500).flat_map(|p| p.map(|v| v as f64 / 1000.0)).collect();
                log.structure("/Field/Pieces", "Translation3d", true, us, &there);
            }
        }
        log.bytes
    }
}

/// "Battery voltage (V)" is /Battery voltage in the log, because the unit is not a part of the name there
fn path(name: &str) -> String {
    format!("/Simulation/{}", name.split(" (").next().unwrap_or(name).replace('/', " "))
}

/// Values of a state with their names and units, for tables and charts
fn columns(s: &Value) -> Vec<(String, Value)> {
    let n = |v: &Value| if v.is_null() { json!(0.0) } else { v.clone() };
    let q = &s["robots"][0]["rotation"];
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| q[i].as_f64().unwrap_or(0.0));
    let yaw = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z)).to_degrees();
    let mut out: Vec<(String, Value)> = [
        ("Time (s)", n(&s["t"])), ("X (m)", n(&s["robots"][0]["at"][0])), ("Y (m)", n(&s["robots"][0]["at"][1])), ("Yaw (deg)", json!((yaw * 100.0).round() / 100.0)),
        ("Speed (m/s)", n(&s["speed"])), ("Acceleration (g)", n(&s["g"])), ("Tilt (deg)", n(&s["tilt"])), ("Battery voltage (V)", n(&s["battery_v"])),
        ("Battery current (A)", n(&s["supply_a"])), ("Drive current (A)", n(&s["drive_a"])), ("Held pieces", n(&s["held"])), ("Blue points", n(&s["score"][0])),
        ("Red points", n(&s["score"][1])),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into();
    out.push(("Phase".into(), json!(s["phase"]["name"].as_str().unwrap_or(""))));
    for (i, m) in s["mechanisms"].as_array().into_iter().flatten().enumerate() {
        let name = m["name"].as_str().map_or_else(|| format!("Mechanism {}", i + 1), Into::into);
        out.push((format!("{name} position"), n(&m["shown"])));
        out.push((format!("{name} current (A)"), n(&m["amps"])));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recording(frames: usize) -> Recording {
        let mut r = Recording::default();
        for i in 0..frames {
            let t = i as f64 * 0.02;
            let state = json!({ "t": t, "robots": [{ "at": [t, 1.0, 0.0], "rotation": [0.0, 0.0, 0.0, 1.0], "wheels": [[0.0, 0.0]] }], "speed": 1.0, "wheels": [{ "speed": 1.0 }],
                "battery_v": 12.0 - t, "supply_a": 10.0, "score": [i, 0], "mechanisms": [{ "name": "Arm, big", "shown": 3.0, "amps": 1.5 }], "enabled": true });
            r.add(state, &[[1.0, 2.0, 0.075]]);
        }
        r
    }

    #[test]
    fn a_time_gives_the_picture_of_that_time() {
        let r = recording(100);
        assert_eq!(r.span(), [0.0, 1.98]);
        let (s, p) = r.at(1.0).unwrap();
        assert!((s["t"].as_f64().unwrap() - 1.0).abs() < 0.011 && (p[0][2] - 0.075).abs() < 1e-6);
        assert_eq!(r.at(99.0).unwrap().0["score"][0], 99);
        assert!(Recording::default().at(0.0).is_none());
    }

    #[test]
    fn the_table_has_one_row_for_each_picture() {
        let csv = recording(10).csv();
        let rows: Vec<&str> = csv.lines().collect();
        assert_eq!(rows.len(), 11);
        assert!(rows.iter().all(|r| r.split(',').count() == rows[0].split(',').count()), "a comma in a name does not make a column");
        assert!(rows[0].starts_with("Time (s),X (m)") && rows[0].contains("Arm  big position"));
    }

    #[test]
    fn a_chart_has_not_more_points_than_asked() {
        let s = recording(1000).series(100);
        assert_eq!(s["names"].as_array().unwrap().len(), s["lines"].as_array().unwrap().len());
        assert_eq!(s["lines"][0].as_array().unwrap().len(), 100);
    }
}
