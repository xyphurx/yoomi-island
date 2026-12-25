#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai_bridge;
mod autostart;
mod chameleon;
mod config;
mod notes;
mod renderer;

use ai_bridge::{BridgeContext, PendingNotify, WM_APP_AI_NOTIFY, WM_APP_THEME};
use config::AppSettings;
use renderer::{IslandRenderer, Palette, PanelNoteRow, PetMood, RenderFrameState};
use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::copy_nonoverlapping;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, KillTimer, LoadCursorW, LoadIconW, LoadImageW, PostQuitMessage,
    RegisterClassW, SetCursor, SetForegroundWindow, SetTimer, ShowWindow, TrackPopupMenu,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, HICON, IDC_ARROW, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTSIZE, LR_LOADFROMFILE, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER,
    WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::Win32::Foundation::RECT;

const WM_MOUSELEAVE: u32 = 0x02A3;

const WIN_LOGICAL_W: f32 = 588.0;
const WIN_LOGICAL_H: f32 = 336.0;
const CAPSULE_IDLE_W: f32 = 168.0;
const CAPSULE_IDLE_H: f32 = 40.0;
const PANEL_W: f32 = 548.0;
const PANEL_H: f32 = 296.0;
const CAPSULE_TOP_GAP: f32 = 14.0;

// Timer IDs
const TIMER_ANIM: usize = 1;
const TIMER_BLINK: usize = 2;
const TIMER_CHAMELEON: usize = 3;
const TIMER_NOTIFY_END: usize = 4;
const TIMER_GAZE: usize = 5;
const TIMER_COPIED_CLEAR: usize = 6;

// Tray message & menu command IDs
const WM_TRAY_ICON: u32 = WM_APP + 1;
const TRAY_UID: u32 = 1;

const IDM_THEME_CHAMELEON: usize = 1001;
const IDM_THEME_LIGHT: usize = 1002;
const IDM_THEME_DARK: usize = 1003;
const IDM_TOGGLE_AI_BRIDGE: usize = 1004;
const IDM_TEST_NOTIFY: usize = 1005;
const IDM_OPEN_CONFIG: usize = 1006;
const IDM_COPY_MCP: usize = 1007;
const IDM_EXIT: usize = 1008;
const IDM_OPEN_NOTES: usize = 1009;
const IDM_TOGGLE_AUTOSTART: usize = 1010;
const IDM_TOGGLE_FULLSCREEN_HIDE: usize = 1011;
const IDM_OPEN_WORKBENCH: usize = 1012;

struct AppState {
    hwnd: HWND,
    renderer: IslandRenderer,
    settings: AppSettings,
    dpi: f32,
    win_x: i32,
    win_y: i32,
    // Animated state
    capsule_w: f32,
    target_w: f32,
    capsule_h: f32,
    target_h: f32,
    expanded: bool,
    panel_opacity: f32,
    target_panel_opacity: f32,
    panel_notes: Vec<notes::NoteItem>,
    panel_rows: Vec<PanelNoteRow>,
    hovered_row: Option<usize>,
    copied_row: Option<usize>,
    drag_down: bool,
    dragging: bool,
    drag_start_cursor: (i32, i32),
    drag_start_win: (i32, i32),
    hover: f32,
    target_hover: f32,
    hovered: bool,
    proximity: f32,
    target_proximity: f32,
    cursor_lx: f32,
    cursor_ly: f32,
    target_cursor_lx: f32,
    target_cursor_ly: f32,
    blink: f32,
    blink_phase: u8,
    eye_dx: f32,
    eye_dy: f32,
    target_eye_dx: f32,
    target_eye_dy: f32,
    last_near: bool,
    mood: PetMood,
    anim_running: bool,
    // Notification state
    notify_msg: Option<String>,
    text_opacity: f32,
    target_text_opacity: f32,
    // Chameleon backdrop state
    palette: Palette,
    ema_rgb: Option<[f32; 3]>,
    last_rendered_rgb: Option<[u8; 3]>,
    is_fullscreen: bool,
    // Shared bridge flags
    bridge_enabled: Arc<AtomicBool>,
    bridge_theme: Arc<Mutex<String>>,
    bridge_notes_dir: Arc<Mutex<String>>,
    pending_notify: Arc<Mutex<Option<PendingNotify>>>,
    pending_theme: Arc<Mutex<Option<String>>>,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn next_blink_delay_ms() -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(1337);
    3000 + (nanos % 3001)
}

fn compute_top_center(phys_w: i32, is_fullscreen: bool) -> (i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let x = mi.rcWork.left + ((mi.rcWork.right - mi.rcWork.left) - phys_w) / 2;
            let y = if is_fullscreen {
                mi.rcMonitor.top
            } else {
                mi.rcWork.top
            };
            return (x, y);
        }
    }
    (400, 0)
}

