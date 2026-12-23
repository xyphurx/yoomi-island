use crate::{config, notes};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use uuid::Uuid;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const DEFAULT_BRIDGE_PORT: u16 = 17821;
const BRIDGE_FILE_NAME: &str = "bridge.json";
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 256 * 1024;

pub const WM_APP_AI_NOTIFY: u32 = WM_APP + 10;
pub const WM_APP_THEME: u32 = WM_APP + 11;

#[derive(Debug, Clone)]
pub struct PendingNotify {
    pub message: String,
    pub mood: String,
    pub duration_ms: u32,
}

#[derive(Clone)]
pub struct BridgeContext {
    pub hwnd_raw: isize,
    pub enabled: Arc<AtomicBool>,
    pub theme_mode: Arc<Mutex<String>>,
    pub notes_dir: Arc<Mutex<String>>,
    pub pending_notify: Arc<Mutex<Option<PendingNotify>>>,
    pub pending_theme: Arc<Mutex<Option<String>>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BridgeFilePayload {
    port: u16,
    token: String,
    pid: u32,
    version: String,
    endpoint: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NotifyRequest {
    message: String,
    #[serde(default)]
    mood: Option<String>,
    #[serde(default)]
    duration_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThemeRequest {
    theme_mode: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IslandRequest {
    action: String,
}

struct ParsedRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                if let (Some(h), Some(l)) = (hi, lo) {
                    out.push(((h << 4) | l) as u8);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query_map(query_raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query_raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(k).trim().to_string();
        if !key.is_empty() {
            map.insert(key, percent_decode(v));
        }
    }
    map
}

pub fn start_ai_bridge(ctx: BridgeContext) {
    let listener = TcpListener::bind(("127.0.0.1", DEFAULT_BRIDGE_PORT))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)));
    let Ok(listener) = listener else {
        return;
    };
    let Ok(addr) = listener.local_addr() else {
        return;
    };
    let port = addr.port();
    let token = Uuid::new_v4().simple().to_string();
    let endpoint = format!("http://127.0.0.1:{port}");

    let payload = BridgeFilePayload {
        port,
        token: token.clone(),
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        endpoint,
    };
    let _ = write_bridge_file(&payload);

    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(stream) = incoming else {
                continue;
            };
            let ctx_c = ctx.clone();
            let tok_c = token.clone();
            thread::spawn(move || handle_client(stream, &ctx_c, &tok_c));
        }
    });
}

fn write_bridge_file(payload: &BridgeFilePayload) -> Result<(), String> {
    let dir = config::app_config_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(BRIDGE_FILE_NAME);
    let tmp = dir.join("bridge.json.tmp");
    let data = serde_json::to_string_pretty(payload).map_err(|e| e.to_string())?;
    if fs::write(&tmp, &data).is_ok() {
        if fs::rename(&tmp, &target).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }
    fs::write(&target, &data).map_err(|e| e.to_string())
}

