use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Serialize)]
pub struct ChatMessagePayload {
    pub source: String,
    #[serde(rename = "externalId")]
    pub external_id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "threadName")]
    pub thread_name: Option<String>,
    #[serde(rename = "fromIdentifier")]
    pub from_identifier: String,
    #[serde(rename = "fromName")]
    pub from_name: Option<String>,
    #[serde(rename = "isFromUser")]
    pub is_from_user: bool,
    pub participants: Vec<String>,
    pub body: String,
    #[serde(rename = "bodyHash")]
    pub body_hash: String,
    #[serde(rename = "sentAt")]
    pub sent_at: String, // ISO 8601
    #[serde(rename = "dayOfWeek")]
    pub day_of_week: u8,
    #[serde(rename = "hourOfDay")]
    pub hour_of_day: u8,
    #[serde(rename = "isPersonal")]
    pub is_personal: bool,
    #[serde(rename = "isGroup")]
    pub is_group: bool,
    #[serde(rename = "groupSize")]
    pub group_size: Option<u32>,
    #[serde(rename = "attachmentCount")]
    pub attachment_count: u32,
    #[serde(rename = "hasAudio")]
    pub has_audio: bool,
    #[serde(rename = "voiceTranscript")]
    pub voice_transcript: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SyncResponse {
    pub accepted: u32,
    pub rejected: u32,
}

pub struct SyncClient {
    client: Client,
    api_key: String,
    base_url: String,
}

impl SyncClient {
    pub fn new(api_key: String, base_url: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .gzip(true)
            .build()
            .expect("failed to build HTTP client");
        Self { client, api_key, base_url }
    }

    pub async fn upload_batch(&self, source: &str, messages: &[ChatMessagePayload]) -> Result<SyncResponse, String> {
        if messages.is_empty() {
            return Ok(SyncResponse { accepted: 0, rejected: 0 });
        }

        let url = format!("{}/api/bridge/messages/sync", self.base_url.trim_end_matches('/'));
        let payload = serde_json::json!({
            "source": source,
            "bridgeVersion": "0.1.0",
            "messages": messages,
        });

        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let resp = self.client
                .post(&url)
                .bearer_auth(&self.api_key)
                .json(&payload)
                .send()
                .await;

            match resp {
                Ok(r) if r.status().is_success() => {
                    return r.json::<SyncResponse>().await.map_err(|e| e.to_string());
                }
                Ok(r) if r.status().as_u16() == 429 => {
                    let body = r.text().await.unwrap_or_default();
                    let retry_after = serde_json::from_str::<serde_json::Value>(&body)
                        .ok()
                        .and_then(|v| v["retryAfter"].as_u64())
                        .unwrap_or(60);
                    eprintln!("[sync] rate limited, waiting {}s (attempt {})", retry_after, attempt);
                    tokio::time::sleep(Duration::from_secs(retry_after)).await;
                    continue;
                }
                Ok(r) => {
                    let status = r.status();
                    let body = r.text().await.unwrap_or_default();
                    return Err(format!("HTTP {}: {}", status, body));
                }
                Err(e) if attempt < 5 => {
                    tokio::time::sleep(Duration::from_secs(2u64.pow(attempt.min(4)))).await;
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

pub fn body_hash(body: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(body.as_bytes());
    hex::encode(h.finalize())
}
