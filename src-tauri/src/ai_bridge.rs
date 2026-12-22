use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::{desktop, notes, settings, workbench};

const DEFAULT_BRIDGE_PORT: u16 = 17821;
const BRIDGE_FILE_NAME: &str = "bridge.json";
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct BridgeRuntime {
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub endpoint: String,
}

pub struct AiBridgeState(pub Mutex<BridgeRuntime>);

impl AiBridgeState {
    pub fn new() -> Self {
        Self(Mutex::new(BridgeRuntime {
            running: false,
            port: 0,
            token: String::new(),
            endpoint: String::new(),
        }))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeFilePayload {
    pub port: u16,
    pub token: String,
    pub pid: u32,
    pub version: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiBridgeInfo {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub endpoint: String,
    pub cli_path: String,
    pub mcp_config_json: String,
    pub antigravity_config_path: String,
    pub antigravity_connected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiNotifyPayload {
    pub message: String,
    pub mood: String,
    pub duration_ms: u64,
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
struct IslandControlRequest {
    action: String,
    #[serde(default)]
    tab: Option<String>,
    #[serde(default)]
    note_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThemeRequest {
    theme_mode: String,
}

#[derive(Debug, Clone, Serialize)]
struct TrayActionEventPayload {
    action: String,
}

struct ParsedHttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

pub fn start_ai_bridge(app: AppHandle) {
    let listener = TcpListener::bind(("127.0.0.1", DEFAULT_BRIDGE_PORT))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)));

    let listener = match listener {
        Ok(l) => l,
        Err(err) => {
            eprintln!("[yoomi-ai-bridge] Failed to bind localhost listener: {err}");
            return;
        }
    };

    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(_) => return,
    };

    let token = Uuid::new_v4().simple().to_string();
    let endpoint = format!("http://127.0.0.1:{port}");

    if let Some(state) = app.try_state::<AiBridgeState>() {
        if let Ok(mut guard) = state.0.lock() {
            guard.running = true;
            guard.port = port;
            guard.token = token.clone();
            guard.endpoint = endpoint.clone();
        }
    }

    let bridge_payload = BridgeFilePayload {
        port,
        token: token.clone(),
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        endpoint,
    };
    let _ = write_bridge_file(&app, &bridge_payload);

    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(stream) = incoming else {
                continue;
            };
            let app_clone = app.clone();
            let expected_token = token.clone();
            thread::spawn(move || {
                handle_client(stream, &app_clone, &expected_token);
            });
        }
    });
}

fn write_bridge_file(app: &AppHandle, payload: &BridgeFilePayload) -> Result<(), String> {
    let dir = settings::app_config_dir_path(app);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;

    let target = dir.join(BRIDGE_FILE_NAME);
    let tmp = dir.join("bridge.json.tmp");
    let json_str = serde_json::to_string_pretty(payload)
        .map_err(|e| format!("Failed to serialize bridge.json: {e}"))?;

    if fs::write(&tmp, &json_str).is_ok() {
        if fs::rename(&tmp, &target).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }

    fs::write(&target, &json_str).map_err(|e| format!("Failed to write bridge.json: {e}"))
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

fn read_http_request(stream: &mut TcpStream) -> Result<ParsedHttpRequest, (u16, &'static str)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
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
            return Err((431, "Request Header Fields Too Large"));
        }
    };

    let header_str = std::str::from_utf8(&buf[..header_end - 4]).map_err(|_| (400, "Bad UTF-8"))?;
    let mut lines = header_str.split("\r\n");
    let req_line = lines.next().ok_or((400, "Missing Request Line"))?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().ok_or((400, "Missing Method"))?.to_ascii_uppercase();
    let target = parts.next().ok_or((400, "Missing Target"))?;

    let (raw_path, query_map) = match target.split_once('?') {
        Some((p, q)) => (p, parse_query_map(q)),
        None => (target, HashMap::new()),
    };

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

    let already_read = buf.len() - header_end;
    let mut body = Vec::with_capacity(content_len);
    let initial_take = already_read.min(content_len);
    body.extend_from_slice(&buf[header_end..header_end + initial_take]);

    while body.len() < content_len {
        let remaining = content_len - body.len();
        let to_read = remaining.min(chunk.len());
        let n = stream
            .read(&mut chunk[..to_read])
            .map_err(|_| (400, "Incomplete Body"))?;
        if n == 0 {
            return Err((400, "Unexpected EOF in Body"));
        }
        body.extend_from_slice(&chunk[..n]);
    }

    Ok(ParsedHttpRequest {
        method,
        path: raw_path.to_string(),
        query: query_map,
        headers,
        body,
    })
}

