use serde::Serialize;
use std::sync::Mutex;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::{notes, settings, workbench};

const TRAY_ID: &str = "yoomi-island-tray";
const MENU_OPEN_WORKBENCH: &str = "tray-open-workbench";
const MENU_SETTINGS: &str = "tray-open-settings";
const MENU_EXPAND: &str = "tray-expand";
const MENU_COLLAPSE: &str = "tray-collapse";
const MENU_OPEN_NOTES_DIR: &str = "tray-open-notes-dir";
const MENU_AUTOSTART: &str = "tray-autostart";
const MENU_QUIT: &str = "tray-quit";

#[derive(Debug, Clone, Serialize)]
struct TrayActionPayload {
    action: String,
}

pub struct TrayState {
    autostart_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl TrayState {
    pub fn new() -> Self {
        Self {
            autostart_item: Mutex::new(None),
        }
    }
}

pub fn sync_autostart_check(app: &AppHandle, checked: bool) {
    if let Some(state) = app.try_state::<TrayState>() {
        if let Ok(guard) = state.autostart_item.lock() {
            if let Some(item) = guard.as_ref() {
                let _ = item.set_checked(checked);
            }
        }
    }
}

fn emit_tray_action_to_main(app: &AppHandle, action: &str, ensure_visible: bool) {
    if ensure_visible {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
    let _ = app.emit(
        "island:tray-action",
        TrayActionPayload {
            action: action.to_string(),
        },
    );
}

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let initial_autostart = settings::current_settings(app).autostart;

    let open_workbench_item = MenuItemBuilder::with_id(MENU_OPEN_WORKBENCH, "打开工作台").build(app)?;
    let settings_item = MenuItemBuilder::with_id(MENU_SETTINGS, "打开设置").build(app)?;
    let expand_item = MenuItemBuilder::with_id(MENU_EXPAND, "展开灵动岛").build(app)?;
    let collapse_item = MenuItemBuilder::with_id(MENU_COLLAPSE, "收起为小精灵").build(app)?;
    let open_notes_item = MenuItemBuilder::with_id(MENU_OPEN_NOTES_DIR, "打开便签目录").build(app)?;
    let autostart_item = CheckMenuItemBuilder::with_id(MENU_AUTOSTART, "开机自启动")
        .checked(initial_autostart)
        .build(app)?;
    let quit_item = MenuItemBuilder::with_id(MENU_QUIT, "退出 Yoomi Island").build(app)?;

    if let Some(state) = app.try_state::<TrayState>() {
        if let Ok(mut guard) = state.autostart_item.lock() {
            *guard = Some(autostart_item.clone());
        }
    }

    let menu = MenuBuilder::new(app)
        .item(&open_workbench_item)
        .item(&settings_item)
        .separator()
        .item(&expand_item)
        .item(&collapse_item)
        .item(&open_notes_item)
        .separator()
        .item(&autostart_item)
        .item(&quit_item)
        .build()?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))
        .ok()
        .or_else(|| app.default_window_icon().cloned());

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Yoomi Island")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_OPEN_WORKBENCH => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = workbench::open_workbench_window(
                        &app_handle,
                        Some("notes".to_string()),
                        None,
                    );
                });
            }
            MENU_SETTINGS => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = workbench::open_workbench_window(
                        &app_handle,
                        Some("settings".to_string()),
                        None,
                    );
                });
            }
            MENU_EXPAND => emit_tray_action_to_main(app, "expand", true),
            MENU_COLLAPSE => emit_tray_action_to_main(app, "collapse", false),
            MENU_OPEN_NOTES_DIR => {
                let _ = notes::open_notes_dir(app);
            }
            MENU_AUTOSTART => {
                let current = settings::current_settings(app).autostart;
                let target = !current;
                match settings::apply_autostart(app, target) {
                    Ok(actual) => sync_autostart_check(app, actual),
                    Err(_) => sync_autostart_check(app, current),
                }
            }
            MENU_QUIT => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                emit_tray_action_to_main(tray.app_handle(), "expand", true);
            }
        });

    if let Some(img) = icon {
        builder = builder.icon(img);
    }

    builder.build(app)?;
    Ok(())
}