fn detect_fullscreen_foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut fg_pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_pid == std::process::id() {
            return false;
        }
        let mut win_rc = RECT::default();
        if GetWindowRect(fg, &mut win_rc).is_err() {
            return false;
        }
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return false;
        }
        let covers_mon = win_rc.left <= mi.rcMonitor.left + 2
            && win_rc.top <= mi.rcMonitor.top + 2
            && win_rc.right >= mi.rcMonitor.right - 2
            && win_rc.bottom >= mi.rcMonitor.bottom - 2;
        // Ignore the desktop wallpaper window itself
        let is_desktop_size = covers_mon
            && (win_rc.right - win_rc.left) > 200
            && (win_rc.bottom - win_rc.top) > 200;
        let _ = is_desktop_size;
        covers_mon && (win_rc.right - win_rc.left) > 640 && (win_rc.bottom - win_rc.top) > 480
    }
}

fn load_app_icon() -> HICON {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let ico_path = dir.join("icon.ico");
            if ico_path.is_file() {
                let wide = to_wide_null(&ico_path.to_string_lossy());
                if let Ok(h) = unsafe {
                    LoadImageW(
                        None,
                        PCWSTR(wide.as_ptr()),
                        IMAGE_ICON,
                        0,
                        0,
                        LR_LOADFROMFILE | LR_DEFAULTSIZE,
                    )
                } {
                    return HICON(h.0);
                }
            }
        }
    }
    unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or(HICON::default()) }
}

fn estimate_toast_width(msg: &str) -> f32 {
    let mut text_px = 0.0f32;
    for ch in msg.chars() {
        text_px += if ch.is_ascii() { 7.6 } else { 13.6 };
    }
    (74.0 + text_px + 22.0).clamp(210.0, WIN_LOGICAL_W - 24.0)
}

fn parse_mood(mood: &str) -> PetMood {
    match mood {
        "love" => PetMood::Love,
        "info" => PetMood::Thinking,
        _ => PetMood::Happy,
    }
}

fn start_anim_timer(state: &mut AppState) {
    if !state.anim_running {
        unsafe {
            SetTimer(state.hwnd, TIMER_ANIM, 16, None);
        }
        state.anim_running = true;
    }
}

fn stop_anim_timer_if_settled(state: &mut AppState) {
    let w_settled = (state.capsule_w - state.target_w).abs() < 0.35;
    let ch_settled = (state.capsule_h - state.target_h).abs() < 0.35;
    let po_settled = (state.panel_opacity - state.target_panel_opacity).abs() < 0.02;
    let h_settled = (state.hover - state.target_hover).abs() < 0.01;
    let p_settled = (state.proximity - state.target_proximity).abs() < 0.01;
    let g_settled = (state.eye_dx - state.target_eye_dx).abs() < 0.008
        && (state.eye_dy - state.target_eye_dy).abs() < 0.008
        && (state.cursor_lx - state.target_cursor_lx).abs() < 0.8
        && (state.cursor_ly - state.target_cursor_ly).abs() < 0.8;
    let t_settled = (state.text_opacity - state.target_text_opacity).abs() < 0.02;
    let blink_settled = state.blink_phase == 0 && state.blink < 0.01;
    if w_settled
        && ch_settled
        && po_settled
        && h_settled
        && p_settled
        && g_settled
        && t_settled
        && blink_settled
        && state.anim_running
    {
        state.capsule_w = state.target_w;
        state.capsule_h = state.target_h;
        state.panel_opacity = state.target_panel_opacity;
        state.hover = state.target_hover;
        state.proximity = state.target_proximity;
        state.eye_dx = state.target_eye_dx;
        state.eye_dy = state.target_eye_dy;
        state.cursor_lx = state.target_cursor_lx;
        state.cursor_ly = state.target_cursor_ly;
        state.text_opacity = state.target_text_opacity;
        state.blink = 0.0;
        if state.target_text_opacity == 0.0 {
            state.notify_msg = None;
        }
        unsafe {
            let _ = KillTimer(state.hwnd, TIMER_ANIM);
        }
        state.anim_running = false;
    }
}

fn schedule_next_blink(hwnd: HWND) {
    unsafe {
        SetTimer(hwnd, TIMER_BLINK, next_blink_delay_ms(), None);
    }
}

fn sync_chameleon_timer(hwnd: HWND, theme_mode: &str) {
    unsafe {
        if theme_mode == "chameleon" {
            SetTimer(hwnd, TIMER_CHAMELEON, 1200, None);
        } else {
            let _ = KillTimer(hwnd, TIMER_CHAMELEON);
        }
    }
}

