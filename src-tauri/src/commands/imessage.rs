use crate::commands::sync::{body_hash, ChatMessagePayload, SyncClient};
use crate::db::{attributed_body, sqlite};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

// Apple epoch starts 2001-01-01T00:00:00Z = Unix epoch + 978307200 seconds
const APPLE_EPOCH_OFFSET: i64 = 978_307_200;
// iMessage timestamps are in nanoseconds
const NANOS: i64 = 1_000_000_000;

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

fn emit_progress(app: &AppHandle, phase: &str, read: u32, uploaded: u32, processed: u32, errors: u32, detail: Option<String>) {
    let _ = app.emit("import:progress", ProgressEvent {
        source: "imessage".to_string(),
        phase: phase.to_string(),
        read,
        uploaded,
        processed,
        errors,
        detail,
    });
}

pub async fn import_imessage(
    app: AppHandle,
    since: Option<String>,
    max_group_size: u32,
    api_key: String,
    api_url: String,
) -> Result<ImportResult, String> {
    let home = std::env::var("HOME").map_err(|_| "HOME not set".to_string())?;
    let chat_db = PathBuf::from(format!("{}/Library/Messages/chat.db", home));

    emit_progress(&app, "scanning", 0, 0, 0, 0, Some("opening database…".to_string()));

    let conn = sqlite::open_safely(&chat_db)
        .map_err(|e| format!("Failed to open chat.db: {}", e))?;

    // Calculate cutoff timestamp in Apple nanoseconds
    let cutoff_apple: i64 = if let Some(ref date_str) = since {
        parse_date_to_apple_ns(&date_str)?
    } else {
        // Default: 1 year back
        let unix_now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let one_year_ago = unix_now - 365 * 86400;
        (one_year_ago - APPLE_EPOCH_OFFSET) * NANOS
    };

    emit_progress(&app, "decoding", 0, 0, 0, 0, Some("querying messages…".to_string()));

    let rows = query_messages(&conn, cutoff_apple, max_group_size)?;
    let total = rows.len() as u32;
    // Show the date range so the user understands the window
    let since_label = since.as_deref().unwrap_or("1 year ago");
    emit_progress(&app, "decoding", total, 0, 0, 0, Some(format!("{} messages since {}", total, since_label)));

    let client = SyncClient::new(api_key, api_url);
    let batch_size = 200;
    let mut uploaded = 0u32;
    let mut processed = 0u32;
    let mut skipped = 0u32;
    let mut error_msgs = Vec::new();

    for chunk in rows.chunks(batch_size) {
        let sent = chunk.len() as u32;
        match client.upload_batch("imessage", chunk).await {
            Ok(r) => {
                uploaded += r.accepted;
                processed += sent;
                skipped += sent.saturating_sub(r.accepted);
                emit_progress(&app, "uploading", total, uploaded, processed, error_msgs.len() as u32, None);
            }
            Err(e) => {
                processed += sent;
                error_msgs.push(e);
            }
        }
    }

    let done_detail = if !error_msgs.is_empty() {
        error_msgs.first().map(|e| format!("Upload error: {}", e))
    } else if uploaded == 0 && total > 0 {
        Some(format!("All {} messages already uploaded (no new data)", total))
    } else {
        None
    };
    emit_progress(&app, "done", total, uploaded, total, error_msgs.len() as u32, done_detail);
    crate::commands::auth::save_import_stat("imessage", total);

    Ok(ImportResult {
        source: "imessage".to_string(),
        total,
        uploaded,
        skipped,
        errors: error_msgs,
    })
}

fn parse_date_to_apple_ns(date_str: &str) -> Result<i64, String> {
    // Parse YYYY-MM-DD
    let parts: Vec<&str> = date_str.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("Invalid date format: {}", date_str));
    }
    let y: i32 = parts[0].parse().map_err(|_| "bad year")?;
    let m: u32 = parts[1].parse().map_err(|_| "bad month")?;
    let d: u32 = parts[2].parse().map_err(|_| "bad day")?;

    // Rough unix timestamp for the date
    let days_since_epoch = days_from_epoch(y, m, d);
    let unix = days_since_epoch as i64 * 86400;
    Ok((unix - APPLE_EPOCH_OFFSET) * NANOS)
}

