use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

use crate::settings;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteItem {
    pub id: String,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteSaveInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn sanitize_note_id(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if cleaned.is_empty() || cleaned.len() > 128 {
        None
    } else {
        Some(cleaned)
    }
}

fn sanitize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in tags {
        let cleaned = raw.trim().trim_start_matches('#').trim().to_string();
        if !cleaned.is_empty() && !out.iter().any(|t: &String| t == &cleaned) {
            out.push(cleaned);
        }
    }
    out
}

fn notes_dir_path(app: &AppHandle) -> PathBuf {
    let s = settings::current_settings(app);
    PathBuf::from(s.notes_dir)
}

fn ensure_notes_dir_with_seed(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        return Ok(());
    }

    fs::create_dir_all(dir).map_err(|e| format!("Failed to create notes directory: {e}"))?;

    let now = now_iso();
    let welcome = NoteItem {
        id: "welcome-yoomi-island".to_string(),
        title: "欢迎来到 Yoomi Island ✨".to_string(),
        content: [
            "你好呀！我是常驻屏幕顶部的 **Yoomi 小岛**，随时陪你记录一闪而过的灵感。",
            "",
            "## 快捷小技巧",
            "- 在紧凑面板直接输入文字，按 `Enter` 或 `Ctrl+Enter` 即可秒记",
            "- 常用片段点一下 **置顶**，随时悬停小岛一键复制",
            "- 所有便签均以纯文本 **Markdown (`.md`)** 保存在本地目录，安全透明、随时可备份",
            "",
            "- [x] 认识屏幕顶部的小精灵",
            "- [ ] 写下今天的第一条灵感便签",
        ]
        .join("\n"),
        pinned: true,
        tags: vec!["欢迎".to_string(), "指南".to_string()],
        created_at: now.clone(),
        updated_at: now,
    };

    let _ = write_note_file(dir, &welcome);
    Ok(())
}

fn serialize_note_markdown(note: &NoteItem) -> String {
    let id_q = serde_json::to_string(&note.id).unwrap_or_else(|_| "\"\"".to_string());
    let title_q = serde_json::to_string(&note.title).unwrap_or_else(|_| "\"\"".to_string());
    let tags_q = serde_json::to_string(&note.tags).unwrap_or_else(|_| "[]".to_string());
    let created_q = serde_json::to_string(&note.created_at).unwrap_or_else(|_| "\"\"".to_string());
    let updated_q = serde_json::to_string(&note.updated_at).unwrap_or_else(|_| "\"\"".to_string());

    format!(
        "---\nid: {id_q}\ntitle: {title_q}\npinned: {}\ntags: {tags_q}\ncreatedAt: {created_q}\nupdatedAt: {updated_q}\n---\n\n{}\n",
        note.pinned,
        note.content.trim_end_matches('\n')
    )
}

fn parse_yaml_string(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        if let Ok(parsed) = serde_json::from_str::<String>(trimmed) {
            return parsed;
        }
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        return trimmed[1..trimmed.len() - 1].replace("''", "'");
    }
    trimmed.to_string()
}

fn parse_yaml_tags(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return Vec::new();
    }
    if let Ok(parsed) = serde_json::from_str::<Vec<String>>(trimmed) {
        return sanitize_tags(parsed);
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let items: Vec<String> = inner.split(',').map(parse_yaml_string).collect();
        return sanitize_tags(items);
    }
    sanitize_tags(vec![parse_yaml_string(trimmed)])
}

fn fallback_mtime_iso(path: &Path) -> String {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|st| {
            let dt: DateTime<Utc> = st.into();
            dt.to_rfc3339_opts(SecondsFormat::Millis, true)
        })
        .unwrap_or_else(now_iso)
}

fn derive_title_from_body(body: &str, fallback_id: &str) -> String {
    for line in body.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let cleaned = trimmed.trim_start_matches('#').trim();
            if !cleaned.is_empty() {
                return cleaned.chars().take(60).collect();
            }
        }
    }
    fallback_id.to_string()
}

fn parse_note_markdown(path: &Path, raw: &str) -> Option<NoteItem> {
    let file_stem = path.file_stem()?.to_string_lossy().into_owned();
    let normalized = raw.replace("\r\n", "\n");
    let trimmed_bom = normalized.strip_prefix('\u{feff}').unwrap_or(&normalized);

    let fallback_time = fallback_mtime_iso(path);

    let mut id = file_stem.clone();
    let mut title: Option<String> = None;
    let mut pinned = false;
    let mut tags: Vec<String> = Vec::new();
    let mut created_at: Option<String> = None;
    let mut updated_at: Option<String> = None;

    let body = if let Some(after_open) = trimmed_bom.strip_prefix("---\n") {
        let mut lines = after_open.lines();
        let mut fm_lines = Vec::new();
        let mut found_close = false;
        let mut consumed_bytes = 0usize;

        for line in &mut lines {
            consumed_bytes += line.len() + 1;
            if line.trim() == "---" {
                found_close = true;
                break;
            }
            fm_lines.push(line);
        }

        if found_close {
            let mut in_tags_list = false;
            for line in fm_lines {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                if in_tags_list {
                    if let Some(item) = trimmed.strip_prefix("- ") {
                        let tag = parse_yaml_string(item);
                        if !tag.is_empty() {
                            tags.push(tag);
                        }
                        continue;
                    } else {
                        in_tags_list = false;
                    }
                }

                if let Some((key, val)) = line.split_once(':') {
                    let key = key.trim();
                    let val = val.trim();
                    match key {
                        "id" => {
                            let parsed = parse_yaml_string(val);
                            if let Some(clean_id) = sanitize_note_id(&parsed) {
                                id = clean_id;
                            }
                        }
                        "title" => {
                            title = Some(parse_yaml_string(val));
                        }
                        "pinned" => {
                            pinned = val.eq_ignore_ascii_case("true");
                        }
                        "tags" => {
                            if val.is_empty() {
                                in_tags_list = true;
                            } else {
                                tags = parse_yaml_tags(val);
                            }
                        }
                        "createdAt" | "created_at" => {
                            let parsed = parse_yaml_string(val);
                            if !parsed.is_empty() {
                                created_at = Some(parsed);
                            }
                        }
                        "updatedAt" | "updated_at" => {
                            let parsed = parse_yaml_string(val);
                            if !parsed.is_empty() {
                                updated_at = Some(parsed);
                            }
                        }
                        _ => {}
                    }
                }
            }

            let rest = if consumed_bytes <= after_open.len() {
                &after_open[consumed_bytes..]
            } else {
                ""
            };
            rest.strip_prefix('\n')
                .unwrap_or(rest)
                .trim_end_matches('\n')
                .to_string()
        } else {
            trimmed_bom.trim_end_matches('\n').to_string()
        }
    } else {
        trimmed_bom.trim_end_matches('\n').to_string()
    };

    let resolved_title = title.unwrap_or_else(|| derive_title_from_body(&body, &file_stem));
    let resolved_updated = updated_at.unwrap_or_else(|| fallback_time.clone());
    let resolved_created = created_at.unwrap_or_else(|| resolved_updated.clone());

    Some(NoteItem {
        id,
        title: resolved_title,
        content: body,
        pinned,
        tags: sanitize_tags(tags),
        created_at: resolved_created,
        updated_at: resolved_updated,
    })
}

