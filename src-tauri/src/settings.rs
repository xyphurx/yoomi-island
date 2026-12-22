use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

const SETTINGS_FILE_NAME: &str = "settings.json";
const CURRENT_SCHEMA_VERSION: u8 = 2;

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

pub struct SettingsState(pub Mutex<AppSettings>);

pub fn app_config_dir_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .ok()
        .or_else(|| dirs::config_dir().map(|d| d.join("xyz.umili.yoomi-island")))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn settings_file_path(app: &AppHandle) -> PathBuf {
    app_config_dir_path(app).join(SETTINGS_FILE_NAME)
}

fn upgrade_loaded_settings(mut loaded: AppSettings) -> (AppSettings, bool) {
    let mut migrated = false;
    if loaded.schema_version < CURRENT_SCHEMA_VERSION {
        loaded.theme_mode = default_theme_mode();
        loaded.schema_version = CURRENT_SCHEMA_VERSION;
        migrated = true;
    }
    loaded.sanitize();
    (loaded, migrated)
}

pub fn load_initial_settings(app: &AppHandle) -> AppSettings {
    let path = settings_file_path(app);
    let existed = path.is_file();
    let parsed = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok());

    let (mut settings, migrated) = match parsed {
        Some(loaded) => upgrade_loaded_settings(loaded),
        None => {
            let mut def = AppSettings::default();
            def.sanitize();
            (def, false)
        }
    };

    if let Ok(actual_autostart) = app.autolaunch().is_enabled() {
        settings.autostart = actual_autostart;
    }

    if !existed || migrated {
        let _ = persist_settings_to_disk(app, &settings);
    }

    settings
}

pub fn persist_settings_to_disk(app: &AppHandle, settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path(app);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }

    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;

    let tmp_path = path.with_extension("json.tmp");
    if fs::write(&tmp_path, &json).is_ok() {
        if fs::rename(&tmp_path, &path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp_path);
    }

    fs::write(&path, &json).map_err(|e| format!("Failed to write settings file: {e}"))
}

pub fn current_settings(app: &AppHandle) -> AppSettings {
    if let Some(state) = app.try_state::<SettingsState>() {
        if let Ok(guard) = state.0.lock() {
            return guard.clone();
        }
    }
    load_initial_settings(app)
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Failed to enable autostart: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Failed to disable autostart: {e}"))?;
    }

    let actual = manager.is_enabled().unwrap_or(enabled);

    let updated = {
        let state = app.state::<SettingsState>();
        let mut guard = state
            .0
            .lock()
            .map_err(|_| "Failed to acquire settings lock".to_string())?;
        guard.autostart = actual;
        guard.schema_version = CURRENT_SCHEMA_VERSION;
        guard.clone()
    };

    persist_settings_to_disk(app, &updated)?;
    crate::tray::sync_autostart_check(app, actual);
    let _ = app.emit("app:settings-changed", &updated);
    let _ = app.emit("island:settings-changed", &updated);

    Ok(actual)
}

pub fn set_theme_mode_internal(app: &AppHandle, theme_mode: &str) -> Result<AppSettings, String> {
    let mode = theme_mode.trim();
    if !matches!(mode, "chameleon" | "auto-time" | "system" | "light" | "dark") {
        return Err(format!(
            "Invalid themeMode '{mode}' (expected chameleon | auto-time | system | light | dark)"
        ));
    }

    let mut updated = current_settings(app);
    updated.theme_mode = mode.to_string();
    updated.schema_version = CURRENT_SCHEMA_VERSION;
    updated.sanitize();

    persist_settings_to_disk(app, &updated)?;

    if let Some(state) = app.try_state::<SettingsState>() {
        if let Ok(mut guard) = state.0.lock() {
            *guard = updated.clone();
        }
    }

    let _ = app.emit("app:settings-changed", &updated);
    let _ = app.emit("island:settings-changed", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> AppSettings {
    current_settings(&app)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: AppSettings) -> Result<(), String> {
    let mut settings = settings;
    settings.schema_version = CURRENT_SCHEMA_VERSION;
    settings.sanitize();

    let prev_autostart = current_settings(&app).autostart;
    if settings.autostart != prev_autostart {
        let manager = app.autolaunch();
        let res = if settings.autostart {
            manager.enable()
        } else {
            manager.disable()
        };
        if let Err(err) = res {
            return Err(format!("Failed to update autostart setting: {err}"));
        }
        settings.autostart = manager.is_enabled().unwrap_or(settings.autostart);
        crate::tray::sync_autostart_check(&app, settings.autostart);
    }

    persist_settings_to_disk(&app, &settings)?;

    if let Some(state) = app.try_state::<SettingsState>() {
        if let Ok(mut guard) = state.0.lock() {
            *guard = settings.clone();
        }
    }

    let _ = app.emit("app:settings-changed", &settings);
    let _ = app.emit("island:settings-changed", &settings);
    Ok(())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    apply_autostart(&app, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_settings_to_chameleon_and_preserves_v2_choice() {
        let v1_json = r#"{
            "themeMode": "auto-time",
            "dayStartHour": 7,
            "nightStartHour": 19,
            "fullscreenHide": true,
            "autostart": false,
            "notesDir": "C:\\Users\\test\\notes"
        }"#;
        let parsed_v1: AppSettings = serde_json::from_str(v1_json).expect("parse v1");
        assert_eq!(parsed_v1.schema_version, 0);

        let (upgraded, migrated) = upgrade_loaded_settings(parsed_v1);
        assert!(migrated);
        assert_eq!(upgraded.schema_version, 2);
        assert_eq!(upgraded.theme_mode, "chameleon");

        let v2_json = r#"{
            "schemaVersion": 2,
            "themeMode": "dark",
            "dayStartHour": 8,
            "nightStartHour": 20,
            "fullscreenHide": false,
            "autostart": true,
            "notesDir": "C:\\Users\\test\\notes"
        }"#;
        let parsed_v2: AppSettings = serde_json::from_str(v2_json).expect("parse v2");
        let (kept, migrated_v2) = upgrade_loaded_settings(parsed_v2);
        assert!(!migrated_v2);
        assert_eq!(kept.schema_version, 2);
        assert_eq!(kept.theme_mode, "dark");
        assert!(kept.ai_bridge_enabled);
    }
}
