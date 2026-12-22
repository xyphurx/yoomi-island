use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Position, WebviewWindow};

const DEFAULT_WINDOW_WIDTH: f64 = 600.0;
const DEFAULT_WINDOW_HEIGHT: f64 = 340.0;
const DEFAULT_BACKDROP_RGB: [u8; 3] = [44, 72, 66];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub interactive: bool,
    pub pinned: bool,
    pub expanded: bool,
}

impl Default for HitRect {
    fn default() -> Self {
        Self {
            x: 204.0,
            y: 0.0,
            width: 192.0,
            height: 52.0,
            interactive: true,
            pinned: false,
            expanded: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopState {
    pub is_fullscreen: bool,
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub window_width: f64,
    pub window_height: f64,
    pub inside_hit_rect: bool,
    pub backdrop_rgb: [u8; 3],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CursorEventPayload {
    x: f64,
    y: f64,
    inside_hit_rect: bool,
    near_island: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FullscreenChangedPayload {
    is_fullscreen: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackdropColorPayload {
    r: u8,
    g: u8,
    b: u8,
}

#[derive(Debug, Clone, Serialize)]
struct EmptyPayload {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorBounds {
    pub mon_left: i32,
    pub mon_top: i32,
    pub mon_right: i32,
    pub mon_bottom: i32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
}

#[derive(Debug)]
struct SharedDesktopData {
    hit_rect: HitRect,
    is_fullscreen: bool,
    cursor_x: f64,
    cursor_y: f64,
    window_width: f64,
    window_height: f64,
    inside_hit_rect: bool,
    backdrop_rgb: [u8; 3],
}

pub struct DesktopStateHandle {
    data: Arc<Mutex<SharedDesktopData>>,
    ignoring_cursor: Arc<AtomicBool>,
}

impl DesktopStateHandle {
    pub fn new() -> Self {
        Self {
            data: Arc::new(Mutex::new(SharedDesktopData {
                hit_rect: HitRect::default(),
                is_fullscreen: false,
                cursor_x: DEFAULT_WINDOW_WIDTH / 2.0,
                cursor_y: 24.0,
                window_width: DEFAULT_WINDOW_WIDTH,
                window_height: DEFAULT_WINDOW_HEIGHT,
                inside_hit_rect: false,
                backdrop_rgb: DEFAULT_BACKDROP_RGB,
            })),
            ignoring_cursor: Arc::new(AtomicBool::new(true)),
        }
    }
}

fn is_cursor_inside_hit_rect(lx: f64, ly: f64, rect: &HitRect) -> bool {
    if !rect.interactive || rect.width <= 0.0 || rect.height <= 0.0 {
        return false;
    }

    let in_x = lx >= rect.x && lx <= rect.x + rect.width;
    if !in_x {
        return false;
    }

    // Small top-edge grace (y <= 12) when inside x-span of a thin fullscreen strip.
    let effective_bottom = if rect.y <= 2.0 && rect.height < 12.0 {
        12.0
    } else {
        rect.y + rect.height
    };
    let effective_top = if rect.y <= 2.0 { -2.0 } else { rect.y };

    ly >= effective_top && ly <= effective_bottom
}

fn is_cursor_near_island(lx: f64, ly: f64, expanded: bool, inside: bool, rect: &HitRect) -> bool {
    expanded
        || inside
        || (lx >= rect.x - 220.0
            && lx <= rect.x + rect.width + 220.0
            && ly >= -40.0
            && ly <= rect.y + rect.height + 180.0)
}

#[cfg(target_os = "windows")]
fn query_primary_monitor_bounds() -> Option<MonitorBounds> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };

    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hmon.is_null() {
            return None;
        }
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return None;
        }

        Some(MonitorBounds {
            mon_left: mi.rcMonitor.left,
            mon_top: mi.rcMonitor.top,
            mon_right: mi.rcMonitor.right,
            mon_bottom: mi.rcMonitor.bottom,
            work_left: mi.rcWork.left,
            work_top: mi.rcWork.top,
            work_right: mi.rcWork.right,
            work_bottom: mi.rcWork.bottom,
        })
    }
}

fn fallback_monitor_bounds(window: &WebviewWindow) -> Option<MonitorBounds> {
    let monitor = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())?;

    let pos = monitor.position();
    let sz = monitor.size();
    let work = monitor.work_area();

    Some(MonitorBounds {
        mon_left: pos.x,
        mon_top: pos.y,
        mon_right: pos.x + sz.width as i32,
        mon_bottom: pos.y + sz.height as i32,
        work_left: work.position.x,
        work_top: work.position.y,
        work_right: work.position.x + work.size.width as i32,
        work_bottom: work.position.y + work.size.height as i32,
    })
}

fn get_monitor_bounds(window: &WebviewWindow) -> Option<MonitorBounds> {
    #[cfg(target_os = "windows")]
    {
        if let Some(bounds) = query_primary_monitor_bounds() {
            return Some(bounds);
        }
    }
    fallback_monitor_bounds(window)
}

fn compute_target_window_pos(bounds: &MonitorBounds, win_phys_w: i32, is_fullscreen: bool) -> (i32, i32) {
    let x = bounds.work_left + ((bounds.work_right - bounds.work_left) - win_phys_w) / 2;
    let y = if is_fullscreen {
        bounds.mon_top
    } else {
        bounds.work_top
    };
    (x, y)
}

pub fn position_window_for_mode(
    window: &WebviewWindow,
    is_fullscreen: bool,
) -> Option<(i32, i32, MonitorBounds)> {
    let bounds = get_monitor_bounds(window)?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let win_phys_w = window
        .outer_size()
        .map(|s| s.width as i32)
        .unwrap_or_else(|_| (DEFAULT_WINDOW_WIDTH * scale).round() as i32);

    let (x, y) = compute_target_window_pos(&bounds, win_phys_w, is_fullscreen);

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
        };

        if let Ok(hwnd) = window.hwnd() {
            let raw_hwnd = hwnd.0 as HWND;
            let ok = unsafe {
                SetWindowPos(
                    raw_hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                )
            };
            if ok != 0 {
                return Some((x, y, bounds));
            }
        }
    }

    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    Some((x, y, bounds))
}

