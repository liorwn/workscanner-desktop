use crate::commands::sync::{body_hash, ChatMessagePayload, SyncClient};
use crate::commands::imessage::format_iso8601;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

// CoreData epoch: 2001-01-01T00:00:00Z = Unix + 978307200
const COREDATA_OFFSET: i64 = 978_307_200;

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
        source: "whatsapp".to_string(),
        phase: phase.to_string(),
        read,
        uploaded,
        processed,
        errors,
        detail,
    });
}

pub async fn import_whatsapp_db(
    app: AppHandle,
    since: Option<String>,
    max_group_size: u32,
    api_key: String,
    api_url: String,
) -> Result<ImportResult, String> {
    let home = std::env::var("HOME").map_err(|_| "HOME not set")?;
    let db_path = PathBuf::from(format!(
        "{}/Library/Group Containers/group.net.whatsapp.WhatsApp.shared/ChatStorage.sqlite",
        home
    ));

    if !db_path.exists() {
        emit(&app, "error", 0, 0, 0, 1, Some(format!(
            "WhatsApp Desktop database not found at: {}\nIs WhatsApp Desktop installed?",
            db_path.display()
        )));
        return Ok(ImportResult { source: "whatsapp".to_string(), total: 0, uploaded: 0, skipped: 0, errors: vec!["database not found".to_string()] });
    }

    eprintln!("[whatsapp] opening database at: {}", db_path.display());
    emit(&app, "scanning", 0, 0, 0, 0, Some("opening WhatsApp database…".to_string()));

    let conn = match crate::db::sqlite::open_safely(&db_path) {
        Ok(c) => c,
        Err(e) => {
            emit(&app, "error", 0, 0, 0, 1, Some(format!("Failed to open ChatStorage.sqlite: {}", e)));
            return Ok(ImportResult { source: "whatsapp".to_string(), total: 0, uploaded: 0, skipped: 0, errors: vec![e.to_string()] });
        }
    };

    eprintln!("[whatsapp] db opened successfully, querying messages…");
    emit(&app, "decoding", 0, 0, 0, 0, Some("querying messages…".to_string()));

    let unix_now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let cutoff_unix = if let Some(s) = &since {
        parse_date_to_unix(s).unwrap_or(unix_now - 90 * 86400)
    } else {
        unix_now - 90 * 86400
    };
    let cutoff_coredata = cutoff_unix - COREDATA_OFFSET;

    let messages = query_wa_messages(&conn, cutoff_coredata, max_group_size)?;
    let total = messages.len() as u32;
    let since_label = since.as_deref().unwrap_or("90 days ago");
    emit(&app, "decoding", total, 0, 0, 0, Some(format!("{} messages since {}", total, since_label)));

    let client = SyncClient::new(api_key, api_url);
    let batch_size = 200usize;
    let mut uploaded_count = 0u32;
    let mut processed_count = 0u32;
    let mut skipped_count = 0u32;
    let mut error_msgs = Vec::new();

    for chunk in messages.chunks(batch_size) {
        let sent = chunk.len() as u32;
        match client.upload_batch("whatsapp", chunk).await {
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
    crate::commands::auth::save_import_stat("whatsapp", total);

    Ok(ImportResult {
        source: "whatsapp".to_string(),
        total,
        uploaded: uploaded_count,
        skipped: skipped_count,
        errors: error_msgs,
    })
}

fn query_wa_messages(
    conn: &rusqlite::Connection,
    cutoff_coredata: i64,
    max_group_size: u32,
) -> Result<Vec<ChatMessagePayload>, String> {
    // Find active sessions (where user sent messages)
    let mut active_stmt = conn.prepare(r#"
        SELECT DISTINCT ZCHATSESSION FROM ZWAMESSAGE
        WHERE ZMESSAGEDATE > ? AND ZISFROMME = 1
    "#).map_err(|e| e.to_string())?;

    let session_ids: Vec<i64> = active_stmt
        .query_map([cutoff_coredata], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    if session_ids.is_empty() {
        return Ok(vec![]);
    }

    let placeholders: String = session_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!(r#"
        SELECT
            m.Z_PK as pk,
            m.ZMESSAGEDATE as message_date,
            m.ZISFROMME as is_from_me,
            COALESCE(m.ZPUSHNAME, m.ZFROMJID, 'unknown') as from_name,
            COALESCE(m.ZFROMJID, '') as from_jid,
            m.ZTEXT as text,
            m.ZMESSAGETYPE as message_type,
            m.ZCHATSESSION as session_pk,
            COALESCE(c.ZPARTNERNAME, c.ZCONTACTJID, 'unknown') as partner_name,
            COALESCE(c.ZCONTACTJID, '') as contact_jid,
            c.ZSESSIONTYPE as session_type
        FROM ZWAMESSAGE m
        JOIN ZWACHATSESSION c ON m.ZCHATSESSION = c.Z_PK
        WHERE m.ZMESSAGEDATE > ?
          AND m.ZCHATSESSION IN ({})
          AND m.ZTEXT IS NOT NULL
          AND LENGTH(m.ZTEXT) > 2
          AND c.ZREMOVED = 0
        ORDER BY m.ZCHATSESSION, m.ZMESSAGEDATE ASC
    "#, placeholders);

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;

    let mut params: Vec<rusqlite::types::Value> = vec![rusqlite::types::Value::Integer(cutoff_coredata)];
    for id in &session_ids {
        params.push(rusqlite::types::Value::Integer(*id));
    }

    // Collect participants per session
    let mut session_participants: HashMap<i64, HashSet<String>> = HashMap::new();

    #[allow(dead_code)]
    struct Row {
        pk: i64,
        message_date: f64,
        is_from_me: bool,
        from_name: String,
        from_jid: String,
        text: String,
        message_type: i64,
        session_pk: i64,
        partner_name: String,
        contact_jid: String,
        session_type: i64,
    }

    let raw: Vec<Row> = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
        Ok(Row {
            pk: r.get(0)?,
            message_date: r.get(1)?,
            is_from_me: r.get::<_, i64>(2)? == 1,
            from_name: r.get(3)?,
            from_jid: r.get(4)?,
            text: r.get(5)?,
            message_type: r.get(6)?,
            session_pk: r.get(7)?,
            partner_name: r.get(8)?,
            contact_jid: r.get(9)?,
            session_type: r.get(10)?,
        })
    })
    .map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    for row in &raw {
        if !row.is_from_me && !row.from_jid.is_empty() {
            session_participants
                .entry(row.session_pk)
                .or_default()
                .insert(row.from_name.clone());
        }
    }

    let mut payloads = Vec::new();

    for row in raw {
        // Skip system messages (type 6)
        if row.message_type == 6 {
            continue;
        }

        // Skip large groups — user only wants 1:1 and small groups
        let is_group = row.session_type == 1;
        let participant_count = session_participants
            .get(&row.session_pk)
            .map(|s| s.len() as u32)
            .unwrap_or(0)
            + 1; // +1 for self
        if is_group && participant_count > max_group_size {
            continue;
        }

        let unix_secs = row.message_date as i64 + COREDATA_OFFSET;
        let mut participants: Vec<String> = session_participants
            .get(&row.session_pk)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        participants.truncate(500);
        let group_size = if is_group { Some(participants.len() as u32 + 1) } else { None };
        let is_personal = !is_group || group_size.unwrap_or(0) < 20 || row.is_from_me;

        payloads.push(ChatMessagePayload {
            source: "whatsapp".to_string(),
            external_id: format!("whatsapp-{}", row.pk),
            thread_id: format!("wa-session-{}", row.session_pk),
            thread_name: Some(row.partner_name.clone()),
            from_identifier: if row.from_jid.is_empty() {
                if row.is_from_me { "me".to_string() } else { row.from_name.to_lowercase().replace(' ', "_") }
            } else {
                row.from_jid.clone()
            },
            from_name: Some(row.from_name.clone()),
            is_from_user: row.is_from_me,
            participants,
            body_hash: body_hash(&row.text),
            body: row.text.clone(),
            sent_at: format_iso8601(unix_secs),
            day_of_week: ((unix_secs / 86400 + 4) % 7) as u8,
            hour_of_day: ((unix_secs % 86400) / 3600) as u8,
            is_personal,
            is_group,
            group_size,
            attachment_count: 0,
            has_audio: false,
            voice_transcript: None,
        });
    }

    Ok(payloads)
}

/// Parse WhatsApp exported .txt file (format: "MM/DD/YY, HH:MM AM/PM - Name: message")
pub async fn import_whatsapp_txt(
    app: AppHandle,
    paths: Vec<String>,
    api_key: String,
    api_url: String,
) -> Result<ImportResult, String> {
    emit(&app, "scanning", 0, 0, 0, 0, Some(format!("reading {} files…", paths.len())));

    let mut all_messages = Vec::new();

    for path in &paths {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {}", path, e))?;

        let messages = parse_txt_export(&content, path);
        all_messages.extend(messages);
    }

    let total = all_messages.len() as u32;
    emit(&app, "uploading", total, 0, 0, 0, Some(format!("{} messages parsed", total)));

    let client = SyncClient::new(api_key, api_url);
    let mut uploaded_count = 0u32;
    let mut processed_count = 0u32;
    let mut skipped_count = 0u32;
    let mut error_msgs = Vec::new();

    for chunk in all_messages.chunks(200) {
        match client.upload_batch("whatsapp", chunk).await {
            Ok(r) => {
                uploaded_count += r.accepted;
                processed_count += r.accepted + r.rejected;
                skipped_count += r.rejected;
                emit(&app, "uploading", total, uploaded_count, processed_count, error_msgs.len() as u32, None);
            }
            Err(e) => error_msgs.push(e),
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
    crate::commands::auth::save_import_stat("whatsapp", total);

    Ok(ImportResult {
        source: "whatsapp".to_string(),
        total,
        uploaded: uploaded_count,
        skipped: skipped_count,
        errors: error_msgs,
    })
}

fn parse_txt_export(content: &str, file_path: &str) -> Vec<ChatMessagePayload> {
    let mut messages = Vec::new();
    let thread_id = format!("wa-txt-{:x}", fxhash(file_path.as_bytes()));

    for line in content.lines() {
        // Format: "M/D/YY, H:MM AM - Name: message body"
        let Some((datetime_part, rest)) = line.split_once(" - ") else { continue };
        let Some((sender, body)) = rest.split_once(": ") else { continue };

        let body = body.trim();
        if body.is_empty() || body == "<Media omitted>" { continue }

        let unix_secs = parse_wa_datetime(datetime_part).unwrap_or(0);
        if unix_secs == 0 { continue }

        let is_from_user = sender.trim() == "You";
        let external_id = format!("wa-txt-{}", fxhash(line.as_bytes()));

        messages.push(ChatMessagePayload {
            source: "whatsapp".to_string(),
            external_id,
            thread_id: thread_id.clone(),
            thread_name: None,
            from_identifier: sender.trim().to_lowercase().replace(' ', "_"),
            from_name: Some(sender.trim().to_string()),
            is_from_user,
            participants: vec![],
            body_hash: body_hash(body),
            body: body.to_string(),
            sent_at: format_iso8601(unix_secs),
            day_of_week: ((unix_secs / 86400 + 4) % 7) as u8,
            hour_of_day: ((unix_secs % 86400) / 3600) as u8,
            is_personal: true,
            is_group: false,
            group_size: None,
            attachment_count: 0,
            has_audio: false,
            voice_transcript: None,
        });
    }

    messages
}

fn parse_wa_datetime(s: &str) -> Option<i64> {
    // "M/D/YY, H:MM AM" or "MM/DD/YYYY, HH:MM"
    let s = s.trim();
    let (date_part, time_part) = s.split_once(", ")?;

    let date_parts: Vec<&str> = date_part.split('/').collect();
    if date_parts.len() != 3 { return None; }

    let m: i64 = date_parts[0].parse().ok()?;
    let d: i64 = date_parts[1].parse().ok()?;
    let y_raw: i64 = date_parts[2].parse().ok()?;
    let y = if y_raw < 100 { y_raw + 2000 } else { y_raw };

    let (time_str, is_pm) = if time_part.ends_with("AM") {
        (time_part.trim_end_matches("AM").trim(), false)
    } else if time_part.ends_with("PM") {
        (time_part.trim_end_matches("PM").trim(), true)
    } else {
        (time_part, false)
    };

    let time_parts: Vec<&str> = time_str.split(':').collect();
    if time_parts.len() < 2 { return None; }
    let mut h: i64 = time_parts[0].parse().ok()?;
    let min: i64 = time_parts[1].parse().ok()?;

    if is_pm && h != 12 { h += 12; }
    if !is_pm && h == 12 { h = 0; }

    // Days since epoch
    let month_days = [31i64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let mut days = (y - 1970) * 365 + (y - 1969) / 4 - (y - 1901) / 100 + (y - 1601) / 400;
    for i in 0..(m - 1) as usize {
        days += month_days[i];
        if i == 1 && leap { days += 1; }
    }
    days += d - 1;

    Some(days * 86400 + h * 3600 + min * 60)
}

/// Parse "YYYY-MM-DD" to Unix timestamp (midnight UTC).
fn parse_date_to_unix(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 { return None; }
    let y: i64 = parts[0].parse().ok()?;
    let m: i64 = parts[1].parse().ok()?;
    let d: i64 = parts[2].parse().ok()?;
    let month_days = [31i64, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let mut days = (y - 1970) * 365 + (y - 1969) / 4 - (y - 1901) / 100 + (y - 1601) / 400;
    for i in 0..(m - 1) as usize {
        days += month_days[i];
        if i == 1 && leap { days += 1; }
    }
    days += d - 1;
    Some(days * 86400)
}

fn fxhash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
