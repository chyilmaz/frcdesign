//! Application core of the prototype: owns the geometry process and hands its answers to the window.

use common::fixtures::{Assembly, load};
use common::process::Host;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};

struct Core {
    geometry: PathBuf,
    fixtures: PathBuf,
    /// Result file of a measurement
    result: Option<PathBuf>,
    host: Mutex<Option<Host>>,
}

impl Core {
    /// Sends one job. After a failure the next job gets a new process.
    fn ask(&self, job: Value) -> Result<(Value, Vec<u8>), String> {
        let mut host = self.host.lock().unwrap();
        if host.is_none() {
            *host = Some(Host::start(&self.geometry, &self.fixtures).map_err(|e| format!("{}: {e}", self.geometry.display()))?);
        }
        let answer = host.as_mut().unwrap().ask(job);
        if matches!(answer, Err("process stopped" | "time limit" | "wrong answer")) {
            *host = None;
        }
        answer.map_err(|e| format!("Geometry process: {e}"))
    }
}

/// Header length, JSON header padded to 4 bytes, meshes
#[tauri::command(async)]
fn job(core: State<Core>, op: &str) -> Result<Response, String> {
    if !["model", "robot-mesh", "crash"].contains(&op) {
        return Err(format!("unknown job {op}"));
    }
    let t = Instant::now();
    let (answer, payload) = core.ask(json!({ "op": op }))?;
    let mut header = json!({ "answer": answer, "core_ms": t.elapsed().as_secs_f64() * 1e3 }).to_string();
    header.push_str(&" ".repeat(header.len().next_multiple_of(4) - header.len()));
    let mut out = Vec::with_capacity(4 + header.len() + payload.len());
    out.extend((header.len() as u32).to_le_bytes());
    out.extend(header.as_bytes());
    out.extend(payload);
    Ok(Response::new(out))
}

/// `FRC_LAUNCHED`: time in ms when the program was started. `FRC_SECONDS`: length of the interaction.
#[tauri::command]
fn measurement(core: State<Core>) -> Option<Value> {
    let number = |name| std::env::var(name).ok()?.parse::<f64>().ok();
    core.result.as_ref().map(|_| json!({ "launched": number("FRC_LAUNCHED"), "seconds": number("FRC_SECONDS").unwrap_or(0.0) }))
}

/// Expected instances. They come from the fixture file and not from the geometry process.
#[tauri::command(async)]
fn expected(core: State<Core>) -> Value {
    let doc: Assembly = load(&core.fixtures.join("robot.json"));
    let leaf = |l: &common::fixtures::ExpectedLeaf| json!({ "path": l.path, "product": l.product, "center": l.center(&doc), "volume": l.volume });
    json!(doc.expected.leaves.iter().map(leaf).collect::<Vec<_>>())
}

#[tauri::command(async)]
fn geometry_pid(core: State<Core>) -> Option<u32> {
    core.host.lock().unwrap().as_ref().map(Host::pid)
}

/// Writes the result file and closes the program
#[tauri::command(async)]
fn finish(app: AppHandle, core: State<Core>, result: Value) -> Result<(), String> {
    let path = core.result.as_ref().ok_or("no measurement")?;
    std::fs::write(path, result.to_string()).map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

fn main() {
    let path = |name| std::env::var_os(name).map(PathBuf::from);
    // Places in the package
    let beside = |name| std::env::current_exe().expect("path of the program").with_file_name(name);
    let core = Core {
        geometry: path("FRC_GEOMETRY").unwrap_or_else(|| beside("geometry")),
        fixtures: path("FRC_FIXTURES").unwrap_or_else(|| beside("../Resources/fixtures")),
        result: path("FRC_RESULT"),
        host: Mutex::new(None),
    };
    tauri::Builder::default()
        .manage(core)
        .setup(|app| {
            // Bring the window to the front so WebKit gives it the full refresh rate, not the throttled rate of a
            // window that is not the key window.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
            // The geometry process starts while the window loads
            let app = app.handle().clone();
            std::thread::spawn(move || app.state::<Core>().ask(json!({ "op": "echo" })));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![job, measurement, expected, geometry_pid, finish])
        .run(tauri::generate_context!())
        .expect("the window did not start");
}