fn write_json_response(stream: &mut TcpStream, status: u16, reason: &str, body: &Value) {
    let bytes = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&bytes);
    let _ = stream.flush();
}

fn verify_bearer_token(headers: &HashMap<String, String>, expected_token: &str) -> bool {
    let Some(auth) = headers.get("authorization") else {
        return false;
    };
    let trimmed = auth.trim();
    if trimmed.len() <= 7 || !trimmed[..7].eq_ignore_ascii_case("bearer ") {
        return false;
    }
    let provided = trimmed[7..].trim();
    !expected_token.is_empty() && provided == expected_token
}

pub fn build_schema_manifest() -> Value {
    json!({
        "name": "yoomi-island",
        "productName": "Yoomi Island",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "AI-native Windows Dynamic Island desktop assistant & modular Markdown workbench",
        "architecture": {
            "residentIslandWindow": { "label": "main", "size": [600, 340] },
            "onDemandWorkbenchWindow": { "label": "workbench", "size": [980, 660], "destroyedOnClose": true },
            "localBridge": { "host": "127.0.0.1", "defaultPort": DEFAULT_BRIDGE_PORT, "auth": "Bearer token via bridge.json" }
        },
        "widgets": [
            {
                "id": "notes",
                "name": "随手记",
                "storage": "Local Markdown (.md) with YAML frontmatter",
                "capabilities": ["list", "search", "save", "delete", "pin"]
            }
        ],
        "tools": [
            {
                "name": "yoomi_get_state",
                "description": "Get Yoomi Island live state, theme mode, fullscreen status, workbench status, and note counts.",
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
            },
            {
                "name": "yoomi_notify",
                "description": "Pop a live Dynamic Island notification pill and trigger Yoomi pet mood animation at the top of the user's screen.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "message": { "type": "string", "description": "Short message to display on Yoomi Island (<= 120 chars)" },
                        "mood": { "type": "string", "enum": ["happy", "love", "info"], "description": "Yoomi pet mood reaction" },
                        "durationMs": { "type": "integer", "minimum": 1500, "maximum": 6000, "description": "Display duration in milliseconds" }
                    },
                    "required": ["message"]
                }
            },
            {
                "name": "yoomi_island_control",
                "description": "Expand or collapse the top Dynamic Island, or open/close the standalone Workbench & Settings window.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "enum": ["expand", "collapse", "open_workbench", "close_workbench"] },
                        "tab": { "type": "string", "description": "Target workbench tab ('notes' or 'settings')" },
                        "noteId": { "type": "string", "description": "Optional note ID to select when opening workbench" }
                    },
                    "required": ["action"]
                }
            },
            {
                "name": "yoomi_set_theme",
                "description": "Switch Yoomi Island theme mode across all windows.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "themeMode": { "type": "string", "enum": ["chameleon", "auto-time", "system", "light", "dark"] }
                    },
                    "required": ["themeMode"]
                }
            },
            {
                "name": "yoomi_notes_list",
                "description": "List or search local Markdown quick notes in Yoomi Island.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Optional case-insensitive search substring across title, content, and tags" },
                        "pinnedOnly": { "type": "boolean", "description": "If true, return only pinned notes" }
                    }
                }
            },
            {
                "name": "yoomi_notes_save",
                "description": "Create a new local Markdown quick note or update an existing note by id.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "Optional existing note ID to update; omit to create a new note" },
                        "title": { "type": "string", "description": "Note title" },
                        "content": { "type": "string", "description": "Markdown content body" },
                        "pinned": { "type": "boolean", "description": "Whether to pin this note to the top of the island" },
                        "tags": { "type": "array", "items": { "type": "string" }, "description": "Optional tag labels" }
                    },
                    "required": ["title", "content"]
                }
            },
            {
                "name": "yoomi_notes_delete",
                "description": "Delete a local Markdown quick note by its ID.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "ID of the note to delete" }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "yoomi_get_schema",
                "description": "Return the self-describing Yoomi Island capability manifest, registered widgets, and tool schemas.",
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        ]
    })
}

