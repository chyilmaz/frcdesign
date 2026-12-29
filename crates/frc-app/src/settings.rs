//! Settings of this computer. Keys of providers are not here; see `secrets`.

use frc_ai::Provider;
use frc_ai::provider::presets;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: String::new(), theme: String::new(), welcomed: false, inches: false, providers: presets(), local_only: true, task_steps: 40,
            task_tokens: 400_000, memory: String::new(), recent: vec![], mcp: false, mcp_ask: false,
        }
    }
}

impl Settings {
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
