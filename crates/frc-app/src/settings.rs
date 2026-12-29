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
    /// Space around texts and buttons: `compact`, `roomy`, or empty
    pub density: String,
    /// Part of the pixels of the screen, from 0.5 to 1
    pub resolution: f64,
    /// Most pictures in one second; 0 is without a limit
    pub pictures_s: u32,
    /// Triangles far away: `fine`, `coarse`, or empty
    pub detail: String,
    /// `plain`, `white`, `black`, or empty for the sky
    pub background: String,
    pub axes: bool,
    pub grid_mm: f64,
    /// Strength of the lines, from 0.1 to 1
    pub lines: f64,
    /// Degrees from the bottom to the top of the picture
    pub angle: f64,
    /// Time of one move of the camera
    pub travel_ms: u32,
}

impl Default for Look {
    fn default() -> Self {
        Look { accent: String::new(), size: 1.0, motion: String::new(), quality: String::new(), shadows: true, corners: true, grid: true, flat: false, mode: "edges".into(),
            density: String::new(), resolution: 1.0, pictures_s: 0, detail: String::new(), background: String::new(), axes: true, grid_mm: 100.0, lines: 1.0, angle: 35.0, travel_ms: 320 }
    }
}

/// How the mouse and the touchpad move the view
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Mouse {
    /// Buttons as in `onshape`, `fusion`, `solidworks` or `blender`; empty: left turns, right moves
    pub buttons: String,
    pub pan_speed: f64,
    pub zoom_speed: f64,
    /// The wheel goes the other way
    pub reverse: bool,
    /// Two fingers move the view, and only a pinch goes nearer
    pub touchpad: bool,
}

impl Default for Mouse {
    fn default() -> Self {
        Mouse { buttons: String::new(), pan_speed: 1.0, zoom_speed: 1.0, reverse: false, touchpad: false }
    }
}

/// What the export window has at its start
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Exports {
    pub format: String,
    /// `{project}`, `{item}` and `{date}` take their values
    pub name: String,
    /// Small triangles in the files for printers
    pub fine: bool,
}

impl Default for Exports {
    fn default() -> Self {
        Exports { format: "step".into(), name: "{project}".into(), fine: true }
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
    /// Geometry processes; 0 follows the computer
    pub processes: usize,
    /// Limits of the team, in addition to the rules of the season
    pub rules: Vec<frc_engine::rules::Rule>,
    /// All tools; without it the window has only what a person who starts needs
    pub full: bool,
    /// Name of the person and number of the team, for the start menu
    pub person: String,
    pub team_number: u32,
    pub mouse: Mouse,
    /// Digits after the point of a measured length
    pub decimals: u32,
    /// Less work for a weak computer: simple pictures, one process, little memory. The other settings stay for later.
    pub low_power: bool,
    /// `last` opens the last project, `new` starts with an empty one, and empty shows the start menu
    pub start: String,
    /// Changes go into the file of the project by themselves
    pub save_project: bool,
    /// Seconds from a change to this save
    pub save_after_s: u64,
    /// Versions that were made with a save and stay in any case
    pub versions: usize,
    /// Megabytes of shapes that stay in the memory
    pub memory_mb: usize,
    /// The checks follow each change
    pub check_auto: bool,
    /// So does the search for overlaps
    pub overlaps_auto: bool,
    /// A moved item snaps to holes and faces
    pub magnet: bool,
    /// Points of the screen from which it does
    pub magnet_px: f64,
    pub exports: Exports,
    /// Keep the list of the opened projects
    pub remember: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: String::new(), theme: String::new(), welcomed: false, inches: false, providers: presets(), local_only: true, task_steps: 40,
            task_tokens: 400_000, memory: String::new(), recent: vec![], mcp: false, mcp_ask: false, look: Look::default(),
            step_mm: 1.0, step_degrees: 5.0, zoom_to_pointer: true, turn_speed: 1.0, ask_delete: true, keys: BTreeMap::new(), autosave_s: 3, processes: 0, rules: vec![], full: false, person: String::new(), team_number: 8042,
            mouse: Mouse::default(), decimals: 3, low_power: false, start: String::new(), save_project: false, save_after_s: 20, versions: 40, memory_mb: 300,
            check_auto: true, overlaps_auto: false, magnet: true, magnet_px: 12.0, exports: Exports::default(), remember: true,
        }
    }
}

