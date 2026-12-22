use serde::Deserialize;
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

const APP_IDENTIFIER: &str = "xyz.umili.yoomi-island";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Deserialize)]
struct BridgeInfo {
    port: u16,
    token: String,
}

fn bridge_file_path() -> PathBuf {
    if let Some(custom) = env::var_os("YOOMI_BRIDGE_FILE") {
        return PathBuf::from(custom);
    }
    if let Some(cfg) = dirs::config_dir() {
        return cfg.join(APP_IDENTIFIER).join("bridge.json");
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        return PathBuf::from(appdata)
            .join(APP_IDENTIFIER)
            .join("bridge.json");
    }
    PathBuf::from("bridge.json")
}

fn load_bridge_info() -> Result<BridgeInfo, String> {
    let path = bridge_file_path();
    let raw = fs::read_to_string(&path).map_err(|_| {
        format!(
            "Yoomi Island bridge.json not found at '{}'. Launch Yoomi Island (yoomi-island.exe) first.",
            path.display()
        )
    })?;
    serde_json::from_str::<BridgeInfo>(&raw)
        .map_err(|e| format!("Failed to parse bridge.json at '{}': {e}", path.display()))
}

fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn call_bridge(method: &str, path_and_query: &str, body: Option<&Value>) -> Result<Value, String> {
    let info = load_bridge_info()?;
    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(1500)).map_err(|_| {
        format!(
            "Yoomi Island is not currently running on 127.0.0.1:{} (connection refused). Please start yoomi-island.exe.",
            info.port
        )
    })?;

    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let body_bytes = match body {
        Some(v) => serde_json::to_vec(v).map_err(|e| format!("JSON encode error: {e}"))?,
        None => Vec::new(),
    };

    let req_head = if body.is_some() {
        format!(
            "{method} {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            info.port,
            info.token,
            body_bytes.len()
        )
    } else {
        format!(
            "{method} {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            info.port, info.token
        )
    };

    stream
        .write_all(req_head.as_bytes())
        .and_then(|_| {
            if !body_bytes.is_empty() {
                stream.write_all(&body_bytes)
            } else {
                Ok(())
            }
        })
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Failed to send request to Yoomi Island bridge: {e}"))?;

    let mut resp_bytes = Vec::new();
    stream
        .read_to_end(&mut resp_bytes)
        .map_err(|e| format!("Failed to read response from Yoomi Island bridge: {e}"))?;

    let Some(split_idx) = resp_bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err("Malformed HTTP response from Yoomi Island bridge".to_string());
    };

    let head_str = String::from_utf8_lossy(&resp_bytes[..split_idx]);
    let status_code = head_str
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .unwrap_or(500);

    let payload_slice = &resp_bytes[split_idx + 4..];
    let parsed: Value = serde_json::from_slice(payload_slice)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(payload_slice) }));

    if (200..300).contains(&status_code) {
        Ok(parsed)
    } else {
        let err_msg = parsed
            .get("error")
            .and_then(|v| v.as_str())
            .map(String::from)
            .unwrap_or_else(|| format!("Bridge returned HTTP {status_code}: {parsed}"));
        Err(err_msg)
    }
}

// ============================================================================
// MCP Server (JSON-RPC 2.0 over stdio)
// ============================================================================