fn make_note_preview(content: &str) -> String {
    for line in content.lines() {
        let t = line
            .trim()
            .trim_start_matches('#')
            .trim_start_matches('-')
            .trim_start_matches("[ ]")
            .trim_start_matches("[x]")
            .replace("**", "")
            .replace('`', "")
            .trim()
            .to_string();
        if !t.is_empty() {
            return t.chars().take(42).collect();
        }
    }
    "（空内容）".to_string()
}

fn refresh_panel_notes(state: &mut AppState) {
    let dir = std::path::Path::new(&state.settings.notes_dir);
    let items = notes::list_notes(dir).unwrap_or_default();
    let rows = items
        .iter()
        .take(4)
        .enumerate()
        .map(|(idx, n)| PanelNoteRow {
            title: n.title.clone(),
            preview: make_note_preview(&n.content),
            tag: n.tags.first().cloned(),
            pinned: n.pinned,
            is_copied: state.copied_row == Some(idx),
        })
        .collect();
    state.panel_notes = items;
    state.panel_rows = rows;
}

fn launch_standalone_workbench() {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let candidates = [
        exe_dir.as_ref().map(|d| d.join("yoomi-island.exe")),
        Some(std::path::PathBuf::from(
            r"d:\yoomi-island\src-tauri\target\release\yoomi-island.exe",
        )),
    ];
    for cand in candidates.into_iter().flatten() {
        if cand.is_file() {
            let _ = std::process::Command::new(&cand)
                .arg("--workbench-only")
                .spawn();
            return;
        }
    }
}

fn set_panel_expanded(state: &mut AppState, expand: bool) {
    state.expanded = expand;
    if expand {
        state.notify_msg = None;
        state.target_text_opacity = 0.0;
        state.mood = PetMood::Idle;
        refresh_panel_notes(state);
        state.target_w = PANEL_W;
        state.target_h = PANEL_H;
        state.target_panel_opacity = 1.0;
        state.target_hover = 0.0;
    } else {
        state.hovered_row = None;
        state.copied_row = None;
        state.target_w = CAPSULE_IDLE_W;
        state.target_h = CAPSULE_IDLE_H;
        state.target_panel_opacity = 0.0;
    }
    start_anim_timer(state);
}

fn render_now(state: &mut AppState) {
    let show_strip = state.settings.fullscreen_hide
        && state.is_fullscreen
        && !state.hovered
        && !state.expanded
        && state.notify_msg.is_none();
    let total_notes = state.panel_notes.len();
    let pinned_count = state.panel_notes.iter().filter(|n| n.pinned).count();
    let frame = RenderFrameState {
        capsule_w: state.capsule_w,
        capsule_h: state.capsule_h,
        capsule_top: CAPSULE_TOP_GAP,
        blink: state.blink,
        hover: state.hover,
        proximity: state.proximity,
        cursor_lx: state.cursor_lx,
        cursor_ly: state.cursor_ly,
        eye_dx: state.eye_dx,
        eye_dy: state.eye_dy,
        mood: state.mood,
        palette: state.palette,
        message: state.notify_msg.as_deref(),
        text_opacity: state.text_opacity,
        fullscreen_strip: show_strip,
        panel_opacity: state.panel_opacity,
        panel_notes: &state.panel_rows,
        total_notes,
        pinned_count,
        hovered_row: state.hovered_row,
    };
    let _ = state
        .renderer
        .render_and_present(state.hwnd, state.win_x, state.win_y, &frame);
}

fn show_notification(state: &mut AppState, msg: String, mood_str: &str, duration_ms: u32) {
    state.target_w = estimate_toast_width(&msg);
    state.notify_msg = Some(msg);
    state.mood = parse_mood(mood_str);
    state.target_text_opacity = 1.0;
    state.target_hover = 0.0;
    unsafe {
        let _ = KillTimer(state.hwnd, TIMER_NOTIFY_END);
        SetTimer(state.hwnd, TIMER_NOTIFY_END, duration_ms, None);
    }
    start_anim_timer(state);
}

fn apply_theme_mode(state: &mut AppState, mode: &str, persist: bool) {
    state.settings.theme_mode = mode.to_string();
    if let Ok(mut t) = state.bridge_theme.lock() {
        *t = mode.to_string();
    }
    match mode {
        "light" => state.palette = Palette::light(),
        "dark" => state.palette = Palette::dark(),
        _ => {
            state.last_rendered_rgb = None;
            sample_and_apply_chameleon(state);
        }
    }
    sync_chameleon_timer(state.hwnd, mode);
    if persist {
        let _ = config::save_settings(&state.settings);
    }
    render_now(state);
}

