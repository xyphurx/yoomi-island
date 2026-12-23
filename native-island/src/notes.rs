use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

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
        let trimmed = line.trim().trim_start_matches('#').trim();
        if !trimmed.is_empty() {
            return trimmed.chars().take(48).collect();
        }
    }
    fallback_id.to_string()
}

fn parse_note_file(path: &Path) -> Option<NoteItem> {
    let raw = fs::read_to_string(path).ok()?;
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let default_time = fallback_mtime_iso(path);

    let normalized = raw.replace("\r\n", "\n");
    let mut id = stem.clone();
    let mut title = String::new();
    let mut pinned = false;
    let mut tags: Vec<String> = Vec::new();
    let mut created_at = default_time.clone();
    let mut updated_at = default_time;
    let mut body = normalized.as_str();

    if let Some(after_start) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = after_start.find("\n---") {
            let fm = &after_start[..end_idx];
            let rest = &after_start[end_idx + 4..];
            body = rest.trim_start_matches('\n');

            for line in fm.lines() {
                let Some((k, v)) = line.split_once(':') else {
                    continue;
                };
                match k.trim() {
                    "id" => {
                        if let Some(clean) = sanitize_note_id(&parse_yaml_string(v)) {
                            id = clean;
                        }
                    }
                    "title" => title = parse_yaml_string(v),
                    "pinned" => pinned = v.trim().eq_ignore_ascii_case("true"),
                    "tags" => tags = parse_yaml_tags(v),
                    "createdAt" => {
                        let s = parse_yaml_string(v);
                        if !s.is_empty() {
                            created_at = s;
                        }
                    }
                    "updatedAt" => {
                        let s = parse_yaml_string(v);
                        if !s.is_empty() {
                            updated_at = s;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    if title.trim().is_empty() {
        title = derive_title_from_body(body, &id);
    }

    Some(NoteItem {
        id,
        title,
        content: body.trim_end_matches('\n').to_string(),
        pinned,
        tags,
        created_at,
        updated_at,
    })
}

pub fn ensure_notes_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create notes dir: {e}"))
}

pub fn list_notes(dir: &Path) -> Result<Vec<NoteItem>, String> {
    ensure_notes_dir(dir)?;
    let mut items = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("Failed to read notes dir: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        if let Some(note) = parse_note_file(&path) {
            items.push(note);
        }
    }
    items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });
    Ok(items)
}

pub fn save_note(dir: &Path, input: NoteSaveInput) -> Result<NoteItem, String> {
    ensure_notes_dir(dir)?;
    let id = input
        .id
        .as_deref()
        .and_then(sanitize_note_id)
        .unwrap_or_else(|| format!("note-{}", Uuid::new_v4().simple()));
    let path: PathBuf = dir.join(format!("{id}.md"));
    let now = now_iso();
    let created_at = if path.is_file() {
        parse_note_file(&path)
            .map(|n| n.created_at)
            .unwrap_or_else(|| now.clone())
    } else {
        now.clone()
    };

    let title = if input.title.trim().is_empty() {
        derive_title_from_body(&input.content, &id)
    } else {
        input.title.trim().to_string()
    };

    let item = NoteItem {
        id,
        title,
        content: input.content.trim_end_matches('\n').to_string(),
        pinned: input.pinned,
        tags: sanitize_tags(input.tags),
        created_at,
        updated_at: now,
    };

    let md = serialize_note_markdown(&item);
    let tmp = path.with_extension("md.tmp");
    if fs::write(&tmp, &md).is_ok() {
        if fs::rename(&tmp, &path).is_ok() {
            return Ok(item);
        }
        let _ = fs::remove_file(&tmp);
    }
    fs::write(&path, &md).map_err(|e| format!("Failed to write note: {e}"))?;
    Ok(item)
}

pub fn delete_note(dir: &Path, raw_id: &str) -> Result<String, String> {
    let clean_id = sanitize_note_id(raw_id).ok_or_else(|| "Invalid note ID".to_string())?;
    let path = dir.join(format!("{clean_id}.md"));
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Failed to delete note: {e}"))?;
        return Ok(clean_id);
    }
    Err(format!("Note not found: {clean_id}"))
}