fn read_http_request(stream: &mut TcpStream) -> Result<ParsedRequest, (u16, &'static str)> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        let n = stream.read(&mut chunk).map_err(|_| (400, "Bad Request"))?;
        if n == 0 {
            return Err((400, "Empty Request"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEADER_BYTES {
            return Err((431, "Header Too Large"));
        }
    };

    let header_str = std::str::from_utf8(&buf[..header_end - 4]).map_err(|_| (400, "Bad UTF-8"))?;
    let mut lines = header_str.split("\r\n");
    let req_line = lines.next().ok_or((400, "Missing Request Line"))?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().ok_or((400, "Missing Method"))?.to_ascii_uppercase();
    let target = parts.next().ok_or((400, "Missing Target"))?;
    let (raw_path, query) = match target.split_once('?') {
        Some((p, q)) => (p, parse_query_map(q)),
        None => (target, HashMap::new()),
    };
    let path = raw_path.to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if content_len > MAX_BODY_BYTES {
        return Err((413, "Payload Too Large"));
    }

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut chunk).map_err(|_| (400, "Body Read Failed"))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_len);

    Ok(ParsedRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn verify_bearer(headers: &HashMap<String, String>, expected: &str) -> bool {
    let Some(auth) = headers.get("authorization") else {
        return false;
    };
    let Some(tok) = auth.strip_prefix("Bearer ") else {
        return false;
    };
    tok.trim() == expected
}

fn write_json(stream: &mut TcpStream, code: u16, reason: &str, body: &Value) {
    let json_bytes = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json_bytes.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&json_bytes);
    let _ = stream.flush();
}

fn handle_client(mut stream: TcpStream, ctx: &BridgeContext, expected_token: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = match read_http_request(&mut stream) {
        Ok(r) => r,
        Err((code, reason)) => {
            write_json(&mut stream, code, reason, &json!({ "error": reason }));
            return;
        }
    };

    if !verify_bearer(&req.headers, expected_token) {
        write_json(
            &mut stream,
            401,
            "Unauthorized",
            &json!({ "error": "Unauthorized" }),
        );
        return;
    }

    let enabled = ctx.enabled.load(Ordering::Relaxed);
    if req.method == "GET" && req.path == "/api/v1/health" {
        write_json(
            &mut stream,
            200,
            "OK",
            &json!({
                "ok": true,
                "enabled": enabled,
                "native": true,
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
            }),
        );
        return;
    }

    if !enabled {
        write_json(
            &mut stream,
            403,
            "Forbidden",
            &json!({ "error": "AI bridge is disabled in settings" }),
        );
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/v1/state") => {
            let theme = ctx
                .theme_mode
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "chameleon".to_string());
            let notes_dir = ctx
                .notes_dir
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| config::default_notes_dir());
            let note_items = notes::list_notes(&PathBuf::from(&notes_dir)).unwrap_or_default();
            let notes_count = note_items.len();
            let pinned_count = note_items.iter().filter(|n| n.pinned).count();
            write_json(
                &mut stream,
                200,
                "OK",
                &json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "running": true,
                    "nativeWin32": true,
                    "aiBridgeEnabled": enabled,
                    "themeMode": theme,
                    "notesDir": notes_dir,
                    "notesCount": notes_count,
                    "pinnedCount": pinned_count,
                    "isFullscreen": false,
                    "workbenchOpen": false,
                    "widgets": [
                        {
                            "id": "notes",
                            "name": "随手记",
                            "capabilities": ["list", "search", "save", "delete", "pin"]
                        }
                    ]
                }),
            );
        }
        ("GET", "/api/v1/notes") => {
            let notes_dir = ctx
                .notes_dir
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| config::default_notes_dir());
            match notes::list_notes(&PathBuf::from(&notes_dir)) {
                Ok(mut items) => {
                    let pinned_only = req
                        .query
                        .get("pinned")
                        .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
                        .unwrap_or(false);
                    if pinned_only {
                        items.retain(|n| n.pinned);
                    }
                    if let Some(q) = req.query.get("q").map(|s| s.trim()).filter(|s| !s.is_empty())
                    {
                        let ql = q.to_lowercase();
                        items.retain(|n| {
                            n.title.to_lowercase().contains(&ql)
                                || n.content.to_lowercase().contains(&ql)
                                || n.tags.iter().any(|t| t.to_lowercase().contains(&ql))
                        });
                    }
                    let total = items.len();
                    write_json(
                        &mut stream,
                        200,
                        "OK",
                        &json!({ "notes": items, "total": total }),
                    );
                }
                Err(err) => write_json(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    &json!({ "error": err }),
                ),
            }
        }
        ("POST", "/api/v1/notes") => {
            let parsed: notes::NoteSaveInput = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON: {e}") }),
                    );
                    return;
                }
            };
            if parsed.title.trim().is_empty() && parsed.content.trim().is_empty() {
                write_json(
                    &mut stream,
                    400,
                    "Bad Request",
                    &json!({ "error": "Note title or content must not be empty" }),
                );
                return;
            }
            let notes_dir = ctx
                .notes_dir
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| config::default_notes_dir());
            match notes::save_note(&PathBuf::from(&notes_dir), parsed) {
                Ok(saved) => write_json(&mut stream, 200, "OK", &json!({ "note": saved })),
                Err(err) => write_json(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    &json!({ "error": err }),
                ),
            }
        }
        ("DELETE", path) if path.starts_with("/api/v1/notes/") => {
            let raw_id = percent_decode(&path["/api/v1/notes/".len()..]);
            let notes_dir = ctx
                .notes_dir
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| config::default_notes_dir());
            match notes::delete_note(&PathBuf::from(&notes_dir), &raw_id) {
                Ok(clean_id) => {
                    write_json(&mut stream, 200, "OK", &json!({ "ok": true, "id": clean_id }))
                }
                Err(err) => write_json(&mut stream, 400, "Bad Request", &json!({ "error": err })),
            }
        }
        ("GET", "/api/v1/schema") => {
            write_json(
                &mut stream,
                200,
                "OK",
                &json!({
                    "name": "Yoomi Island Native",
                    "version": env!("CARGO_PKG_VERSION"),
                    "runtime": "win32-direct2d-directwrite",
                    "endpoints": ["/api/v1/health", "/api/v1/state", "/api/v1/notify", "/api/v1/theme", "/api/v1/island"]
                }),
            );
        }
        ("POST", "/api/v1/notify") => {
            let parsed: NotifyRequest = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON: {e}") }),
                    );
                    return;
                }
            };
            let msg: String = parsed.message.trim().chars().take(120).collect();
            if msg.is_empty() {
                write_json(
                    &mut stream,
                    400,
                    "Bad Request",
                    &json!({ "error": "Notification message must not be empty" }),
                );
                return;
            }
            let mood = match parsed.mood.as_deref().map(str::trim) {
                Some("love") => "love",
                Some("info") => "info",
                _ => "happy",
            }
            .to_string();
            let duration_ms = parsed.duration_ms.unwrap_or(3200).clamp(1500, 8000) as u32;

            if let Ok(mut slot) = ctx.pending_notify.lock() {
                *slot = Some(PendingNotify {
                    message: msg.clone(),
                    mood: mood.clone(),
                    duration_ms,
                });
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(ctx.hwnd_raw as *mut _),
                    WM_APP_AI_NOTIFY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            write_json(
                &mut stream,
                200,
                "OK",
                &json!({
                    "ok": true,
                    "message": msg,
                    "mood": mood,
                    "durationMs": duration_ms,
                }),
            );
        }
        ("POST", "/api/v1/theme") => {
            let parsed: ThemeRequest = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON: {e}") }),
                    );
                    return;
                }
            };
            let mode = match parsed.theme_mode.trim() {
                "light" => "light",
                "dark" => "dark",
                _ => "chameleon",
            }
            .to_string();
            if let Ok(mut t) = ctx.theme_mode.lock() {
                *t = mode.clone();
            }
            if let Ok(mut pt) = ctx.pending_theme.lock() {
                *pt = Some(mode.clone());
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(ctx.hwnd_raw as *mut _),
                    WM_APP_THEME,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            write_json(&mut stream, 200, "OK", &json!({ "ok": true, "themeMode": mode }));
        }
        ("POST", "/api/v1/island") => {
            let parsed: IslandRequest = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON: {e}") }),
                    );
                    return;
                }
            };
            write_json(
                &mut stream,
                200,
                "OK",
                &json!({ "ok": true, "action": parsed.action }),
            );
        }
        _ => write_json(
            &mut stream,
            404,
            "Not Found",
            &json!({ "error": "Endpoint not supported in native MVP" }),
        ),
    }
}