fn emit_ai_notify_internal(
    app: &AppHandle,
    raw_message: &str,
    raw_mood: Option<&str>,
    raw_duration_ms: Option<u64>,
) -> Result<AiNotifyPayload, String> {
    let trimmed = raw_message.trim();
    if trimmed.is_empty() {
        return Err("Notification message must not be empty".to_string());
    }
    let clamped_msg: String = trimmed.chars().take(120).collect();
    let mood = match raw_mood.map(str::trim) {
        Some("love") => "love",
        Some("info") => "info",
        _ => "happy",
    }
    .to_string();
    let duration_ms = raw_duration_ms.unwrap_or(2800).clamp(1500, 6000);

    let payload = AiNotifyPayload {
        message: clamped_msg,
        mood,
        duration_ms,
    };

    let _ = app.emit("island:ai-notify", &payload);
    Ok(payload)
}

fn handle_client(mut stream: TcpStream, app: &AppHandle, expected_token: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = match read_http_request(&mut stream) {
        Ok(r) => r,
        Err((code, reason)) => {
            write_json_response(&mut stream, code, reason, &json!({ "error": reason }));
            return;
        }
    };

    if !verify_bearer_token(&req.headers, expected_token) {
        write_json_response(
            &mut stream,
            401,
            "Unauthorized",
            &json!({ "error": "Unauthorized: invalid or missing Bearer token" }),
        );
        return;
    }

    let cur_settings = settings::current_settings(app);

    // Health check always responds with enabled status
    if req.method == "GET" && req.path == "/api/v1/health" {
        write_json_response(
            &mut stream,
            200,
            "OK",
            &json!({
                "ok": true,
                "enabled": cur_settings.ai_bridge_enabled,
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
            }),
        );
        return;
    }

    if !cur_settings.ai_bridge_enabled {
        write_json_response(
            &mut stream,
            403,
            "Forbidden",
            &json!({ "error": "AI bridge is disabled in settings" }),
        );
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/v1/schema") => {
            write_json_response(&mut stream, 200, "OK", &build_schema_manifest());
        }
        ("GET", "/api/v1/state") => {
            let notes_vec = notes::list_notes_internal(app).unwrap_or_default();
            let notes_count = notes_vec.len();
            let pinned_count = notes_vec.iter().filter(|n| n.pinned).count();
            let is_fullscreen = desktop::current_is_fullscreen(app);
            let workbench_open = app.get_webview_window("workbench").is_some();

            write_json_response(
                &mut stream,
                200,
                "OK",
                &json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "running": true,
                    "aiBridgeEnabled": cur_settings.ai_bridge_enabled,
                    "themeMode": cur_settings.theme_mode,
                    "notesDir": cur_settings.notes_dir,
                    "notesCount": notes_count,
                    "pinnedCount": pinned_count,
                    "isFullscreen": is_fullscreen,
                    "workbenchOpen": workbench_open,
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
        ("POST", "/api/v1/notify") => {
            let parsed: NotifyRequest = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON body: {e}") }),
                    );
                    return;
                }
            };

            match emit_ai_notify_internal(
                app,
                &parsed.message,
                parsed.mood.as_deref(),
                parsed.duration_ms,
            ) {
                Ok(sent) => write_json_response(
                    &mut stream,
                    200,
                    "OK",
                    &json!({
                        "ok": true,
                        "message": sent.message,
                        "mood": sent.mood,
                        "durationMs": sent.duration_ms,
                    }),
                ),
                Err(err) => {
                    write_json_response(&mut stream, 400, "Bad Request", &json!({ "error": err }))
                }
            }
        }
        ("POST", "/api/v1/island") => {
            let parsed: IslandControlRequest = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON body: {e}") }),
                    );
                    return;
                }
            };

            let normalized_action = parsed.action.trim().replace('-', "_");
            match normalized_action.as_str() {
                "expand" => {
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = win.show();
                    }
                    let _ = app.emit(
                        "island:tray-action",
                        TrayActionEventPayload {
                            action: "expand".to_string(),
                        },
                    );
                    write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({ "ok": true, "action": "expand" }),
                    );
                }
                "collapse" => {
                    let _ = app.emit(
                        "island:tray-action",
                        TrayActionEventPayload {
                            action: "collapse".to_string(),
                        },
                    );
                    write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({ "ok": true, "action": "collapse" }),
                    );
                }
                "open_workbench" => {
                    let app_clone = app.clone();
                    let tab = parsed.tab;
                    let note_id = parsed.note_id;
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = workbench::open_workbench_window(&app_clone, tab, note_id);
                    });
                    write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({ "ok": true, "action": "open_workbench" }),
                    );
                }
                "close_workbench" => {
                    if let Some(win) = app.get_webview_window("workbench") {
                        let _ = win.close();
                    }
                    write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({ "ok": true, "action": "close_workbench" }),
                    );
                }
                other => {
                    write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Unsupported island action '{other}'") }),
                    );
                }
            }
        }
        ("POST", "/api/v1/theme") => {
            let parsed: ThemeRequest = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON body: {e}") }),
                    );
                    return;
                }
            };

            match settings::set_theme_mode_internal(app, &parsed.theme_mode) {
                Ok(updated) => write_json_response(
                    &mut stream,
                    200,
                    "OK",
                    &json!({ "ok": true, "themeMode": updated.theme_mode }),
                ),
                Err(err) => {
                    write_json_response(&mut stream, 400, "Bad Request", &json!({ "error": err }))
                }
            }
        }
        ("GET", "/api/v1/notes") => match notes::list_notes_internal(app) {
            Ok(mut items) => {
                let pinned_only = req
                    .query
                    .get("pinned")
                    .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
                    .unwrap_or(false);
                if pinned_only {
                    items.retain(|n| n.pinned);
                }
                if let Some(q) = req.query.get("q").map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    let ql = q.to_lowercase();
                    items.retain(|n| {
                        n.title.to_lowercase().contains(&ql)
                            || n.content.to_lowercase().contains(&ql)
                            || n.tags.iter().any(|t| t.to_lowercase().contains(&ql))
                    });
                }
                let total = items.len();
                write_json_response(
                    &mut stream,
                    200,
                    "OK",
                    &json!({ "notes": items, "total": total }),
                );
            }
            Err(err) => write_json_response(
                &mut stream,
                500,
                "Internal Server Error",
                &json!({ "error": err }),
            ),
        },
        ("POST", "/api/v1/notes") => {
            let parsed: notes::NoteSaveInput = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(e) => {
                    write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        &json!({ "error": format!("Invalid JSON body: {e}") }),
                    );
                    return;
                }
            };

            if parsed.title.trim().is_empty() && parsed.content.trim().is_empty() {
                write_json_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    &json!({ "error": "Note title or content must not be empty" }),
                );
                return;
            }

            match notes::save_note_internal(app, parsed) {
                Ok(saved) => {
                    write_json_response(&mut stream, 200, "OK", &json!({ "note": saved }))
                }
                Err(err) => write_json_response(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    &json!({ "error": err }),
                ),
            }
        }
        ("DELETE", path) if path.starts_with("/api/v1/notes/") => {
            let raw_id = percent_decode(&path["/api/v1/notes/".len()..]);
            match notes::delete_note_internal(app, &raw_id) {
                Ok(clean_id) => write_json_response(
                    &mut stream,
                    200,
                    "OK",
                    &json!({ "ok": true, "id": clean_id }),
                ),
                Err(err) => {
                    write_json_response(&mut stream, 400, "Bad Request", &json!({ "error": err }))
                }
            }
        }
        _ => {
            write_json_response(
                &mut stream,
                404,
                "Not Found",
                &json!({ "error": format!("Unknown endpoint {} {}", req.method, req.path) }),
            );
        }
    }
}

