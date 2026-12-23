use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const APP_CONFIG_DIR_NAME: &str = "xyz.umili.yoomi-island";
pub const SETTINGS_FILE_NAME: &str = "settings.json";
pub const CURRENT_SCHEMA_VERSION: u8 = 2;

fn default_theme_mode() -> String {
    "chameleon".to_string()
}

fn default_day_start_hour() -> u8 {
    7
}

fn default_night_start_hour() -> u8 {
    19
}

fn default_fullscreen_hide() -> bool {
    true
}

fn default_ai_bridge_enabled() -> bool {
    true
}

pub fn default_notes_dir() -> String {
    let base = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("YoomiIsland")
        .join("notes")
        .to_string_lossy()
        .into_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub schema_version: u8,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_day_start_hour")]
    pub day_start_hour: u8,
    #[serde(default = "default_night_start_hour")]
    pub night_start_hour: u8,
    #[serde(default = "default_fullscreen_hide")]
    pub fullscreen_hide: bool,
    #[serde(default)]
    pub autostart: bool,
    #[serde(default = "default_notes_dir")]
    pub notes_dir: String,
    #[serde(default = "default_ai_bridge_enabled")]
    pub ai_bridge_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            theme_mode: default_theme_mode(),
            day_start_hour: default_day_start_hour(),
            night_start_hour: default_night_start_hour(),
            fullscreen_hide: default_fullscreen_hide(),
            autostart: false,
            notes_dir: default_notes_dir(),
            ai_bridge_enabled: default_ai_bridge_enabled(),
        }
    }
}

impl AppSettings {
    pub fn sanitize(&mut self) {
        match self.theme_mode.as_str() {
            "chameleon" | "auto-time" | "system" | "light" | "dark" => {}
            _ => self.theme_mode = default_theme_mode(),
        }
        self.day_start_hour = self.day_start_hour.min(23);
        self.night_start_hour = self.night_start_hour.min(23);
        if self.notes_dir.trim().is_empty() {
            self.notes_dir = default_notes_dir();
        } else {
            self.notes_dir = self.notes_dir.trim().to_string();
        }
    }
}

pub fn app_config_dir() -> PathBuf {
    dirs::config_dir()
        .map(|d| d.join(APP_CONFIG_DIR_NAME))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn settings_file_path() -> PathBuf {
    app_config_dir().join(SETTINGS_FILE_NAME)
}

pub fn load_settings() -> AppSettings {
    let path = settings_file_path();
    let mut settings = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
        .unwrap_or_default();
    if settings.schema_version < CURRENT_SCHEMA_VERSION {
        settings.schema_version = CURRENT_SCHEMA_VERSION;
    }
    settings.sanitize();
    settings
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("serialize settings failed: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, &json).is_ok() {
        if fs::rename(&tmp, &path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }
    fs::write(&path, &json).map_err(|e| format!("write settings failed: {e}"))
}

pub fn build_antigravity_mcp_snippet() -> String {
    let cli_path = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("yoomi-cli.exe")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("yoomi-cli.exe"));
    let obj = serde_json::json!({
        "mcpServers": {
            "yoomi-island": {
                "command": cli_path.to_string_lossy(),
                "args": ["mcp"]
            }
        }
    });
    serde_json::to_string_pretty(&obj).unwrap_or_default()
}