fn mcp_tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "yoomi_get_state",
                "description": "Get Yoomi Island live desktop state (themeMode, isFullscreen, workbenchOpen, notesCount, pinnedCount, registered widgets).",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "yoomi_notify",
                "description": "Display a live Dynamic Island notification pill and trigger a cute Yoomi pet mood reaction ('happy', 'love', or 'info') at the top of the user's screen.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "message": {
                            "type": "string",
                            "description": "Short notification message (<= 120 characters)"
                        },
                        "mood": {
                            "type": "string",
                            "enum": ["happy", "love", "info"],
                            "description": "Yoomi pet facial reaction mood (default: 'happy')"
                        },
                        "durationMs": {
                            "type": "integer",
                            "minimum": 1500,
                            "maximum": 6000,
                            "description": "Toast visibility duration in ms (default: 2800)"
                        }
                    },
                    "required": ["message"]
                }
            },
            {
                "name": "yoomi_island_control",
                "description": "Expand or collapse the top Dynamic Island capsule, or open/close the standalone Workbench & Settings window.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "enum": ["expand", "collapse", "open_workbench", "close_workbench"],
                            "description": "Window/island action to perform"
                        },
                        "tab": {
                            "type": "string",
                            "description": "Workbench tab when action is 'open_workbench' ('notes' or 'settings')"
                        },
                        "noteId": {
                            "type": "string",
                            "description": "Optional note ID to focus when opening the workbench"
                        }
                    },
                    "required": ["action"]
                }
            },
            {
                "name": "yoomi_set_theme",
                "description": "Switch Yoomi Island theme mode ('chameleon' background-adaptive fusion, 'auto-time', 'system', 'light', or 'dark').",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "themeMode": {
                            "type": "string",
                            "enum": ["chameleon", "auto-time", "system", "light", "dark"]
                        }
                    },
                    "required": ["themeMode"]
                }
            },
            {
                "name": "yoomi_notes_list",
                "description": "List or search the user's local Markdown quick notes in Yoomi Island.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": {
                            "type": "string",
                            "description": "Optional case-insensitive search substring across title, content, and tags"
                        },
                        "pinnedOnly": {
                            "type": "boolean",
                            "description": "When true, only return pinned notes"
                        }
                    }
                }
            },
            {
                "name": "yoomi_notes_save",
                "description": "Create a new local Markdown quick note or update an existing note by id in Yoomi Island.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": {
                            "type": "string",
                            "description": "Optional existing note ID to update; omit to create a new note"
                        },
                        "title": {
                            "type": "string",
                            "description": "Note title"
                        },
                        "content": {
                            "type": "string",
                            "description": "Markdown body content"
                        },
                        "pinned": {
                            "type": "boolean",
                            "description": "Pin note to top of Yoomi Island compact view"
                        },
                        "tags": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Optional list of tag names"
                        }
                    },
                    "required": ["title", "content"]
                }
            },
            {
                "name": "yoomi_notes_delete",
                "description": "Delete a local Markdown quick note by ID from Yoomi Island.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": {
                            "type": "string",
                            "description": "Note ID to delete"
                        }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "yoomi_get_schema",
                "description": "Fetch Yoomi Island's self-describing capability schema, registered widgets, and API manifest.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        ]
    })
}

fn mcp_resources_list() -> Value {
    json!({
        "resources": [
            {
                "uri": "yoomi://state",
                "name": "Yoomi Island Live State",
                "description": "Live desktop state, active theme, fullscreen status, and note counts",
                "mimeType": "application/json"
            },
            {
                "uri": "yoomi://notes",
                "name": "Yoomi Quick Notes",
                "description": "All local Markdown quick notes managed by Yoomi Island",
                "mimeType": "application/json"
            },
            {
                "uri": "yoomi://schema",
                "name": "Yoomi Capability Schema",
                "description": "Self-describing manifest of Yoomi Island widgets and AI tools",
                "mimeType": "application/json"
            }
        ]
    })
}

fn execute_mcp_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "yoomi_get_state" => call_bridge("GET", "/api/v1/state", None),
        "yoomi_get_schema" => call_bridge("GET", "/api/v1/schema", None),
        "yoomi_notify" => {
            let message = args
                .get("message")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing required string parameter 'message'".to_string())?;
            let mut body = json!({ "message": message });
            if let Some(mood) = args.get("mood").and_then(Value::as_str) {
                body["mood"] = json!(mood);
            }
            if let Some(dur) = args.get("durationMs").and_then(Value::as_u64) {
                body["durationMs"] = json!(dur);
            }
            call_bridge("POST", "/api/v1/notify", Some(&body))
        }
        "yoomi_island_control" => {
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing required string parameter 'action'".to_string())?;
            let mut body = json!({ "action": action });
            if let Some(tab) = args.get("tab").and_then(Value::as_str) {
                body["tab"] = json!(tab);
            }
            if let Some(note_id) = args.get("noteId").and_then(Value::as_str) {
                body["noteId"] = json!(note_id);
            }
            call_bridge("POST", "/api/v1/island", Some(&body))
        }
        "yoomi_set_theme" => {
            let mode = args
                .get("themeMode")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing required string parameter 'themeMode'".to_string())?;
            call_bridge("POST", "/api/v1/theme", Some(&json!({ "themeMode": mode })))
        }
        "yoomi_notes_list" => {
            let mut params = Vec::new();
            if let Some(q) = args.get("query").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                params.push(format!("q={}", url_encode(q)));
            }
            if args
                .get("pinnedOnly")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                params.push("pinned=true".to_string());
            }
            let target = if params.is_empty() {
                "/api/v1/notes".to_string()
            } else {
                format!("/api/v1/notes?{}", params.join("&"))
            };
            call_bridge("GET", &target, None)
        }
        "yoomi_notes_save" => {
            let title = args.get("title").and_then(Value::as_str).unwrap_or("");
            let content = args.get("content").and_then(Value::as_str).unwrap_or("");
            let pinned = args.get("pinned").and_then(Value::as_bool).unwrap_or(false);
            let tags: Vec<String> = args
                .get("tags")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let mut body = json!({
                "title": title,
                "content": content,
                "pinned": pinned,
                "tags": tags,
            });
            if let Some(id) = args.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                body["id"] = json!(id);
            }
            call_bridge("POST", "/api/v1/notes", Some(&body))
        }
        "yoomi_notes_delete" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing required string parameter 'id'".to_string())?;
            let target = format!("/api/v1/notes/{}", url_encode(id));
            call_bridge("DELETE", &target, None)
        }
        other => Err(format!("Unknown tool '{other}'")),
    }
}