fn resolve_cli_binary_path() -> PathBuf {
    let bin_name = if cfg!(windows) {
        "yoomi-cli.exe"
    } else {
        "yoomi-cli"
    };

    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return sibling;
            }
            // Fallback when running debug binary while release binary exists (or vice versa)
            if let Some(target_dir) = dir.parent() {
                let release_candidate = target_dir.join("release").join(bin_name);
                if release_candidate.is_file() {
                    return release_candidate;
                }
            }
            return sibling;
        }
    }

    PathBuf::from(bin_name)
}

fn antigravity_mcp_config_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".gemini")
        .join("config")
        .join("mcp_config.json")
}

fn build_mcp_config_snippet(cli_path: &str) -> String {
    let snippet = json!({
        "mcpServers": {
            "yoomi-island": {
                "command": cli_path,
                "args": ["mcp"]
            }
        }
    });
    serde_json::to_string_pretty(&snippet).unwrap_or_else(|_| "{}".to_string())
}

fn is_antigravity_mcp_configured(config_path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(config_path) else {
        return false;
    };
    if raw.trim().is_empty() {
        return false;
    }
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let Some(cmd) = val
        .get("mcpServers")
        .and_then(|s| s.get("yoomi-island"))
        .and_then(|y| y.get("command"))
        .and_then(|c| c.as_str())
    else {
        return false;
    };

    !cmd.trim().is_empty() && Path::new(cmd).is_file()
}