pub fn position_window_top_center(window: &WebviewWindow) {
    let _ = position_window_for_mode(window, false);
}

#[tauri::command]
pub fn set_hit_rect(app: AppHandle, rect: HitRect) {
    let handle = app.state::<DesktopStateHandle>();
    let inside = {
        let mut guard = match handle.data.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        guard.hit_rect = rect;
        let inside = is_cursor_inside_hit_rect(guard.cursor_x, guard.cursor_y, &guard.hit_rect);
        guard.inside_hit_rect = inside;
        inside
    };

    let should_ignore = !inside;
    let prev = handle.ignoring_cursor.swap(should_ignore, Ordering::Relaxed);
    if prev != should_ignore {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_ignore_cursor_events(should_ignore);
        }
    }
}

pub fn current_backdrop_rgb(app: &AppHandle) -> [u8; 3] {
    if let Some(handle) = app.try_state::<DesktopStateHandle>() {
        if let Ok(guard) = handle.data.lock() {
            return guard.backdrop_rgb;
        }
    }
    DEFAULT_BACKDROP_RGB
}

pub fn current_is_fullscreen(app: &AppHandle) -> bool {
    if let Some(handle) = app.try_state::<DesktopStateHandle>() {
        if let Ok(guard) = handle.data.lock() {
            return guard.is_fullscreen;
        }
    }
    false
}

