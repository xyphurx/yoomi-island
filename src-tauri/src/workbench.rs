use chrono::{Local, Timelike};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::image::Image;
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::{desktop, settings};

const WORKBENCH_LABEL: &str = "workbench";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkbenchNavigatePayload {
    pub tab: String,
    pub note_id: Option<String>,
}

pub struct WorkbenchRouteState(pub Mutex<WorkbenchNavigatePayload>);

impl WorkbenchRouteState {
    pub fn new() -> Self {
        Self(Mutex::new(WorkbenchNavigatePayload {
            tab: "notes".to_string(),
            note_id: None,
        }))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkbenchInitRoute<'a> {
    window: &'a str,
    tab: &'a str,
    note_id: Option<&'a str>,
}

pub fn build_workbench_init_script(tab: &str, note_id: Option<&str>) -> String {
    let payload = WorkbenchInitRoute {
        window: "workbench",
        tab,
        note_id,
    };
    let json = serde_json::to_string(&payload)
        .unwrap_or_else(|_| r#"{"window":"workbench","tab":"notes","noteId":null}"#.to_string());
    format!("window.__YOOMI_WORKBENCH_ROUTE__ = {json};")
}

fn initial_workbench_bg_color(app: &AppHandle) -> Color {
    let s = settings::current_settings(app);
    let is_dark = match s.theme_mode.as_str() {
        "dark" => true,
        "light" => false,
        "auto-time" => {
            let hour = Local::now().hour() as u8;
            if s.day_start_hour < s.night_start_hour {
                !(hour >= s.day_start_hour && hour < s.night_start_hour)
            } else if s.day_start_hour > s.night_start_hour {
                hour >= s.night_start_hour && hour < s.day_start_hour
            } else {
                false
            }
        }
        _ => {
            let [r, g, b] = desktop::current_backdrop_rgb(app);
            let max_c = r.max(g).max(b) as f64 / 255.0;
            let min_c = r.min(g).min(b) as f64 / 255.0;
            let lightness = (max_c + min_c) * 0.5;
            lightness < 0.58
        }
    };

    if is_dark {
        Color(16, 27, 43, 255)
    } else {
        Color(244, 248, 254, 255)
    }
}

pub fn open_workbench_window(
    app: &AppHandle,
    tab: Option<String>,
    note_id: Option<String>,
) -> Result<(), String> {
    let resolved_tab = tab
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "notes".to_string());
    let resolved_note_id = note_id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty());

    let route_payload = WorkbenchNavigatePayload {
        tab: resolved_tab.clone(),
        note_id: resolved_note_id.clone(),
    };

    if let Some(route_state) = app.try_state::<WorkbenchRouteState>() {
        if let Ok(mut guard) = route_state.0.lock() {
            *guard = route_payload.clone();
        }
    }

    if let Some(win) = app.get_webview_window(WORKBENCH_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.emit("workbench:navigate", route_payload);
        return Ok(());
    }

    let init_script = build_workbench_init_script(&resolved_tab, resolved_note_id.as_deref());
    let bg_color = initial_workbench_bg_color(app);

    let win = WebviewWindowBuilder::new(
        app,
        WORKBENCH_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("Yoomi Island · 工作台")
    .inner_size(980.0, 660.0)
    .min_inner_size(760.0, 500.0)
    .center()
    .decorations(false)
    .transparent(false)
    .background_color(bg_color)
    .initialization_script(&init_script)
    .shadow(true)
    .resizable(true)
    .skip_taskbar(false)
    .always_on_top(false)
    .visible(true)
    .focused(true)
    .build()
    .map_err(|e| format!("Failed to create workbench window: {e}"))?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))
        .ok()
        .or_else(|| app.default_window_icon().cloned());
    if let Some(img) = icon {
        let _ = win.set_icon(img);
    }

    Ok(())
}

#[tauri::command]
pub async fn open_workbench(
    app: AppHandle,
    tab: Option<String>,
    note_id: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_workbench_window(&app, tab, note_id))
        .await
        .map_err(|e| format!("Workbench window task failed: {e}"))?
}

#[tauri::command]
pub fn get_workbench_route(app: AppHandle) -> WorkbenchNavigatePayload {
    if let Some(route_state) = app.try_state::<WorkbenchRouteState>() {
        if let Ok(guard) = route_state.0.lock() {
            return guard.clone();
        }
    }
    WorkbenchNavigatePayload {
        tab: "notes".to_string(),
        note_id: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_injection_safe_workbench_init_scripts() {
        assert_eq!(
            build_workbench_init_script("notes", None),
            r#"window.__YOOMI_WORKBENCH_ROUTE__ = {"window":"workbench","tab":"notes","noteId":null};"#
        );
        assert_eq!(
            build_workbench_init_script("settings", None),
            r#"window.__YOOMI_WORKBENCH_ROUTE__ = {"window":"workbench","tab":"settings","noteId":null};"#
        );
        assert_eq!(
            build_workbench_init_script("notes", Some("welcome-yoomi-island")),
            r#"window.__YOOMI_WORKBENCH_ROUTE__ = {"window":"workbench","tab":"notes","noteId":"welcome-yoomi-island"};"#
        );
    }
}