fn merge_yoomi_into_mcp_config_str(existing_raw: &str, cli_path: &str) -> Result<String, String> {
    let trimmed = existing_raw.trim();
    let mut root: Value = if trimmed.is_empty() {
        json!({})
    } else {
        serde_json::from_str(trimmed)
            .map_err(|e| format!("Existing mcp_config.json is not valid JSON: {e}"))?
    };

    let root_obj = root
        .as_object_mut()
        .ok_or_else(|| "mcp_config.json root must be a JSON object".to_string())?;

    let servers_entry = root_obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| json!({}));

    if !servers_entry.is_object() {
        *servers_entry = json!({});
    }

    if let Some(servers_obj) = servers_entry.as_object_mut() {
        servers_obj.insert(
            "yoomi-island".to_string(),
            json!({
                "command": cli_path,
                "args": ["mcp"]
            }),
        );
    }

    let mut formatted = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to serialize mcp_config.json: {e}"))?;
    formatted.push('\n');
    Ok(formatted)
}

pub fn build_ai_bridge_info(app: &AppHandle) -> AiBridgeInfo {
    let enabled = settings::current_settings(app).ai_bridge_enabled;
    let (running, port, endpoint) = app
        .try_state::<AiBridgeState>()
        .and_then(|s| s.0.lock().ok().map(|g| (g.running, g.port, g.endpoint.clone())))
        .unwrap_or((false, 0, String::new()));

    let cli_path_buf = resolve_cli_binary_path();
    let cli_path = cli_path_buf.to_string_lossy().into_owned();
    let mcp_config_json = build_mcp_config_snippet(&cli_path);

    let ag_path_buf = antigravity_mcp_config_path();
    let antigravity_connected = is_antigravity_mcp_configured(&ag_path_buf);
    let antigravity_config_path = ag_path_buf.to_string_lossy().into_owned();

    AiBridgeInfo {
        enabled,
        running,
        port,
        endpoint,
        cli_path,
        mcp_config_json,
        antigravity_config_path,
        antigravity_connected,
    }
}

