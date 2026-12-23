#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai_bridge;
mod desktop;
mod notes;
mod settings;
mod tray;
mod workbench;

use serde::Serialize;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

#[derive(Debug, Clone, Serialize)]
struct CloseActionPayload {
    action: String,
}

fn main() {
    let workbench_only = std::env::args().any(|a| a == "--workbench-only");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(desktop::DesktopStateHandle::new())
        .manage(tray::TrayState::new())
        .manage(workbench::WorkbenchRouteState::new())
        .manage(ai_bridge::AiBridgeState::new())
        .setup(move |app| {
            let handle = app.handle();

            // Load persisted settings (synced with OS autostart status) and register state
            let initial_settings = settings::load_initial_settings(handle);
            app.manage(settings::SettingsState(Mutex::new(initial_settings)));

            // Ensure default local Markdown notes directory & welcome seed note exist
            notes::init_notes_dir(handle);

            if workbench_only {
                // On-demand standalone Workbench mode launched from native Win32 island:
                // hide main island window & skip tray/bridge so closing workbench exits completely!
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
                let _ = workbench::open_workbench_window(handle, Some("notes".to_string()), None);
                return Ok(());
            }

            // Position the frameless transparent 600x340 island horizontally centered on primary rcWork (y = rcWork.top)
            if let Some(window) = app.get_webview_window("main") {
                desktop::position_window_top_center(&window);
            }

            // Build system tray icon & menu
            tray::setup_tray(handle)?;

            // Start lightweight background cursor / click-through / fullscreen / backdrop-color watcher
            desktop::start_desktop_watcher(handle.clone());

            // Start local 127.0.0.1 Bearer-authenticated AI & MCP control bridge
            ai_bridge::start_ai_bridge(handle.clone());

            Ok(())
        })
        .on_window_event(move |window, event| {
            // Keep resident "main" island alive in tray, while letting on-demand "workbench" destroy itself & release RAM on close!
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.emit(
                        "island:tray-action",
                        CloseActionPayload {
                            action: "collapse".to_string(),
                        },
                    );
                } else if workbench_only && window.label() == "workbench" {
                    window.app_handle().exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            desktop::set_hit_rect,
            desktop::get_desktop_state,
            workbench::open_workbench,
            workbench::get_workbench_route,
            ai_bridge::get_ai_bridge_info,
            ai_bridge::configure_antigravity_mcp,
            ai_bridge::test_ai_notify,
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
