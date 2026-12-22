#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod notes;
mod settings;
mod tray;

use serde::Serialize;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

#[derive(Debug, Clone, Serialize)]
struct CloseActionPayload {
    action: String,
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(desktop::DesktopStateHandle::new())
        .manage(tray::TrayState::new())
        .setup(|app| {
            let handle = app.handle();

            // Load persisted settings (synced with OS autostart status) and register state
            let initial_settings = settings::load_initial_settings(handle);
            app.manage(settings::SettingsState(Mutex::new(initial_settings)));

            // Ensure default local Markdown notes directory & welcome seed note exist
            notes::init_notes_dir(handle);

            // Position the frameless transparent island horizontally centered on primary rcWork (y = rcWork.top)
            if let Some(window) = app.get_webview_window("main") {
                desktop::position_window_top_center(&window);
            }

            // Build system tray icon & menu
            tray::setup_tray(handle)?;

            // Start lightweight background cursor / click-through / fullscreen / outside-click watcher
            desktop::start_desktop_watcher(handle.clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            // Keep Yoomi Island alive in the tray instead of exiting on accidental window close
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.emit(
                    "island:tray-action",
                    CloseActionPayload {
                        action: "collapse".to_string(),
                    },
                );
            }
        })
        .invoke_handler(tauri::generate_handler![
            desktop::set_hit_rect,
            desktop::get_desktop_state,
            settings::get_settings,
            settings::save_settings,
            settings::set_autostart,
            notes::notes_list,
            notes::notes_save,
            notes::notes_delete,
            notes::notes_open_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Yoomi Island");
}