#[tauri::command]
pub fn get_ai_bridge_info(app: AppHandle) -> AiBridgeInfo {
    build_ai_bridge_info(&app)
}

#[tauri::command]
pub fn configure_antigravity_mcp(app: AppHandle) -> Result<AiBridgeInfo, String> {
    let cli_path = resolve_cli_binary_path().to_string_lossy().into_owned();
    let config_path = antigravity_mcp_config_path();

    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create ~/.gemini/config directory: {e}"))?;
    }

    let existing = if config_path.is_file() {
        fs::read_to_string(&config_path)
            .map_err(|e| format!("Failed to read mcp_config.json: {e}"))?
    } else {
        String::new()
    };

    let merged = merge_yoomi_into_mcp_config_str(&existing, &cli_path)?;

    let tmp_path = config_path.with_extension("json.tmp");
    if fs::write(&tmp_path, &merged).is_ok() {
        if fs::rename(&tmp_path, &config_path).is_ok() {
            return Ok(build_ai_bridge_info(&app));
        }
        let _ = fs::remove_file(&tmp_path);
    }

    fs::write(&config_path, &merged)
        .map_err(|e| format!("Failed to write mcp_config.json: {e}"))?;

    Ok(build_ai_bridge_info(&app))
}

#[tauri::command]
pub fn test_ai_notify(
    app: AppHandle,
    message: Option<String>,
    mood: Option<String>,
) -> Result<(), String> {
    let msg = message
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("AI 已连通，小精灵随时待命 ✨");
    emit_ai_notify_internal(&app, msg, mood.as_deref().or(Some("love")), Some(3000))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_empty_and_existing_antigravity_mcp_configs_cleanly() {
        let cli = r"C:\Users\test\yoomi-cli.exe";

        // 1. Empty 0-byte mcp_config.json
        let from_empty = merge_yoomi_into_mcp_config_str("   \n ", cli).expect("merge empty");
        let parsed_empty: Value = serde_json::from_str(&from_empty).expect("valid json");
        assert_eq!(
            parsed_empty["mcpServers"]["yoomi-island"]["command"],
            Value::String(cli.to_string())
        );
        assert_eq!(
            parsed_empty["mcpServers"]["yoomi-island"]["args"],
            json!(["mcp"])
        );

        // 2. Existing MCP servers preserved intact
        let existing = r#"{
            "mcpServers": {
                "other-server": {
                    "command": "npx",
                    "args": ["-y", "other-mcp"]
                }
            },
            "customFlag": true
        }"#;
        let merged = merge_yoomi_into_mcp_config_str(existing, cli).expect("merge existing");
        let parsed: Value = serde_json::from_str(&merged).expect("valid json");
        assert_eq!(parsed["customFlag"], json!(true));
        assert_eq!(parsed["mcpServers"]["other-server"]["command"], json!("npx"));
        assert_eq!(parsed["mcpServers"]["yoomi-island"]["command"], json!(cli));
    }

    #[test]
    fn decodes_percent_encoded_utf8_queries_and_verifies_bearer() {
        let q = parse_query_map("q=%E7%81%B5%E6%84%9F+note&pinned=true");
        assert_eq!(q.get("q").map(String::as_str), Some("灵感 note"));
        assert_eq!(q.get("pinned").map(String::as_str), Some("true"));

        let mut headers = HashMap::new();
        headers.insert("authorization".to_string(), "Bearer abc123def".to_string());
        assert!(verify_bearer_token(&headers, "abc123def"));
        assert!(!verify_bearer_token(&headers, "wrong"));
    }
}