#[tauri::command]
pub fn get_desktop_state(app: AppHandle) -> DesktopState {
    let handle = app.state::<DesktopStateHandle>();
    if let Ok(guard) = handle.data.lock() {
        return DesktopState {
            is_fullscreen: guard.is_fullscreen,
            cursor_x: guard.cursor_x,
            cursor_y: guard.cursor_y,
            window_width: guard.window_width,
            window_height: guard.window_height,
            inside_hit_rect: guard.inside_hit_rect,
            backdrop_rgb: guard.backdrop_rgb,
        };
    }

    DesktopState {
        is_fullscreen: false,
        cursor_x: DEFAULT_WINDOW_WIDTH / 2.0,
        cursor_y: 24.0,
        window_width: DEFAULT_WINDOW_WIDTH,
        window_height: DEFAULT_WINDOW_HEIGHT,
        inside_hit_rect: false,
        backdrop_rgb: DEFAULT_BACKDROP_RGB,
    }
}

pub fn start_desktop_watcher(app: AppHandle) {
    let handle = app.state::<DesktopStateHandle>();
    let shared_data = Arc::clone(&handle.data);
    let ignoring_cursor = Arc::clone(&handle.ignoring_cursor);

    #[allow(unused_mut)]
    let mut initial_backdrop: Option<[u8; 3]> = None;

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_ignore_cursor_events(true);
        ignoring_cursor.store(true, Ordering::Relaxed);

        #[cfg(target_os = "windows")]
        {
            let initial_fs = detect_windows_fullscreen(&app).unwrap_or(false);
            let pos_info = position_window_for_mode(&window, initial_fs);
            let scale = window
                .scale_factor()
                .ok()
                .filter(|sf| *sf > 0.25)
                .unwrap_or(1.0);

            if let Some((wx, wy, bounds)) = pos_info {
                let rect_snapshot = shared_data
                    .lock()
                    .ok()
                    .map(|g| g.hit_rect.clone())
                    .unwrap_or_default();

                if let Some(sampled) = sample_backdrop_rgb_gdi(
                    wx as f64,
                    wy as f64,
                    scale,
                    &rect_snapshot,
                    &bounds,
                    initial_fs,
                ) {
                    initial_backdrop = Some(sampled);
                }
            }

            if let Ok(mut guard) = shared_data.lock() {
                guard.is_fullscreen = initial_fs;
                if let Some(rgb) = initial_backdrop {
                    guard.backdrop_rgb = rgb;
                }
            }
        }
    }

    thread::spawn(move || {
        #[cfg(target_os = "windows")]
        run_windows_watcher(app, shared_data, ignoring_cursor, initial_backdrop);

        #[cfg(not(target_os = "windows"))]
        {
            let _ = (app, shared_data, ignoring_cursor, initial_backdrop);
        }
    });
}