fn handle_mcp_jsonrpc_message(msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str)?;
    let id = msg.get("id").cloned();

    // JSON-RPC notifications do not carry an id and must not receive a response
    let Some(req_id) = id else {
        return None;
    };
    if method.starts_with("notifications/") {
        return None;
    }

    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => {
            let client_proto = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("2024-11-05");
            Some(json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": client_proto,
                    "capabilities": {
                        "tools": {},
                        "resources": {}
                    },
                    "serverInfo": {
                        "name": "yoomi-island",
                        "version": SERVER_VERSION
                    },
                    "instructions": "Control Yoomi Island desktop Dynamic Island assistant, pop live Yoomi pet notifications, switch themes, and read/write local Markdown quick notes."
                }
            }))
        }
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": mcp_tools_list()
        })),
        "tools/call" => {
            let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32602, "message": "Missing tool 'name' in tools/call" }
                }));
            };
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

            match execute_mcp_tool(tool_name, &arguments) {
                Ok(val) => {
                    let text = serde_json::to_string_pretty(&val)
                        .unwrap_or_else(|_| val.to_string());
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    }))
                }
                Err(err_msg) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": err_msg }],
                        "isError": true
                    }
                })),
            }
        }
        "resources/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": mcp_resources_list()
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let endpoint = match uri {
                "yoomi://state" => "/api/v1/state",
                "yoomi://notes" => "/api/v1/notes",
                "yoomi://schema" => "/api/v1/schema",
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32602, "message": format!("Unknown resource URI '{uri}'") }
                    }));
                }
            };

            let payload = match call_bridge("GET", endpoint, None) {
                Ok(v) => v,
                Err(err) => json!({ "running": false, "error": err }),
            };
            let text = serde_json::to_string_pretty(&payload)
                .unwrap_or_else(|_| payload.to_string());

            Some(json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "contents": [
                        {
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text
                        }
                    ]
                }
            }))
        }
        "prompts/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": { "prompts": [] }
        })),
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {method}")
            }
        })),
    }
}

fn run_mcp_stdio() -> i32 {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();

    let mut line = String::new();
    loop {
        line.clear();
        let n = match reader.read_line(&mut line) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("[yoomi-cli mcp] stdin read error: {e}");
                return 1;
            }
        };
        if n == 0 {
            break;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Support both standard MCP newline-delimited JSON and Content-Length framed JSON-RPC
        let (raw_json, use_content_length) =
            if trimmed.len() >= 15 && trimmed[..15].eq_ignore_ascii_case("content-length:") {
                let len: usize = match trimmed[15..].trim().parse() {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                // Consume remaining headers until blank line
                let mut hdr = String::new();
                loop {
                    hdr.clear();
                    if reader.read_line(&mut hdr).unwrap_or(0) == 0 {
                        return 0;
                    }
                    if hdr.trim().is_empty() {
                        break;
                    }
                }
                let mut body = vec![0u8; len];
                if reader.read_exact(&mut body).is_err() {
                    break;
                }
                (String::from_utf8_lossy(&body).into_owned(), true)
            } else {
                (trimmed.to_string(), false)
            };

        let parsed: Value = match serde_json::from_str(&raw_json) {
            Ok(v) => v,
            Err(err) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                let out = serde_json::to_string(&err_resp).unwrap_or_default();
                let _ = writeln!(writer, "{out}");
                let _ = writer.flush();
                continue;
            }
        };

        if let Some(resp) = handle_mcp_jsonrpc_message(&parsed) {
            if let Ok(serialized) = serde_json::to_string(&resp) {
                if use_content_length {
                    let _ = write!(
                        writer,
                        "Content-Length: {}\r\n\r\n{}",
                        serialized.len(),
                        serialized
                    );
                } else {
                    let _ = writeln!(writer, "{serialized}");
                }
                let _ = writer.flush();
            }
        }
    }

    0
}

