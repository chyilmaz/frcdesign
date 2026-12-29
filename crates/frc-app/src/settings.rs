//! Settings of this computer. Keys of providers are not here; see `secrets`.

use frc_ai::Provider;
use frc_ai::provider::presets;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How the window and the 3D view look
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Name of a colour, or empty for the standard one
    pub accent: String,
    /// Size of texts and buttons; 1 is normal
    pub size: f64,
    /// `full`, `off`, or empty for the system
    pub motion: String,
    /// `best`, `fast`, or empty: the picture follows the speed of the computer
    pub quality: String,
    pub shadows: bool,
    /// Dark corners where parts touch
    pub corners: bool,
    pub grid: bool,
    /// Parallel lines stay parallel
    pub flat: bool,
    /// `edges`, `plain`, `wires` or `clear`
    pub mode: String,
}

impl Default for Look {
    fn default() -> Self {
        Look { accent: String::new(), size: 1.0, motion: String::new(), quality: String::new(), shadows: true, corners: true, grid: true, flat: false, mode: "edges".into() }
    }
}

/// Picture of the simulation
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SimLook {
    /// `low`, `medium`, `high`, `own`, or empty: it starts high and goes down when the computer does not give 60 pictures each second
    pub level: String,
    // The rest counts for `own`
    pub shadows: bool,
    /// Metal and clear sheets show the field
    pub reflections: bool,
    /// Dark corners where things touch
    pub corners: bool,
    /// Most pixels of the picture for a point of the window along one side: 0.5 to 2
    pub resolution: f64,
    /// Round pieces with more detail
    pub pieces: bool,
}

impl Default for SimLook {
    fn default() -> Self {
        SimLook { level: String::new(), shadows: true, reflections: true, corners: true, resolution: 2.0, pieces: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `tr`, `en`, or empty for the language of the system
    pub language: String,
    /// `light`, `dark`, or empty for the system
    pub theme: String,
    /// The first-start assistant was completed
    pub welcomed: bool,
    /// Show inches next to millimetres
    pub inches: bool,
    /// In the order in which they are tried
    pub providers: Vec<Provider>,
    /// Never use a provider outside this computer, also when a local one fails
    pub local_only: bool,
    pub task_steps: u32,
    pub task_tokens: u64,
    /// What the assistant knows in every project
    pub memory: String,
    pub recent: Vec<PathBuf>,
    /// Programs that speak MCP may connect
    pub mcp: bool,
    /// Their changes are proposals and do not go into the project at once
    pub mcp_ask: bool,
    pub look: Look,
    pub sim: SimLook,
    /// Steps of the handle in the 3D view; 0 is without steps
    pub step_mm: f64,
    pub step_degrees: f64,
    /// The wheel goes to the pointer and not to the middle
    pub zoom_to_pointer: bool,
    pub turn_speed: f64,
    /// Ask before something is deleted that others are joined to
    pub ask_delete: bool,
    /// Keys of commands that the person changed
    pub keys: BTreeMap<String, String>,
    /// Seconds between two recovery copies
    pub autosave_s: u64,
    /// Geometry processes; 0 follows the computer. A change counts from the next start.
    pub processes: usize,
    /// Limits of the team, in addition to the rules of the season
    pub rules: Vec<frc_engine::rules::Rule>,
    /// Fewer buttons with their names, for a person who starts
    pub simple: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: String::new(), theme: String::new(), welcomed: false, inches: false, providers: presets(), local_only: true, task_steps: 40,
            task_tokens: 400_000, memory: String::new(), recent: vec![], mcp: false, mcp_ask: false, look: Look::default(), sim: SimLook::default(),
            step_mm: 1.0, step_degrees: 5.0, zoom_to_pointer: true, turn_speed: 1.0, ask_delete: true, keys: BTreeMap::new(), autosave_s: 3, processes: 0, rules: vec![], simple: false,
        }
    }
}

impl Settings {
    /// Each process takes some hundred megabytes with large files of makers, so a small computer gets fewer
    pub fn processes(&self) -> usize {
        match self.processes {
            0 => std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 5)),
            n => n.min(12),
        }
    }

    pub fn load(data: &Path) -> Result<Settings, String> {
        match std::fs::read_to_string(data.join("settings.json")) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save(&self, data: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::write_whole(&data.join("settings.json"), text.as_bytes()).map_err(|e| e.to_string())
    }
}
