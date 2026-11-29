use serde::{Deserialize, Serialize};
use std::fs;

use crate::paths::{self, AVD_NAME, SNAPSHOT_NAME};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub avd_name: String,
    pub snapshot_name: String,
    pub setup_complete: bool,
    pub auto_start_emulator: bool,
    pub licenses_accepted: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            avd_name: AVD_NAME.to_string(),
            snapshot_name: SNAPSHOT_NAME.to_string(),
            setup_complete: false,
            auto_start_emulator: true,
            licenses_accepted: false,
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = paths::config_path();
        match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let _ = paths::ensure_dirs().map_err(|e| e.to_string())?;
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(paths::config_path(), raw).map_err(|e| e.to_string())
    }
}