#[cfg(target_os = "windows")]
fn run_windows_watcher(
    app: AppHandle,
    shared_data: Arc<Mutex<SharedDesktopData>>,
    ignoring_cursor: Arc<AtomicBool>,
    initial_backdrop: Option<[u8; 3]>,
) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut win_x: f64 = 0.0;
    let mut win_y: f64 = 0.0;
    let mut scale: f64 = 1.0;
    let mut win_w: f64 = DEFAULT_WINDOW_WIDTH;
    let mut win_h: f64 = DEFAULT_WINDOW_HEIGHT;
    let mut cached_bounds: Option<MonitorBounds> = None;

    let mut last_geom_check = Instant::now() - Duration::from_secs(10);
    let mut last_fs_check = Instant::now() - Duration::from_secs(10);
    let mut last_backdrop_check = Instant::now();

    let mut last_emitted_x = f64::NAN;
    let mut last_emitted_y = f64::NAN;
    let mut last_emitted_inside = false;
    let mut last_near = false;
    let mut last_fullscreen = shared_data
        .lock()
        .ok()
        .map(|g| g.is_fullscreen)
        .unwrap_or(false);
    let mut prev_lbutton_down = false;

    let mut ema_rgb: Option<[f64; 3]> =
        initial_backdrop.map(|c| [c[0] as f64, c[1] as f64, c[2] as f64]);
    let mut last_emitted_rgb: [u8; 3] = initial_backdrop.unwrap_or(DEFAULT_BACKDROP_RGB);

    loop {
        let Some(window) = app.get_webview_window("main") else {
            break;
        };

        // Refresh window geometry, display scale & WorkArea bounds every 500ms
        if last_geom_check.elapsed() >= Duration::from_millis(500) {
            last_geom_check = Instant::now();

            if let Ok(sf) = window.scale_factor() {
                if sf > 0.25 {
                    scale = sf;
                }
            }

            let win_phys_w = window
                .outer_size()
                .map(|sz| {
                    win_w = sz.width as f64 / scale;
                    win_h = sz.height as f64 / scale;
                    sz.width as i32
                })
                .unwrap_or_else(|_| (DEFAULT_WINDOW_WIDTH * scale).round() as i32);

            if let Some(bounds) = get_monitor_bounds(&window) {
                let (target_x, target_y) =
                    compute_target_window_pos(&bounds, win_phys_w, last_fullscreen);
                let cur_pos = window.outer_position().ok();
                let pos_drifted = cur_pos
                    .map(|p| p.x != target_x || p.y != target_y)
                    .unwrap_or(true);

                if cached_bounds != Some(bounds) || pos_drifted {
                    if let Some((nx, ny, nb)) = position_window_for_mode(&window, last_fullscreen) {
                        win_x = nx as f64;
                        win_y = ny as f64;
                        cached_bounds = Some(nb);
                    } else {
                        cached_bounds = Some(bounds);
                    }
                } else {
                    if let Some(pos) = cur_pos {
                        win_x = pos.x as f64;
                        win_y = pos.y as f64;
                    }
                    cached_bounds = Some(bounds);
                }
            } else if let Ok(pos) = window.outer_position() {
                win_x = pos.x as f64;
                win_y = pos.y as f64;
            }
        }

        // 1. Poll cursor position & emit zero-stutter proximity events
        let mut pt = POINT { x: 0, y: 0 };
        let got_cursor = unsafe { GetCursorPos(&mut pt) != 0 };

        let mut expanded = false;
        let mut inside = false;
        let mut near_island = false;
        let mut ly = 0.0;

        if got_cursor {
            let lx = (pt.x as f64 - win_x) / scale;
            ly = (pt.y as f64 - win_y) / scale;

            let (pinned, cur_expanded, cur_inside, cur_near) = {
                if let Ok(mut guard) = shared_data.lock() {
                    let hit = is_cursor_inside_hit_rect(lx, ly, &guard.hit_rect);
                    let near = is_cursor_near_island(
                        lx,
                        ly,
                        guard.hit_rect.expanded,
                        hit,
                        &guard.hit_rect,
                    );
                    guard.cursor_x = lx;
                    guard.cursor_y = ly;
                    guard.window_width = win_w;
                    guard.window_height = win_h;
                    guard.inside_hit_rect = hit;
                    (guard.hit_rect.pinned, guard.hit_rect.expanded, hit, near)
                } else {
                    (false, false, false, false)
                }
            };

            expanded = cur_expanded;
            inside = cur_inside;
            near_island = cur_near;

            // Update click-through ONLY when state changes
            let should_ignore = !inside;
            let prev_ignore = ignoring_cursor.swap(should_ignore, Ordering::Relaxed);
            if prev_ignore != should_ignore {
                let _ = window.set_ignore_cursor_events(should_ignore);
            }

            if near_island {
                let should_emit = last_emitted_x.is_nan()
                    || (lx - last_emitted_x).abs() > 2.5
                    || (ly - last_emitted_y).abs() > 2.5
                    || inside != last_emitted_inside
                    || !last_near;

                if should_emit {
                    last_emitted_x = lx;
                    last_emitted_y = ly;
                    last_emitted_inside = inside;
                    last_near = true;
                    let _ = app.emit(
                        "island:cursor",
                        CursorEventPayload {
                            x: lx,
                            y: ly,
                            inside_hit_rect: inside,
                            near_island: true,
                        },
                    );
                }
            } else if last_near {
                // Transitioned from near -> far: emit ONE recenter event, then stay completely silent
                last_near = false;
                last_emitted_inside = false;
                last_emitted_x = win_w / 2.0;
                last_emitted_y = 24.0;
                let _ = app.emit(
                    "island:cursor",
                    CursorEventPayload {
                        x: win_w / 2.0,
                        y: 24.0,
                        inside_hit_rect: false,
                        near_island: false,
                    },
                );
            }

            // Detect outside left-click rising edge while expanded & unpinned
            let lbutton_down = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) < 0 };
            let lbutton_just_pressed = lbutton_down && !prev_lbutton_down;
            prev_lbutton_down = lbutton_down;

            if lbutton_just_pressed && expanded && !pinned && !inside {
                let _ = app.emit("island:outside-click", EmptyPayload {});
            }
        }

        // 2. Fullscreen foreground window detection every ~250ms
        if last_fs_check.elapsed() >= Duration::from_millis(250) {
            last_fs_check = Instant::now();
            if let Some(is_fs) = detect_windows_fullscreen(&app) {
                if is_fs != last_fullscreen {
                    last_fullscreen = is_fs;
                    // Immediately snap window y to rcMonitor.top (0) in fullscreen or rcWork.top on exit
                    if let Some((nx, ny, nb)) = position_window_for_mode(&window, is_fs) {
                        win_x = nx as f64;
                        win_y = ny as f64;
                        cached_bounds = Some(nb);
                    }
                    if let Ok(mut guard) = shared_data.lock() {
                        guard.is_fullscreen = is_fs;
                    }
                    let _ = app.emit(
                        "island:fullscreen-changed",
                        FullscreenChangedPayload {
                            is_fullscreen: is_fs,
                        },
                    );
                }
            }
        }

        // 3. Live Win32 GDI screen backdrop color sampling every ~400ms
        if last_backdrop_check.elapsed() >= Duration::from_millis(400) {
            last_backdrop_check = Instant::now();
            if let Some(bounds) = cached_bounds.or_else(|| get_monitor_bounds(&window)) {
                let rect_snapshot = shared_data
                    .lock()
                    .ok()
                    .map(|g| g.hit_rect.clone())
                    .unwrap_or_default();

                if let Some([nr, ng, nb]) = sample_backdrop_rgb_gdi(
                    win_x,
                    win_y,
                    scale,
                    &rect_snapshot,
                    &bounds,
                    last_fullscreen,
                ) {
                    let next_ema = match ema_rgb {
                        Some(prev) => [
                            0.42 * (nr as f64) + 0.58 * prev[0],
                            0.42 * (ng as f64) + 0.58 * prev[1],
                            0.42 * (nb as f64) + 0.58 * prev[2],
                        ],
                        None => [nr as f64, ng as f64, nb as f64],
                    };
                    ema_rgb = Some(next_ema);

                    let smoothed = [
                        next_ema[0].round().clamp(0.0, 255.0) as u8,
                        next_ema[1].round().clamp(0.0, 255.0) as u8,
                        next_ema[2].round().clamp(0.0, 255.0) as u8,
                    ];

                    if let Ok(mut guard) = shared_data.lock() {
                        guard.backdrop_rgb = smoothed;
                    }

                    let diff_enough = (smoothed[0] as i16 - last_emitted_rgb[0] as i16).abs() >= 3
                        || (smoothed[1] as i16 - last_emitted_rgb[1] as i16).abs() >= 3
                        || (smoothed[2] as i16 - last_emitted_rgb[2] as i16).abs() >= 3;

                    if diff_enough {
                        last_emitted_rgb = smoothed;
                        let _ = app.emit(
                            "island:backdrop-color",
                            BackdropColorPayload {
                                r: smoothed[0],
                                g: smoothed[1],
                                b: smoothed[2],
                            },
                        );
                    }
                }
            }
        }

        // Adaptive polling cadence for ultra-low CPU usage
        let near_top = ly <= 260.0;
        let sleep_ms = if expanded || inside || near_island || near_top {
            33
        } else {
            60
        };
        thread::sleep(Duration::from_millis(sleep_ms));
    }
}