// ============================================================================
// Direct CLI Interface
// ============================================================================

fn print_help() {
    println!(
        "\
yoomi-cli {SERVER_VERSION} — Yoomi Island Local AI CLI & MCP Server

USAGE:
  yoomi-cli mcp
      Start official Model Context Protocol (MCP) JSON-RPC 2.0 server over stdio

  yoomi-cli status
      Show live Yoomi Island state, theme, fullscreen status, and note counts

  yoomi-cli schema
      Print full self-describing capability & tool JSON schema

  yoomi-cli notify <message> [--mood happy|love|info] [--duration <ms>]
      Pop a live Dynamic Island notification pill and trigger Yoomi pet reaction

  yoomi-cli open [notes|settings] [--note <id>]
      Open the on-demand Yoomi Island Workbench or Settings window

  yoomi-cli island <expand|collapse|open-workbench|close-workbench>
      Control the resident Dynamic Island or close the Workbench window

  yoomi-cli theme <chameleon|auto-time|system|light|dark>
      Switch Yoomi Island theme mode live

  yoomi-cli notes list [--query <text>] [--pinned]
      List or search local Markdown quick notes

  yoomi-cli notes add --title <title> --content <markdown> [--id <id>] [--pin] [--tags a,b]
      Create or update a local Markdown quick note

  yoomi-cli notes delete <id>
      Delete a local Markdown quick note by ID"
    );
}

fn print_result_or_exit(res: Result<Value, String>) -> i32 {
    match res {
        Ok(val) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
            );
            0
        }
        Err(err) => {
            eprintln!("Error: {err}");
            1
        }
    }
}