impl Settings {
    /// Each process takes some hundred megabytes with large files of makers, so a small computer gets fewer
    pub fn processes(&self) -> usize {
        match self.processes {
            _ if self.low_power => 1,
            0 => std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 5)),
            n => n.min(12),
        }
    }

    /// Bytes for remembered shapes
    pub fn memory(&self) -> usize {
        (if self.low_power { self.memory_mb.min(80) } else { self.memory_mb }).clamp(20, 4000) << 20
    }

    /// A file of a person or of another version can have any number, so each one comes back into its range
    pub fn checked(mut self) -> Settings {
        fn within(v: &mut f64, low: f64, high: f64, standard: f64) {
            *v = if v.is_finite() { v.clamp(low, high) } else { standard };
        }
        fn one_of(v: &mut String, list: &[&str], standard: &str) {
            if !list.contains(&&**v) {
                *v = standard.into();
            }
        }
        let l = &mut self.look;
        within(&mut l.size, 0.85, 1.4, 1.0);
        within(&mut l.resolution, 0.5, 1.0, 1.0);
        within(&mut l.grid_mm, 10.0, 1000.0, 100.0);
        within(&mut l.lines, 0.1, 1.0, 1.0);
        within(&mut l.angle, 10.0, 90.0, 35.0);
        l.travel_ms = l.travel_ms.min(2000);
        l.pictures_s = if l.pictures_s == 0 { 0 } else { l.pictures_s.clamp(10, 240) };
        one_of(&mut l.motion, &["", "full", "off"], "");
        one_of(&mut l.quality, &["", "best", "fast"], "");
        one_of(&mut l.mode, &["edges", "plain", "wires", "clear"], "edges");
        one_of(&mut l.density, &["", "compact", "roomy"], "");
        one_of(&mut l.detail, &["", "fine", "coarse"], "");
        one_of(&mut l.background, &["", "plain", "white", "black"], "");
        one_of(&mut self.theme, &["", "light", "dark"], "");
        one_of(&mut self.language, &["", "tr", "en"], "");
        one_of(&mut self.start, &["", "last", "new"], "");
        let m = &mut self.mouse;
        one_of(&mut m.buttons, &["", "onshape", "fusion", "solidworks", "blender"], "");
        within(&mut m.pan_speed, 0.3, 3.0, 1.0);
        within(&mut m.zoom_speed, 0.3, 3.0, 1.0);
        within(&mut self.turn_speed, 0.3, 2.0, 1.0);
        within(&mut self.step_mm, 0.0, 100.0, 1.0);
        within(&mut self.step_degrees, 0.0, 90.0, 5.0);
        within(&mut self.magnet_px, 4.0, 40.0, 12.0);
        self.decimals = self.decimals.min(4);
        self.autosave_s = self.autosave_s.clamp(1, 600);
        self.save_after_s = self.save_after_s.clamp(5, 3600);
        self.versions = self.versions.clamp(5, 500);
        self.memory_mb = self.memory_mb.clamp(20, 4000);
        self.processes = self.processes.min(12);
        self.task_steps = self.task_steps.clamp(1, 200);
        self.task_tokens = self.task_tokens.clamp(1000, 5_000_000);
        self
    }

    pub fn load(data: &Path) -> Result<Settings, String> {
        match std::fs::read_to_string(data.join("settings.json")) {
            Ok(text) => serde_json::from_str(&text).map(Settings::checked).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save(&self, data: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::write_whole(&data.join("settings.json"), text.as_bytes()).map_err(|e| e.to_string())
    }
}
