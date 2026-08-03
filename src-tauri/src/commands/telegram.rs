use crate::commands::sync::{body_hash, ChatMessagePayload, SyncClient};
use crate::commands::imessage::format_iso8601;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportResult {
    pub source: String,
    pub total: u32,
    pub uploaded: u32,
    pub skipped: u32,
    pub errors: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
struct ProgressEvent {
    source: String,
    phase: String,
    read: u32,
    uploaded: u32,
    processed: u32,
    errors: u32,
    detail: Option<String>,
}

fn emit(app: &AppHandle, phase: &str, read: u32, uploaded: u32, processed: u32, errors: u32, detail: Option<String>) {
    let _ = app.emit("import:progress", ProgressEvent {
        source: "telegram".to_string(),
        phase: phase.to_string(),
        read,
        uploaded,
        processed,
        errors,
        detail,
    });
}

// Telegram Desktop JSON export structures
#[derive(Debug, Deserialize)]
struct TgExport {
    #[serde(default)]
    personal_information: Option<TgPersonalInfo>,
    chats: TgChats,
}

#[derive(Debug, Deserialize)]
struct TgPersonalInfo {
    first_name: Option<String>,
    last_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TgChats {
    list: Vec<TgChat>,
}

#[derive(Debug, Deserialize)]
struct TgChat {
    id: i64,
    name: Option<String>,
    #[serde(rename = "type")]
    chat_type: Option<String>,
    messages: Vec<TgMessage>,
}

#[derive(Debug, Deserialize)]
struct TgMessage {
    id: i64,
    #[serde(rename = "type")]
    msg_type: String,
    date: String, // "2024-01-15T14:30:00"
    from: Option<String>,
    from_id: Option<serde_json::Value>,
    text: serde_json::Value,
    #[serde(default)]
    media_type: Option<String>,
    #[serde(default)]
    file: Option<String>,
}

pub async fn import_telegram(
    app: AppHandle,
    json_path: String,
    api_key: String,
    api_url: String,
) -> Result<ImportResult, String> {
    emit(&app, "scanning", 0, 0, 0, 0, Some("reading export file…".to_string()));

    let content = std::fs::read_to_string(&json_path)
        .map_err(|e| format!("Failed to read {}: {}", json_path, e))?;

    emit(&app, "decoding", 0, 0, 0, 0, Some("parsing JSON…".to_string()));

    let export: TgExport = serde_json::from_str(&content)
        .map_err(|e| format!("Invalid Telegram JSON export: {}", e))?;

    // Determine the user's own name from export metadata
    let my_name: String = export.personal_information.as_ref()
        .and_then(|p| {
            let first = p.first_name.as_deref().unwrap_or("");
            let last = p.last_name.as_deref().unwrap_or("");
            let full = format!("{} {}", first, last).trim().to_string();
            if full.is_empty() { None } else { Some(full) }
        })
        .unwrap_or_else(|| "me".to_string());

    let mut all_messages = Vec::new();

    for chat in &export.chats.list {
        let chat_type = chat.chat_type.as_deref().unwrap_or("personal_chat");

        // Skip channels and saved messages
        if chat_type == "public_channel" || chat_type == "public_supergroup" {
            continue;
        }
        if chat.name.as_deref() == Some("Saved Messages") {
            continue;
        }

        let is_group = chat_type.contains("group");
        let thread_id = format!("tg-{}", chat.id);
        let thread_name = chat.name.clone();

        // Collect participants from this chat (everyone except ourselves)
        let mut participants = std::collections::HashSet::new();
        for msg in &chat.messages {
            if let Some(from) = &msg.from {
                if from != &my_name && !from.is_empty() {
                    participants.insert(from.clone());
                }
            }
        }

        let group_size = if is_group { Some(participants.len() as u32 + 1) } else { None };
        let mut participants_vec: Vec<String> = participants.into_iter().collect();
        participants_vec.truncate(500);
        let is_personal = !is_group || group_size.unwrap_or(0) < 20;

        for msg in &chat.messages {
            if msg.msg_type != "message" {
                continue;
            }

            // Extract text (can be string or array of text entities)
            let body = extract_tg_text(&msg.text);
            let is_audio = msg.media_type.as_deref() == Some("voice_message")
                || msg.media_type.as_deref() == Some("audio_file");

            if body.is_empty() && !is_audio {
                continue;
            }

            let body = if body.is_empty() { "[voice message]".to_string() } else { body };

            let unix_secs = parse_tg_datetime(&msg.date).unwrap_or(0);
            if unix_secs == 0 {
                continue;
            }

            let is_from_user = msg.from.as_deref() == Some(&my_name);
            let from_name = msg.from.clone().unwrap_or_else(|| "unknown".to_string());
            let from_id = match &msg.from_id {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(serde_json::Value::Number(n)) => n.to_string(),
                _ => from_name.to_lowercase().replace(' ', "_"),
            };

            all_messages.push(ChatMessagePayload {
                source: "telegram".to_string(),
                external_id: format!("tg-{}-{}", chat.id, msg.id),
                thread_id: thread_id.clone(),
                thread_name: thread_name.clone(),
                from_identifier: from_id,
                from_name: Some(from_name),
                is_from_user,
                participants: participants_vec.clone(),
                body_hash: body_hash(&body),
                body,
                sent_at: format_iso8601(unix_secs),
                day_of_week: ((unix_secs / 86400 + 4) % 7) as u8,
                hour_of_day: ((unix_secs % 86400) / 3600) as u8,
                is_personal,
                is_group,
                group_size,
                attachment_count: if msg.file.is_some() { 1 } else { 0 },
                has_audio: is_audio,
                voice_transcript: None,
            });
        }
    }

    let total = all_messages.len() as u32;
    emit(&app, "uploading", total, 0, 0, 0, Some(format!("{} messages parsed", total)));

    let client = SyncClient::new(api_key, api_url);
    let mut uploaded_count = 0u32;
    let mut processed_count = 0u32;
    let mut skipped_count = 0u32;
    let mut error_msgs = Vec::new();

    for chunk in all_messages.chunks(200) {
        let sent = chunk.len() as u32;
        match client.upload_batch("telegram", chunk).await {
            Ok(r) => {
                uploaded_count += r.accepted;
                processed_count += sent;
                skipped_count += sent.saturating_sub(r.accepted);
                emit(&app, "uploading", total, uploaded_count, processed_count, error_msgs.len() as u32, None);
            }
            Err(e) => {
                processed_count += sent;
                error_msgs.push(e);
            }
        }
    }

    let done_detail = if !error_msgs.is_empty() {
        error_msgs.first().map(|e| format!("Upload error: {}", e))
    } else if uploaded_count == 0 && total > 0 {
        Some(format!("All {} messages already uploaded (no new data)", total))
    } else {
        None
    };
    emit(&app, "done", total, uploaded_count, total, error_msgs.len() as u32, done_detail);
    crate::commands::auth::save_import_stat("telegram", total);

    Ok(ImportResult {
        source: "telegram".to_string(),
        total,
        uploaded: uploaded_count,
        skipped: skipped_count,
        errors: error_msgs,
    })
}

fn extract_tg_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(arr) => {
            arr.iter()
                .map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Object(obj) => {
                        obj.get("text")
                            .and_then(|t| t.as_str())
                            .unwrap_or("")
                            .to_string()
                    }
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join("")
        }
        _ => String::new(),
    }
}

fn parse_tg_datetime(s: &str) -> Option<i64> {
    // Format: "2024-01-15T14:30:00" (local time; treat as UTC)
    let parts: Vec<&str> = s.splitn(2, 'T').collect();
    if parts.len() != 2 { return None; }

    let date_parts: Vec<i64> = parts[0].split('-').filter_map(|p| p.parse().ok()).collect();
    if date_parts.len() != 3 { return None; }
    let (y, m, d) = (date_parts[0], date_parts[1], date_parts[2]);

    let time_parts: Vec<i64> = parts[1].trim_end_matches('Z').split(':')
        .filter_map(|p| p.parse().ok()).collect();
    if time_parts.len() < 2 { return None; }
    let (h, min) = (time_parts[0], time_parts[1]);
    let sec = time_parts.get(2).copied().unwrap_or(0);

    let month_days = [31i64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let mut days = (y - 1970) * 365 + (y - 1969) / 4 - (y - 1901) / 100 + (y - 1601) / 400;
    for i in 0..(m - 1) as usize {
        days += month_days[i];
        if i == 1 && leap { days += 1; }
    }
    days += d - 1;

    Some(days * 86400 + h * 3600 + min * 60 + sec)
}
