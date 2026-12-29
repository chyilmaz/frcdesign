//! What this computer and this program are, for the information page, and the settings as a file.

use crate::{Answer, App, Reply, Settings, arg, lock, text};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Bytes of memory of this computer
fn memory() -> Option<u64> {
    let run = |program: &str, args: &[&str]| {
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
        String::from_utf8(command.output().ok()?.stdout).ok()?.trim().parse().ok()
    };
    if cfg!(target_os = "macos") {
        run("/usr/sbin/sysctl", &["-n", "hw.memsize"])
    } else if cfg!(windows) {
        run("powershell.exe", &["-NoProfile", "-Command", "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory"])
    } else {
        let all = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = all.lines().find_map(|l| l.strip_prefix("MemTotal:"))?;
        Some(line.trim().strip_suffix(" kB")?.parse::<u64>().ok()? << 10)
    }
}

const KIND: &str = "settings of FRCDesign";

impl App {
    /// Numbers only: no names, no paths and no lines of the log, because the person sends this to others
    pub(crate) fn computer(&self) -> Value {
        let document = self.document();
        let (processes, bytes) = self.engine.usage();
        let count = |level: &str| lock(&self.log).iter().filter(|l| l.level == level).count();
        let own: Value = json!(*lock(&self.settings));
        let (standard, mut other) = (json!(Settings::default()), vec![]);
        differences("", &standard, &own, &mut other);
        json!({
            "version": env!("CARGO_PKG_VERSION"), "format": frc_model::FORMAT, "system": std::env::consts::OS, "processor": std::env::consts::ARCH,
            "cores": std::thread::available_parallelism().map_or(0, |n| n.get()), "memory": memory(), "processes": processes, "most_processes": lock(&self.settings).processes(),
            "shapes_bytes": bytes, "parts": document.parts.len(), "items": document.assemblies.iter().map(|a| a.instances.len()).sum::<usize>(),
            "wires": document.wires.len(), "maker_files": self.library().all().filter(|c| c.cad.is_some()).count(),
            "errors": count("error"), "warnings": count("warning"), "seconds": self.born.elapsed().as_secs(), "settings": other,
        })
    }

    pub(crate) fn settings_request(&self, name: &str, args: &Value) -> Answer {
        let path: PathBuf = arg(args, "path")?;
        if name == "settings_export" {
            let mut all = json!(*lock(&self.settings));
            for private in PRIVATE {
                all.as_object_mut().expect("settings are an object").remove(*private);
            }
            let file = json!({ "kind": KIND, "version": env!("CARGO_PKG_VERSION"), "settings": all });
            crate::write_whole(&path, serde_json::to_string_pretty(&file).map_err(text)?.as_bytes()).map_err(text)?;
            return Ok(Reply::Json(json!({ "path": path })));
        }
        self.settings_import(&path)
    }

    fn settings_import(&self, path: &Path) -> Answer {
        let file: Value = serde_json::from_slice(&crate::files::read(path)?).map_err(|_| "this is not a file with settings")?;
        if file["kind"] != KIND || !file["settings"].is_object() {
            return Err("this is not a file with settings".into());
        }
        // What is not in the file stays as it is
        let mut all = json!(*lock(&self.settings));
        for (key, v) in file["settings"].as_object().into_iter().flatten().filter(|(k, _)| !PRIVATE.contains(&&***k)) {
            all[key] = v.clone();
        }
        let new = serde_json::from_value::<Settings>(all).map_err(|e| format!("the settings cannot be read: {e}"))?.checked();
        self.use_settings(new)?;
        Ok(Reply::Json(json!(*lock(&self.settings))))
    }

    /// Every way to new settings ends here. The list of projects stays, because the window can have an old one.
    pub(crate) fn use_settings(&self, new: Settings) -> Result<(), String> {
        let mut new = new.checked();
        let mut s = lock(&self.settings);
        new.recent = s.recent.clone();
        new.save(&self.places.data)?;
        *s = new;
        self.engine.limits(s.processes(), s.memory());
        Ok(())
    }
}

/// These belong to the person or to this computer. A file of another person must also not open a connection or send the
/// key of a provider to another address.
const PRIVATE: &[&str] = &["recent", "welcomed", "memory", "mcp", "mcp_ask", "providers", "local_only"];

/// Names of settings with another value than the standard one. Texts of the person are only named.
fn differences(before: &str, standard: &Value, own: &Value, out: &mut Vec<String>) {
    for (key, v) in own.as_object().into_iter().flatten().filter(|(k, _)| before.is_empty() && !PRIVATE.contains(&&***k) || !before.is_empty()) {
        let (name, old) = (format!("{before}{key}"), &standard[key]);
        match v {
            Value::Object(_) if old.is_object() && key != "keys" => differences(&format!("{name}."), old, v, out),
            _ if v == old => {}
            Value::Bool(_) | Value::Number(_) => out.push(format!("{name} = {v}")),
            _ => out.push(name),
        }
    }
}