/// Samples 3 tiny screen strips just outside the active `HitRect` (left `20x6`, right `20x6`,
/// below `32x6`) into a single `72x6` compatible bitmap via Win32 GDI `BitBlt` + `GetDIBits`,
/// guaranteeing zero GDI handle leaks on every exit path.
#[cfg(target_os = "windows")]
fn sample_backdrop_rgb_gdi(
    win_x: f64,
    win_y: f64,
    scale: f64,
    rect: &HitRect,
    bounds: &MonitorBounds,
    is_fullscreen: bool,
) -> Option<[u8; 3]> {
    use std::mem::size_of;
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        RGBQUAD, SRCCOPY,
    };

    const STRIP_H: i32 = 6;
    const STRIP1_W: i32 = 20;
    const STRIP2_W: i32 = 20;
    const STRIP3_W: i32 = 32;
    const ATLAS_W: i32 = STRIP1_W + STRIP2_W + STRIP3_W; // 72

    let mon_w = bounds.mon_right - bounds.mon_left;
    let mon_h = bounds.mon_bottom - bounds.mon_top;
    if mon_w < STRIP3_W || mon_h < STRIP_H {
        return None;
    }

    // Use fallback default capsule geometry if HitRect is temporarily collapsed (e.g. hidden in fullscreen)
    let (rx, ry, rw, rh) = if rect.width > 1.0 && rect.height > 1.0 {
        (rect.x, rect.y, rect.width, rect.height)
    } else {
        (216.0, 6.0, 168.0, 40.0)
    };

    let min_y = if !is_fullscreen && (bounds.mon_bottom - bounds.work_top) >= STRIP_H {
        bounds.work_top.max(bounds.mon_top)
    } else {
        bounds.mon_top
    };
    let max_y = bounds.mon_bottom - STRIP_H;

    let clamp_strip = |raw_x: f64, raw_y: f64, w: i32| -> (i32, i32, i32) {
        let cx = (raw_x.round() as i32).clamp(bounds.mon_left, bounds.mon_right - w);
        let cy = (raw_y.round() as i32).clamp(min_y, max_y);
        (cx, cy, w)
    };

    let strips = [
        // Strip 1: left of active HitRect (20x6)
        clamp_strip(
            win_x + (rx - 36.0) * scale,
            win_y + (ry + 10.0) * scale,
            STRIP1_W,
        ),
        // Strip 2: right of active HitRect (20x6)
        clamp_strip(
            win_x + (rx + rw + 16.0) * scale,
            win_y + (ry + 10.0) * scale,
            STRIP2_W,
        ),
        // Strip 3: just below active HitRect (32x6)
        clamp_strip(
            win_x + (rx + rw * 0.5 - 16.0) * scale,
            win_y + (ry + rh + 10.0) * scale,
            STRIP3_W,
        ),
    ];

    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return None;
        }

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }

        let bmp = CreateCompatibleBitmap(screen_dc, ATLAS_W, STRIP_H);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            return None;
        }

        let old_obj = SelectObject(mem_dc, bmp);
        let mut packed_w: i32 = 0;

        for &(sx, sy, sw) in &strips {
            if BitBlt(mem_dc, packed_w, 0, sw, STRIP_H, screen_dc, sx, sy, SRCCOPY) != 0 {
                packed_w += sw;
            }
        }

        // Deselect bitmap from mem_dc BEFORE calling GetDIBits (per Win32 contract) and before DeleteObject
        SelectObject(mem_dc, old_obj);

        let mut result: Option<[u8; 3]> = None;

        if packed_w > 0 {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: ATLAS_W,
                    biHeight: -STRIP_H, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [RGBQUAD {
                    rgbBlue: 0,
                    rgbGreen: 0,
                    rgbRed: 0,
                    rgbReserved: 0,
                }],
            };

            let mut pixels = [0u8; (ATLAS_W * STRIP_H * 4) as usize];
            let lines = GetDIBits(
                mem_dc,
                bmp,
                0,
                STRIP_H as u32,
                pixels.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );

            if lines > 0 {
                let mut sum_r: u64 = 0;
                let mut sum_g: u64 = 0;
                let mut sum_b: u64 = 0;
                let mut count: u64 = 0;

                let rows = (lines as i32).min(STRIP_H) as usize;
                let cols = packed_w as usize;
                let stride = (ATLAS_W as usize) * 4;

                for row in 0..rows {
                    let row_offset = row * stride;
                    for col in 0..cols {
                        let idx = row_offset + col * 4;
                        // 32-bpp BI_RGB RGBQUAD layout in little-endian memory: [B, G, R, Reserved]
                        sum_b += pixels[idx] as u64;
                        sum_g += pixels[idx + 1] as u64;
                        sum_r += pixels[idx + 2] as u64;
                        count += 1;
                    }
                }

                if count > 0 {
                    result = Some([
                        ((sum_r + count / 2) / count).min(255) as u8,
                        ((sum_g + count / 2) / count).min(255) as u8,
                        ((sum_b + count / 2) / count).min(255) as u8,
                    ]);
                }
            }
        }

        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);

        result
    }
}