fn sample_and_apply_chameleon(state: &mut AppState) -> bool {
    let scale = state.dpi / 96.0;
    let capsule_left = (WIN_LOGICAL_W - state.capsule_w) * 0.5;
    let Some(sample) = chameleon::sample_backdrop_rgb(
        state.win_x,
        state.win_y,
        scale,
        capsule_left,
        CAPSULE_TOP_GAP,
        state.capsule_w,
        CAPSULE_IDLE_H,
    ) else {
        return false;
    };

    let next_ema = chameleon::smooth_ema(state.ema_rgb, sample);
    state.ema_rgb = Some(next_ema);
    let smoothed = [
        next_ema[0].round().clamp(0.0, 255.0) as u8,
        next_ema[1].round().clamp(0.0, 255.0) as u8,
        next_ema[2].round().clamp(0.0, 255.0) as u8,
    ];

    // Skip redraw if color delta is below threshold (keeps idle CPU at 0%!)
    if let Some(prev) = state.last_rendered_rgb {
        if !chameleon::color_diff_exceeds(prev, smoothed, 4) {
            return false;
        }
    }

    state.last_rendered_rgb = Some(smoothed);
    state.palette = chameleon::compute_chameleon_palette(smoothed[0], smoothed[1], smoothed[2]);
    true
}

fn copy_text_to_clipboard(hwnd: HWND, text: &str) {
    let wide = to_wide_null(text);
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                let _ = SetClipboardData(13, HANDLE(hmem.0));
            }
        }
        let _ = CloseClipboard();
    }
}