fn days_from_epoch(y: i32, m: u32, d: u32) -> i64 {
    // Simplified: approximate days since 1970-01-01
    let y = y as i64;
    let m = m as i64;
    let d = d as i64;
    let leap = |yr: i64| yr % 4 == 0 && (yr % 100 != 0 || yr % 400 == 0);
    let month_days = [31i64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

    let mut days = (y - 1970) * 365 + (y - 1969) / 4 - (y - 1901) / 100 + (y - 1601) / 400;
    for i in 0..(m - 1) as usize {
        days += month_days[i];
        if i == 1 && leap(y) { days += 1; }
    }
    days + d - 1
}

fn query_messages(
    conn: &rusqlite::Connection,
    cutoff_apple: i64,
    max_group_size: u32,
) -> Result<Vec<ChatMessagePayload>, String> {
    // Only import chats where user sent at least one message in the range
    // (same filter as WhatsApp — filters out passive group lurking)
    let active_chat_ids: Vec<i64> = {
        let mut s = conn.prepare(r#"
            SELECT DISTINCT cmj.chat_id FROM message m
            JOIN chat_message_join cmj ON cmj.message_id = m.ROWID
            WHERE m.date > ? AND m.is_from_me = 1
        "#).map_err(|e| e.to_string())?;
        let ids: Vec<i64> = s.query_map([cutoff_apple], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();
        ids
    };

    if active_chat_ids.is_empty() {
        return Ok(vec![]);
    }

    let placeholders: String = active_chat_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!(r#"
        SELECT m.ROWID as rowid,
               m.text,
               m.attributedBody,
               m.is_from_me,
               m.date,
               m.cache_has_attachments,
               m.is_audio_message,
               COALESCE(h.id, '') as handle_id,
               c.ROWID as chat_id,
               c.display_name as chat_display_name,
               c.style as chat_style
        FROM message m
        LEFT JOIN handle h ON h.ROWID = m.handle_id
        JOIN chat_message_join cmj ON cmj.message_id = m.ROWID
        JOIN chat c ON c.ROWID = cmj.chat_id
        WHERE m.date > ?
          AND c.ROWID IN ({})
          AND (m.text IS NOT NULL OR m.attributedBody IS NOT NULL OR m.is_audio_message = 1)
        ORDER BY c.ROWID, m.date ASC
    "#, placeholders);

    // Group messages by chat_id to collect participants
    use std::collections::{HashMap, HashSet};
    let mut chat_participants: HashMap<i64, HashSet<String>> = HashMap::new();
    let mut raw_rows: Vec<(i64, Option<String>, Option<Vec<u8>>, bool, i64, bool, bool, String, i64, Option<String>, i64)> = Vec::new();

    {
        let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
        let mut params: Vec<rusqlite::types::Value> = vec![rusqlite::types::Value::Integer(cutoff_apple)];
        for id in &active_chat_ids {
            params.push(rusqlite::types::Value::Integer(*id));
        }

        let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, bool>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, bool>(5)?,
                row.get::<_, bool>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, i64>(10)?,
            ))
        }).map_err(|e| e.to_string())?;

        for r in rows {
            let r = r.map_err(|e| e.to_string())?;
            let chat_id = r.8;
            if !r.3 { // is_from_me = false
                chat_participants.entry(chat_id).or_default().insert(r.7.clone());
            }
            raw_rows.push(r);
        }
    }

    let mut payloads = Vec::new();

    for (rowid, text, attributed_body_blob, is_from_me, date_apple, has_attachments, is_audio, handle_id, chat_id, chat_display_name, chat_style) in raw_rows {
        // Extract Apple's auto-generated voice transcript (92% coverage on iOS 17+)
        let voice_transcript = if is_audio {
            attributed_body_blob.as_deref().and_then(attributed_body::extract_audio_transcript)
        } else {
            None
        };

        // Resolve text
        let body_text = text
            .as_deref()
            .filter(|t| !t.trim().is_empty() && t.trim() != "\u{fffc}")
            .map(|t| t.to_string())
            .or_else(|| {
                attributed_body_blob.as_deref().and_then(attributed_body::extract_text)
            });

        if body_text.is_none() && !is_audio {
            continue; // skip empty non-audio messages
        }

        let body = body_text.unwrap_or_else(|| "[voice message]".to_string());

        // Convert Apple nanoseconds to Unix timestamp
        let unix_secs = date_apple / NANOS + APPLE_EPOCH_OFFSET;
        let _dt = unix_to_datetime(unix_secs);

        // Classify personal vs noise
        let is_group = chat_style == 43;
        let mut participants: Vec<String> = chat_participants
            .get(&chat_id)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        participants.truncate(500);
        let group_size = if is_group { Some(participants.len() as u32 + 1) } else { None };

        // Skip groups larger than the limit (0 = no limit)
        if is_group && max_group_size > 0 {
            if group_size.unwrap_or(0) > max_group_size {
                continue;
            }
        }

        // DMs always personal; groups where user sends = personal; large passive groups = noise
        let is_personal = if !is_group {
            true
        } else {
            is_from_me || (group_size.unwrap_or(0) < 20)
        };

        // Skip reactions/tapbacks
        if body.starts_with("Loved ")
            || body.starts_with("Liked ")
            || body.starts_with("Laughed at ")
            || body.starts_with("Emphasized ")
            || body.starts_with("Disliked ")
            || body.starts_with("Questioned ")
            || body.starts_with("Reacted ")
        {
            continue;
        }

        let external_id = format!("imessage-{}", rowid);
        let thread_id = format!("chat-{}", chat_id);
        let day_of_week = ((unix_secs / 86400 + 4) % 7) as u8; // 0=Sun
        let hour_of_day = ((unix_secs % 86400) / 3600) as u8;

        payloads.push(ChatMessagePayload {
            source: "imessage".to_string(),
            external_id,
            thread_id,
            thread_name: chat_display_name,
            from_identifier: if is_from_me || handle_id.is_empty() { "me".to_string() } else { handle_id },
            from_name: None,
            is_from_user: is_from_me,
            participants,
            body_hash: body_hash(&body),
            body,
            sent_at: format_iso8601(unix_secs),
            day_of_week,
            hour_of_day,
            is_personal,
            is_group,
            group_size,
            attachment_count: if has_attachments { 1 } else { 0 },
            has_audio: is_audio,
            voice_transcript,
        });
    }

    Ok(payloads)
}

fn unix_to_datetime(unix_secs: i64) -> String {
    format_iso8601(unix_secs)
}

pub fn format_iso8601(unix_secs: i64) -> String {
    let secs = unix_secs;
    let s = secs % 60;
    let m = (secs / 60) % 60;
    let h = (secs / 3600) % 24;
    let days = secs / 86400;

    // Days since epoch to calendar date
    let (y, mo, d) = days_to_ymd(days);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, m, s)
}

fn days_to_ymd(days: i64) -> (i64, u32, u32) {
    // Proleptic Gregorian calendar
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}