#[cfg(target_os = "windows")]
fn is_mydockfinder_identifier(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("mydock")
        || lower.contains("dock_64")
        || lower.contains("dock_32")
        || lower.contains("dockmod")
        || lower.contains("finder")
        || lower == "dock.exe"
}

#[cfg(target_os = "windows")]
fn query_process_exe_name(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return None;
    }

    unsafe {
        let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if hproc.is_null() {
            return None;
        }

        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(hproc, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(hproc);

        if ok == 0 || size == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        let base = full_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full_path)
            .to_string();
        Some(base)
    }
}

/// Returns `Some(true)` if a foreground fullscreen app is active, `Some(false)` if not,
/// or `None` if foreground is our resident `"main"` island window (keep previous fullscreen state).
/// If foreground is our independent `"workbench"` window, returns `Some(false)`.
#[cfg(target_os = "windows")]
fn detect_windows_fullscreen(app: &AppHandle) -> Option<bool> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY,
        QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowLongW,
        GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GWL_STYLE,
        WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    const IGNORED_SHELL_CLASSES: &[&str] = &[
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "TopLevelWindowForOverflowXamlIsland",
    ];

    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return Some(false);
        }

        if fg == GetDesktopWindow() || fg == GetShellWindow() {
            return Some(false);
        }

        // Distinguish our resident "main" island window vs on-demand "workbench" window
        let mut fg_pid: u32 = 0;
        GetWindowThreadProcessId(fg, &mut fg_pid);
        if fg_pid == std::process::id() {
            let is_main = app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map(|h| (h.0 as HWND) == fg)
                .unwrap_or(false);
            return if is_main { None } else { Some(false) };
        }

        if IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 {
            return Some(false);
        }

        // Ignore non-fullscreen toolbar windows & click-through desktop overlays (e.g. dock/bar layers)
        let ex_style = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
        if (ex_style & WS_EX_TOOLWINDOW) != 0 && (ex_style & WS_EX_APPWINDOW) == 0 {
            return Some(false);
        }
        if (ex_style & WS_EX_LAYERED) != 0 && (ex_style & WS_EX_TRANSPARENT) != 0 {
            return Some(false);
        }

        // Check window class against desktop/shell classes and MyDockFinder classes
        let mut class_buf = [0u16; 256];
        let class_len = GetClassNameW(fg, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            if IGNORED_SHELL_CLASSES.iter().any(|c| *c == class_name)
                || is_mydockfinder_identifier(&class_name)
            {
                return Some(false);
            }
        }

        // Ignore MyDockFinder processes (Dock_64.exe, Mydock.exe, Dockmod.exe, Dockmod64.exe, Finder, etc.)
        if let Some(exe_name) = query_process_exe_name(fg_pid) {
            if is_mydockfinder_identifier(&exe_name) {
                return Some(false);
            }
        }

        // Compare window rect against its monitor's full rcMonitor rect
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return Some(false);
        }

        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if GetMonitorInfoW(monitor, &mut mi) == 0 {
            return Some(false);
        }

        let mut win_rc = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(fg, &mut win_rc) == 0 {
            return Some(false);
        }

        let mon_rc = mi.rcMonitor;
        let tol = 2;
        let covers_monitor = win_rc.left <= mon_rc.left + tol
            && win_rc.top <= mon_rc.top + tol
            && win_rc.right >= mon_rc.right - tol
            && win_rc.bottom >= mon_rc.bottom - tol
            && (win_rc.right - win_rc.left) >= (mon_rc.right - mon_rc.left) - tol * 2
            && (win_rc.bottom - win_rc.top) >= (mon_rc.bottom - mon_rc.top) - tol * 2;

        if !covers_monitor {
            return Some(false);
        }

        let mut quns: QUERY_USER_NOTIFICATION_STATE = 0;
        let quns_fullscreen = SHQueryUserNotificationState(&mut quns) >= 0
            && (quns == QUNS_BUSY
                || quns == QUNS_RUNNING_D3D_FULL_SCREEN
                || quns == QUNS_PRESENTATION_MODE);

        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION) == WS_CAPTION;

        Some(quns_fullscreen || !has_caption)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centers_on_mydockfinder_work_area_and_snaps_fullscreen_to_top() {
        let bounds = MonitorBounds {
            mon_left: 0,
            mon_top: 0,
            mon_right: 1920,
            mon_bottom: 1080,
            work_left: 0,
            work_top: 24,
            work_right: 1920,
            work_bottom: 1080,
        };
        assert_eq!(compute_target_window_pos(&bounds, 600, false), (660, 24));
        assert_eq!(compute_target_window_pos(&bounds, 600, true), (660, 0));
    }

    #[test]
    fn proximity_box_filters_far_cursor() {
        let rect = HitRect::default(); // x=204, y=0, w=192, h=52
        assert!(is_cursor_near_island(300.0, 25.0, false, true, &rect));
        assert!(is_cursor_near_island(40.0, 120.0, false, false, &rect));
        assert!(!is_cursor_near_island(-50.0, 25.0, false, false, &rect));
        assert!(!is_cursor_near_island(300.0, 400.0, false, false, &rect));
        assert!(is_cursor_near_island(300.0, 400.0, true, false, &rect));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn detects_mydockfinder_names_and_samples_live_gdi_backdrop() {
        assert!(is_mydockfinder_identifier("Dock_64.exe"));
        assert!(is_mydockfinder_identifier("Mydock.exe"));
        assert!(is_mydockfinder_identifier("Dockmod64.exe"));
        assert!(is_mydockfinder_identifier("MyDockFinder_TopBar"));
        assert!(!is_mydockfinder_identifier("chrome.exe"));
        assert!(!is_mydockfinder_identifier("PotPlayerMini64.exe"));

        if let Some(bounds) = query_primary_monitor_bounds() {
            let rect = HitRect::default();
            let sampled = sample_backdrop_rgb_gdi(
                500.0,
                bounds.work_top as f64,
                1.0,
                &rect,
                &bounds,
                false,
            );
            assert!(sampled.is_some());
        }
    }
}