fn write_note_file(dir: &Path, note: &NoteItem) -> Result<(), String> {
    let target = dir.join(format!("{}.md", note.id));
    let tmp = dir.join(format!("{}.md.tmp", note.id));
    let markdown = serialize_note_markdown(note);

    if fs::write(&tmp, &markdown).is_ok() {
        if fs::rename(&tmp, &target).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
    }

    fs::write(&target, &markdown).map_err(|e| format!("Failed to write note file: {e}"))
}

pub fn init_notes_dir(app: &AppHandle) {
    let dir = notes_dir_path(app);
    let _ = ensure_notes_dir_with_seed(&dir);
}

pub fn open_notes_dir(app: &AppHandle) -> Result<(), String> {
    let dir = notes_dir_path(app);
    ensure_notes_dir_with_seed(&dir)?;
    let dir_str = dir.to_string_lossy().into_owned();

    if app.opener().open_path(&dir_str, None::<&str>).is_ok() {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(&dir_str)
            .spawn()
            .map_err(|e| format!("Failed to open notes directory in Explorer: {e}"))?;
        return Ok(());
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err(format!("Failed to open notes directory: {dir_str}"))
    }
}

pub fn list_notes_internal(app: &AppHandle) -> Result<Vec<NoteItem>, String> {
    let dir = notes_dir_path(app);
    ensure_notes_dir_with_seed(&dir)?;

    let entries =
        fs::read_dir(&dir).map_err(|e| format!("Failed to read notes directory: {e}"))?;

    let mut notes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_md = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("md"))
            .unwrap_or(false);
        if !is_md || !path.is_file() {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Some(item) = parse_note_markdown(&path, &raw) {
                notes.push(item);
            }
        }
    }

    notes.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });

    Ok(notes)
}

pub fn save_note_internal(app: &AppHandle, note: NoteSaveInput) -> Result<NoteItem, String> {
    let dir = notes_dir_path(app);
    ensure_notes_dir_with_seed(&dir)?;

    let id = note
        .id
        .as_deref()
        .and_then(sanitize_note_id)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let existing_path = dir.join(format!("{id}.md"));
    let existing_created_at = if existing_path.is_file() {
        fs::read_to_string(&existing_path)
            .ok()
            .and_then(|raw| parse_note_markdown(&existing_path, &raw))
            .map(|existing| existing.created_at)
    } else {
        None
    };

    let trimmed_title = note.title.trim();
    let resolved_title = if trimmed_title.is_empty() && !note.content.trim().is_empty() {
        derive_title_from_body(&note.content, &id)
    } else {
        trimmed_title.to_string()
    };

    let now = now_iso();
    let item = NoteItem {
        id,
        title: resolved_title,
        content: note.content,
        pinned: note.pinned,
        tags: sanitize_tags(note.tags),
        created_at: existing_created_at.unwrap_or_else(|| now.clone()),
        updated_at: now,
    };

    write_note_file(&dir, &item)?;
    let _ = app.emit("notes:changed", ());
    Ok(item)
}

pub fn delete_note_internal(app: &AppHandle, id: &str) -> Result<String, String> {
    let clean_id = sanitize_note_id(id).ok_or_else(|| "Invalid note id".to_string())?;
    let dir = notes_dir_path(app);
    let path = dir.join(format!("{clean_id}.md"));

    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Failed to delete note: {e}"))?;
        let _ = app.emit("notes:changed", ());
    }
    Ok(clean_id)
}

#[tauri::command]
pub fn notes_list(app: AppHandle) -> Result<Vec<NoteItem>, String> {
    list_notes_internal(&app)
}

#[tauri::command]
pub fn notes_save(app: AppHandle, note: NoteSaveInput) -> Result<NoteItem, String> {
    save_note_internal(&app, note)
}

#[tauri::command]
pub fn notes_delete(app: AppHandle, id: String) -> Result<(), String> {
    let _ = delete_note_internal(&app, &id)?;
    Ok(())
}

#[tauri::command]
pub fn notes_open_dir(app: AppHandle) -> Result<(), String> {
    open_notes_dir(&app)
}