fn run_cli(args: &[String]) -> i32 {
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h" | "help") {
        print_help();
        return 0;
    }

    if matches!(args[0].as_str(), "--version" | "-V") {
        println!("yoomi-cli {SERVER_VERSION}");
        return 0;
    }

    match args[0].as_str() {
        "mcp" => run_mcp_stdio(),
        "status" | "state" => print_result_or_exit(call_bridge("GET", "/api/v1/state", None)),
        "schema" => print_result_or_exit(call_bridge("GET", "/api/v1/schema", None)),
        "health" => print_result_or_exit(call_bridge("GET", "/api/v1/health", None)),
        "notify" => {
            let mut message_parts = Vec::new();
            let mut mood: Option<String> = None;
            let mut duration_ms: Option<u64> = None;

            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--mood" | "-m" if i + 1 < args.len() => {
                        mood = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--duration" | "-d" if i + 1 < args.len() => {
                        duration_ms = args[i + 1].parse().ok();
                        i += 2;
                    }
                    other => {
                        message_parts.push(other.to_string());
                        i += 1;
                    }
                }
            }

            let msg = message_parts.join(" ");
            if msg.trim().is_empty() {
                eprintln!("Usage: yoomi-cli notify <message> [--mood happy|love|info]");
                return 1;
            }
            let mut body = json!({ "message": msg });
            if let Some(m) = mood {
                body["mood"] = json!(m);
            }
            if let Some(d) = duration_ms {
                body["durationMs"] = json!(d);
            }
            print_result_or_exit(call_bridge("POST", "/api/v1/notify", Some(&body)))
        }
        "open" => {
            let mut tab = "notes".to_string();
            let mut note_id: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--note" | "-n" if i + 1 < args.len() => {
                        note_id = Some(args[i + 1].clone());
                        i += 2;
                    }
                    other if !other.starts_with('-') => {
                        tab = other.to_string();
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let mut body = json!({ "action": "open_workbench", "tab": tab });
            if let Some(id) = note_id {
                body["noteId"] = json!(id);
            }
            print_result_or_exit(call_bridge("POST", "/api/v1/island", Some(&body)))
        }
        "island" => {
            let Some(raw_action) = args.get(1) else {
                eprintln!("Usage: yoomi-cli island <expand|collapse|open-workbench|close-workbench>");
                return 1;
            };
            let action = raw_action.replace('-', "_");
            print_result_or_exit(call_bridge(
                "POST",
                "/api/v1/island",
                Some(&json!({ "action": action })),
            ))
        }
        "theme" => {
            let Some(mode) = args.get(1) else {
                eprintln!("Usage: yoomi-cli theme <chameleon|auto-time|system|light|dark>");
                return 1;
            };
            print_result_or_exit(call_bridge(
                "POST",
                "/api/v1/theme",
                Some(&json!({ "themeMode": mode })),
            ))
        }
        "notes" => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" | "search" => {
                    let mut query: Option<String> = None;
                    let mut pinned = false;
                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--query" | "-q" if i + 1 < args.len() => {
                                query = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--pinned" | "-p" => {
                                pinned = true;
                                i += 1;
                            }
                            other if !other.starts_with('-') && query.is_none() => {
                                query = Some(other.to_string());
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                    let mut qs = Vec::new();
                    if let Some(q) = query.filter(|s| !s.is_empty()) {
                        qs.push(format!("q={}", url_encode(&q)));
                    }
                    if pinned {
                        qs.push("pinned=true".to_string());
                    }
                    let path = if qs.is_empty() {
                        "/api/v1/notes".to_string()
                    } else {
                        format!("/api/v1/notes?{}", qs.join("&"))
                    };
                    print_result_or_exit(call_bridge("GET", &path, None))
                }
                "add" | "save" => {
                    let mut id: Option<String> = None;
                    let mut title = String::new();
                    let mut content = String::new();
                    let mut pinned = false;
                    let mut tags: Vec<String> = Vec::new();

                    let mut i = 2;
                    while i < args.len() {
                        match args[i].as_str() {
                            "--id" if i + 1 < args.len() => {
                                id = Some(args[i + 1].clone());
                                i += 2;
                            }
                            "--title" | "-t" if i + 1 < args.len() => {
                                title = args[i + 1].clone();
                                i += 2;
                            }
                            "--content" | "-c" if i + 1 < args.len() => {
                                content = args[i + 1].clone();
                                i += 2;
                            }
                            "--pin" | "--pinned" => {
                                pinned = true;
                                i += 1;
                            }
                            "--tags" if i + 1 < args.len() => {
                                tags = args[i + 1]
                                    .split(',')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                i += 2;
                            }
                            _ => i += 1,
                        }
                    }

                    if title.trim().is_empty() && content.trim().is_empty() {
                        eprintln!("Usage: yoomi-cli notes add --title <title> --content <content> [--pin] [--tags a,b]");
                        return 1;
                    }

                    let mut body = json!({
                        "title": title,
                        "content": content,
                        "pinned": pinned,
                        "tags": tags,
                    });
                    if let Some(note_id) = id {
                        body["id"] = json!(note_id);
                    }
                    print_result_or_exit(call_bridge("POST", "/api/v1/notes", Some(&body)))
                }
                "delete" | "rm" => {
                    let Some(id) = args.get(2) else {
                        eprintln!("Usage: yoomi-cli notes delete <id>");
                        return 1;
                    };
                    let target = format!("/api/v1/notes/{}", url_encode(id));
                    print_result_or_exit(call_bridge("DELETE", &target, None))
                }
                other => {
                    eprintln!("Unknown notes subcommand '{other}'. Try: list, add, delete");
                    1
                }
            }
        }
        other => {
            eprintln!("Unknown command '{other}'. Run 'yoomi-cli --help' for usage.");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    std::process::exit(run_cli(&args));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_handshake_tools_and_resources_follow_jsonrpc_spec() {
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "antigravity", "version": "1.0" }
            }
        });
        let init_resp = handle_mcp_jsonrpc_message(&init_req).expect("init response");
        assert_eq!(init_resp["id"], json!(1));
        assert_eq!(init_resp["result"]["protocolVersion"], json!("2025-03-26"));
        assert_eq!(init_resp["result"]["serverInfo"]["name"], json!("yoomi-island"));

        // Notification must emit no response
        let notif = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        assert!(handle_mcp_jsonrpc_message(&notif).is_none());

        // tools/list must expose all 8 tools
        let tools_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        });
        let tools_resp = handle_mcp_jsonrpc_message(&tools_req).expect("tools/list response");
        let tools = tools_resp["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 8);

        // resources/list must expose all 3 resources
        let res_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "resources/list"
        });
        let res_resp = handle_mcp_jsonrpc_message(&res_req).expect("resources/list response");
        let resources = res_resp["result"]["resources"].as_array().expect("resources array");
        assert_eq!(resources.len(), 3);
    }
}