fn add_tray_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: load_app_icon(),
        ..Default::default()
    };
    let tip = to_wide_null("Yoomi Island (Native Win32)");
    let len = tip.len().min(nid.szTip.len());
    nid.szTip[..len].copy_from_slice(&tip[..len]);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn show_tray_menu(hwnd: HWND) {
    let (theme_mode, ai_enabled, fs_hide) = STATE.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| {
                (
                    s.settings.theme_mode.clone(),
                    s.settings.ai_bridge_enabled,
                    s.settings.fullscreen_hide,
                )
            })
            .unwrap_or_else(|| ("chameleon".to_string(), true, true))
    });
    let auto_on = autostart::is_autostart_enabled();

    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let flag_if = |cond: bool| MF_STRING | if cond { MF_CHECKED } else { MF_UNCHECKED };

        let _ = AppendMenuW(
            menu,
            flag_if(theme_mode == "chameleon"),
            IDM_THEME_CHAMELEON,
            w!("主题：变色龙自适应 (chameleon)"),
        );
        let _ = AppendMenuW(
            menu,
            flag_if(theme_mode == "light"),
            IDM_THEME_LIGHT,
            w!("主题：浅色冰透 (light)"),
        );
        let _ = AppendMenuW(
            menu,
            flag_if(theme_mode == "dark"),
            IDM_THEME_DARK,
            w!("主题：深色夜空 (dark)"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            flag_if(ai_enabled),
            IDM_TOGGLE_AI_BRIDGE,
            w!("启用本地 AI Bridge"),
        );
        let _ = AppendMenuW(
            menu,
            flag_if(fs_hide),
            IDM_TOGGLE_FULLSCREEN_HIDE,
            w!("全屏自动收起为柔光条"),
        );
        let _ = AppendMenuW(menu, flag_if(auto_on), IDM_TOGGLE_AUTOSTART, w!("开机自动启动"));
        let _ = AppendMenuW(menu, MF_STRING, IDM_TEST_NOTIFY, w!("发送测试通知"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN_WORKBENCH, w!("打开独立工作台"));
        let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN_NOTES, w!("打开便签目录"));
        let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN_CONFIG, w!("打开配置文件"));
        let _ = AppendMenuW(menu, MF_STRING, IDM_COPY_MCP, w!("复制 Antigravity MCP 配置"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, IDM_EXIT, w!("退出 Yoomi Island"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
    }
}

fn handle_command(hwnd: HWND, cmd: usize) {
    match cmd {
        IDM_THEME_CHAMELEON | IDM_THEME_LIGHT | IDM_THEME_DARK => {
            let mode = match cmd {
                IDM_THEME_LIGHT => "light",
                IDM_THEME_DARK => "dark",
                _ => "chameleon",
            };
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    apply_theme_mode(state, mode, true);
                }
            });
        }
        IDM_TOGGLE_AI_BRIDGE => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let next = !state.settings.ai_bridge_enabled;
                    state.settings.ai_bridge_enabled = next;
                    state.bridge_enabled.store(next, Ordering::Relaxed);
                    let _ = config::save_settings(&state.settings);
                }
            });
        }
        IDM_TOGGLE_FULLSCREEN_HIDE => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.settings.fullscreen_hide = !state.settings.fullscreen_hide;
                    let _ = config::save_settings(&state.settings);
                    render_now(state);
                }
            });
        }
        IDM_TOGGLE_AUTOSTART => {
            let next = !autostart::is_autostart_enabled();
            if autostart::set_autostart(next).is_ok() {
                STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        state.settings.autostart = next;
                        let _ = config::save_settings(&state.settings);
                    }
                });
            }
        }
        IDM_OPEN_WORKBENCH => {
            launch_standalone_workbench();
        }
        IDM_OPEN_NOTES => {
            let dir = STATE.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|s| s.settings.notes_dir.clone())
                    .unwrap_or_else(config::default_notes_dir)
            });
            let _ = notes::ensure_notes_dir(std::path::Path::new(&dir));
            let wide_dir = to_wide_null(&dir);
            unsafe {
                let _ = ShellExecuteW(
                    hwnd,
                    w!("open"),
                    PCWSTR(wide_dir.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNOACTIVATE,
                );
            }
        }
        IDM_TEST_NOTIFY => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    show_notification(state, "原生 Win32 灵动岛已就绪".to_string(), "love", 3200);
                }
            });
        }
        IDM_OPEN_CONFIG => {
            let path = config::settings_file_path();
            if !path.exists() {
                let _ = config::save_settings(&config::load_settings());
            }
            let wide_path = to_wide_null(&path.to_string_lossy());
            unsafe {
                let _ = ShellExecuteW(
                    hwnd,
                    w!("open"),
                    PCWSTR(wide_path.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNOACTIVATE,
                );
            }
        }
        IDM_COPY_MCP => {
            let snippet = config::build_antigravity_mcp_snippet();
            copy_text_to_clipboard(hwnd, &snippet);
        }
        IDM_EXIT => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_APP_AI_NOTIFY => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let next = state.pending_notify.lock().ok().and_then(|mut g| g.take());
                    if let Some(n) = next {
                        show_notification(state, n.message, &n.mood, n.duration_ms);
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_THEME => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let next = state.pending_theme.lock().ok().and_then(|mut g| g.take());
                    if let Some(mode) = next {
                        apply_theme_mode(state, &mode, true);
                    }
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_BLINK => {
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            if state.blink_phase == 0 {
                                state.blink_phase = 1;
                                start_anim_timer(state);
                            }
                        }
                    });
                    schedule_next_blink(hwnd);
                }
                TIMER_CHAMELEON => {
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            let mut need_redraw = false;
                            if state.settings.fullscreen_hide {
                                let fs = detect_fullscreen_foreground();
                                if fs != state.is_fullscreen {
                                    state.is_fullscreen = fs;
                                    let scale = state.dpi / 96.0;
                                    let phys_w = (WIN_LOGICAL_W * scale).round() as i32;
                                    let (nx, ny) = compute_top_center(phys_w, fs);
                                    state.win_x = nx;
                                    state.win_y = ny;
                                    need_redraw = true;
                                }
                            }
                            if state.settings.theme_mode == "chameleon"
                                && sample_and_apply_chameleon(state)
                            {
                                need_redraw = true;
                            }
                            if need_redraw {
                                render_now(state);
                            }
                        }
                    });
                }
                TIMER_NOTIFY_END => {
                    let _ = KillTimer(hwnd, TIMER_NOTIFY_END);
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            state.target_w = CAPSULE_IDLE_W;
                            state.target_text_opacity = 0.0;
                            state.mood = PetMood::Idle;
                            start_anim_timer(state);
                        }
                    });
                }
                TIMER_GAZE => {
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() {
                        STATE.with(|cell| {
                            if let Some(state) = cell.borrow_mut().as_mut() {
                                let scale = state.dpi / 96.0;
                                let lx = (pt.x - state.win_x) as f32 / scale;
                                let ly = (pt.y - state.win_y) as f32 / scale;
                                let cx = WIN_LOGICAL_W * 0.5;
                                let cy = CAPSULE_TOP_GAP + CAPSULE_IDLE_H * 0.5;
                                let dx = lx - cx;
                                let dy = ly - cy;
                                let half_w = state.capsule_w * 0.5;
                                let half_h = CAPSULE_IDLE_H * 0.5;
                                // Distance from capsule edge
                                let edge_dx = (dx.abs() - half_w).max(0.0);
                                let edge_dy = (dy.abs() - half_h).max(0.0);
                                let dist = (edge_dx * edge_dx + edge_dy * edge_dy).sqrt();
                                let near = dist <= 180.0;

                                if near {
                                    let p = (1.0 - dist / 180.0).clamp(0.0, 1.0);
                                    let next_prox = p * p * (3.0 - 2.0 * p); // smoothstep
                                    let next_dx = (dx / 180.0).clamp(-1.0, 1.0);
                                    let next_dy = (dy / 120.0).clamp(-1.0, 1.0);
                                    if !state.last_near
                                        || (next_prox - state.target_proximity).abs() > 0.015
                                        || (lx - state.target_cursor_lx).abs() > 1.5
                                        || (ly - state.target_cursor_ly).abs() > 1.5
                                    {
                                        state.last_near = true;
                                        state.target_proximity = next_prox;
                                        state.target_eye_dx = next_dx;
                                        state.target_eye_dy = next_dy;
                                        state.target_cursor_lx = lx;
                                        state.target_cursor_ly = ly;
                                        start_anim_timer(state);
                                    }
                                } else if state.last_near {
                                    state.last_near = false;
                                    state.target_proximity = 0.0;
                                    state.target_eye_dx = 0.0;
                                    state.target_eye_dy = 0.0;
                                    start_anim_timer(state);
                                }
                            }
                        });
                    }
                }
                TIMER_COPIED_CLEAR => {
                    let _ = KillTimer(hwnd, TIMER_COPIED_CLEAR);
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            state.copied_row = None;
                            for r in &mut state.panel_rows {
                                r.is_copied = false;
                            }
                            render_now(state);
                        }
                    });
                }
                TIMER_ANIM => {
                    STATE.with(|cell| {
                        if let Some(state) = cell.borrow_mut().as_mut() {
                            state.capsule_w += (state.target_w - state.capsule_w) * 0.34;
                            state.capsule_h += (state.target_h - state.capsule_h) * 0.34;
                            state.panel_opacity +=
                                (state.target_panel_opacity - state.panel_opacity) * 0.36;
                            state.hover += (state.target_hover - state.hover) * 0.28;
                            state.proximity += (state.target_proximity - state.proximity) * 0.20;
                            state.eye_dx += (state.target_eye_dx - state.eye_dx) * 0.24;
                            state.eye_dy += (state.target_eye_dy - state.eye_dy) * 0.24;
                            state.cursor_lx += (state.target_cursor_lx - state.cursor_lx) * 0.28;
                            state.cursor_ly += (state.target_cursor_ly - state.cursor_ly) * 0.28;
                            state.text_opacity +=
                                (state.target_text_opacity - state.text_opacity) * 0.26;

                            match state.blink_phase {
                                1 => {
                                    state.blink += 0.34;
                                    if state.blink >= 1.0 {
                                        state.blink = 1.0;
                                        state.blink_phase = 2;
                                    }
                                }
                                2 => {
                                    state.blink -= 0.28;
                                    if state.blink <= 0.0 {
                                        state.blink = 0.0;
                                        state.blink_phase = 0;
                                    }
                                }
                                _ => {}
                            }

                            render_now(state);
                            stop_anim_timer_if_settled(state);
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(arrow);
            }
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                STATE.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        state.drag_down = true;
                        state.dragging = false;
                        state.drag_start_cursor = (pt.x, pt.y);
                        state.drag_start_win = (state.win_x, state.win_y);
                    }
                });
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let was_dragging = STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let d = state.dragging;
                    state.drag_down = false;
                    state.dragging = false;
                    d
                } else {
                    false
                }
            });
            if was_dragging {
                return LRESULT(0);
            }
            let mx = (lparam.0 & 0xFFFF) as i16 as f32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let scale = state.dpi / 96.0;
                    let lx = mx / scale;
                    let ly = my / scale;
                    let cx = WIN_LOGICAL_W * 0.5;
                    let left = cx - state.capsule_w * 0.5;
                    let right = left + state.capsule_w;
                    let top = CAPSULE_TOP_GAP;

                    if !state.expanded {
                        let inside = lx >= left
                            && lx <= right
                            && ly >= top
                            && ly <= top + state.capsule_h;
                        if inside {
                            set_panel_expanded(state, true);
                        }
                        return;
                    }

                    // Close "×" button
                    if lx >= right - 36.0 && lx <= right - 6.0 && ly >= top && ly <= top + 44.0 {
                        set_panel_expanded(state, false);
                        return;
                    }

                    // Top-right "打开目录" button
                    if lx >= right - 110.0
                        && lx <= right - 44.0
                        && ly >= top + 8.0
                        && ly <= top + 36.0
                    {
                        let dir = state.settings.notes_dir.clone();
                        let _ = notes::ensure_notes_dir(std::path::Path::new(&dir));
                        let wide_dir = to_wide_null(&dir);
                        unsafe {
                            let _ = ShellExecuteW(
                                hwnd,
                                w!("open"),
                                PCWSTR(wide_dir.as_ptr()),
                                PCWSTR::null(),
                                PCWSTR::null(),
                                SW_SHOWNOACTIVATE,
                            );
                        }
                        return;
                    }

                    // Meta bar "进入工作台 →" link
                    let meta_y = top + 44.0 + 6.0;
                    if lx >= right - 130.0
                        && lx <= right - 12.0
                        && ly >= meta_y
                        && ly <= meta_y + 24.0
                    {
                        set_panel_expanded(state, false);
                        launch_standalone_workbench();
                        return;
                    }

                    // Note cards (46px height, 6px gap)
                    let list_top = meta_y + 28.0;
                    let card_h = 46.0_f32;
                    let card_gap = 6.0_f32;
                    if lx >= left + 16.0 && lx <= right - 16.0 && ly >= list_top {
                        let rel = ly - list_top;
                        let stride = card_h + card_gap;
                        let idx = (rel / stride).floor() as usize;
                        let in_row = (rel - idx as f32 * stride) <= card_h;
                        if in_row && idx < state.panel_notes.len().min(4) {
                            // Pin toggle button ("置")
                            if lx >= right - 48.0 && lx <= right - 22.0 {
                                let note = state.panel_notes[idx].clone();
                                let dir = std::path::PathBuf::from(&state.settings.notes_dir);
                                let _ = notes::save_note(
                                    &dir,
                                    notes::NoteSaveInput {
                                        id: Some(note.id),
                                        title: note.title,
                                        content: note.content,
                                        pinned: !note.pinned,
                                        tags: note.tags,
                                    },
                                );
                                refresh_panel_notes(state);
                                render_now(state);
                                return;
                            }
                            // Copy pill or card click -> copy content!
                            let content = state.panel_notes[idx].content.clone();
                            copy_text_to_clipboard(hwnd, &content);
                            state.copied_row = Some(idx);
                            for (i, r) in state.panel_rows.iter_mut().enumerate() {
                                r.is_copied = i == idx;
                            }
                            unsafe {
                                let _ = KillTimer(hwnd, TIMER_COPIED_CLEAR);
                                SetTimer(hwnd, TIMER_COPIED_CLEAR, 1600, None);
                            }
                            render_now(state);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let handled_drag = STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if state.drag_down {
                        let mut pt = POINT::default();
                        if GetCursorPos(&mut pt).is_ok() {
                            let dx = pt.x - state.drag_start_cursor.0;
                            let dy = pt.y - state.drag_start_cursor.1;
                            if !state.dragging && (dx.abs() >= 5 || dy.abs() >= 5) {
                                state.dragging = true;
                            }
                            if state.dragging {
                                state.win_x = state.drag_start_win.0 + dx;
                                state.win_y = state.drag_start_win.1 + dy;
                                render_now(state);
                            }
                        }
                        return true;
                    }
                }
                false
            });
            if handled_drag {
                return LRESULT(0);
            }
            let mx = (lparam.0 & 0xFFFF) as i16 as f32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let scale = state.dpi / 96.0;
                    let lx = mx / scale;
                    let ly = my / scale;
                    let cx = WIN_LOGICAL_W * 0.5;
                    let left = cx - state.capsule_w * 0.5;
                    let right = left + state.capsule_w;
                    let cy = CAPSULE_TOP_GAP + state.capsule_h * 0.5;
                    let inside = lx >= left
                        && lx <= right
                        && ly >= CAPSULE_TOP_GAP
                        && ly <= CAPSULE_TOP_GAP + state.capsule_h;

                    if state.expanded {
                        let list_top = CAPSULE_TOP_GAP + 44.0 + 6.0 + 28.0;
                        let stride = 52.0_f32;
                        let new_hov = if lx >= left + 16.0 && lx <= right - 16.0 && ly >= list_top {
                            let rel = ly - list_top;
                            let idx = (rel / stride).floor() as usize;
                            let in_row = (rel - idx as f32 * stride) <= 46.0;
                            if in_row && idx < state.panel_rows.len().min(4) {
                                Some(idx)
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        if new_hov != state.hovered_row {
                            state.hovered_row = new_hov;
                            render_now(state);
                        }
                        return;
                    }

                    if inside && !state.hovered {
                        state.hovered = true;
                        if state.notify_msg.is_none() {
                            state.target_hover = 1.0;
                        }
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                    }

                    state.target_eye_dx = ((lx - cx) / 140.0).clamp(-1.0, 1.0);
                    state.target_eye_dy = ((ly - cy) / 48.0).clamp(-1.0, 1.0);
                    state.target_cursor_lx = lx;
                    state.target_cursor_ly = ly;
                    if inside {
                        state.target_proximity = 1.0;
                        state.last_near = true;
                        start_anim_timer(state);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            STATE.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.hovered = false;
                    state.target_hover = 0.0;
                    if state.notify_msg.is_none() {
                        state.mood = PetMood::Idle;
                    }
                    start_anim_timer(state);
                }
            });
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            if (lparam.0 & 0xFFFF) as u32 == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            handle_command(hwnd, wparam.0 & 0xFFFF);
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd);
            let _ = KillTimer(hwnd, TIMER_ANIM);
            let _ = KillTimer(hwnd, TIMER_BLINK);
            let _ = KillTimer(hwnd, TIMER_CHAMELEON);
            let _ = KillTimer(hwnd, TIMER_NOTIFY_END);
            let _ = KillTimer(hwnd, TIMER_GAZE);
            let _ = KillTimer(hwnd, TIMER_COPIED_CLEAR);
            STATE.with(|cell| {
                cell.borrow_mut().take();
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    // 1. Single-instance mutex
    let _mutex = unsafe { CreateMutexW(None, true, w!("Local\\YoomiIslandNativeSingletonMutex")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return;
    }

    // 2. Per-Monitor V2 DPI awareness
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let hinstance: HINSTANCE = unsafe { GetModuleHandleW(None).unwrap().into() };
    let class_name = w!("YoomiIslandNativeWindow");

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            class_name,
            w!("Yoomi Island"),
            WS_POPUP,
            0,
            0,
            WIN_LOGICAL_W as i32,
            WIN_LOGICAL_H as i32,
            None,
            None,
            hinstance,
            None,
        )
    }
    .expect("CreateWindowExW failed");

    let dpi = unsafe { GetDpiForWindow(hwnd) as f32 }.max(96.0);
    let scale = dpi / 96.0;
    let phys_w = (WIN_LOGICAL_W * scale).round() as i32;
    let phys_h = (WIN_LOGICAL_H * scale).round() as i32;
    let (win_x, win_y) = compute_top_center(phys_w, false);

    let settings = config::load_settings();
    let initial_mode = settings.theme_mode.clone();
    let initial_notes_dir = settings.notes_dir.clone();
    let _ = notes::ensure_notes_dir(std::path::Path::new(&initial_notes_dir));
    let initial_palette = match initial_mode.as_str() {
        "light" => Palette::light(),
        _ => Palette::dark(),
    };

    let bridge_enabled = Arc::new(AtomicBool::new(settings.ai_bridge_enabled));
    let bridge_theme = Arc::new(Mutex::new(initial_mode.clone()));
    let bridge_notes_dir = Arc::new(Mutex::new(initial_notes_dir));
    let pending_notify = Arc::new(Mutex::new(None));
    let pending_theme = Arc::new(Mutex::new(None));

    let renderer = IslandRenderer::new(phys_w, phys_h, dpi).expect("IslandRenderer init failed");

    STATE.with(|cell| {
        let mut st = AppState {
            hwnd,
            renderer,
            settings,
            dpi,
            win_x,
            win_y,
            capsule_w: CAPSULE_IDLE_W,
            target_w: CAPSULE_IDLE_W,
            capsule_h: CAPSULE_IDLE_H,
            target_h: CAPSULE_IDLE_H,
            expanded: false,
            panel_opacity: 0.0,
            target_panel_opacity: 0.0,
            panel_notes: Vec::new(),
            panel_rows: Vec::new(),
            hovered_row: None,
            copied_row: None,
            drag_down: false,
            dragging: false,
            drag_start_cursor: (0, 0),
            drag_start_win: (0, 0),
            hover: 0.0,
            target_hover: 0.0,
            hovered: false,
            proximity: 0.0,
            target_proximity: 0.0,
            cursor_lx: WIN_LOGICAL_W * 0.5,
            cursor_ly: CAPSULE_TOP_GAP + CAPSULE_IDLE_H * 0.5,
            target_cursor_lx: WIN_LOGICAL_W * 0.5,
            target_cursor_ly: CAPSULE_TOP_GAP + CAPSULE_IDLE_H * 0.5,
            blink: 0.0,
            blink_phase: 0,
            eye_dx: 0.0,
            eye_dy: 0.0,
            target_eye_dx: 0.0,
            target_eye_dy: 0.0,
            last_near: false,
            mood: PetMood::Idle,
            anim_running: false,
            notify_msg: None,
            text_opacity: 0.0,
            target_text_opacity: 0.0,
            palette: initial_palette,
            ema_rgb: None,
            last_rendered_rgb: None,
            is_fullscreen: false,
            bridge_enabled: Arc::clone(&bridge_enabled),
            bridge_theme: Arc::clone(&bridge_theme),
            bridge_notes_dir: Arc::clone(&bridge_notes_dir),
            pending_notify: Arc::clone(&pending_notify),
            pending_theme: Arc::clone(&pending_theme),
        };
        if initial_mode == "chameleon" {
            sample_and_apply_chameleon(&mut st);
        }
        render_now(&mut st);
        *cell.borrow_mut() = Some(st);
    });

    // Start local 127.0.0.1 Bearer AI Bridge (compatible with yoomi-cli.exe)
    ai_bridge::start_ai_bridge(BridgeContext {
        hwnd_raw: hwnd.0 as isize,
        enabled: bridge_enabled,
        theme_mode: bridge_theme,
        notes_dir: bridge_notes_dir,
        pending_notify,
        pending_theme,
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    add_tray_icon(hwnd);
    schedule_next_blink(hwnd);
    sync_chameleon_timer(hwnd, &initial_mode);
    unsafe {
        SetTimer(hwnd, TIMER_GAZE, 60, None);
    }

    // Blocking GetMessageW loop (0% idle CPU!)
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
