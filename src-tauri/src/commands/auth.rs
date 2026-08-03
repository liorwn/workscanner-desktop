use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AuthState {
    #[serde(rename = "hasKey")]
    pub has_key: bool,
    pub prefix: Option<String>,
    #[serde(rename = "apiUrl")]
    pub api_url: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ImportStat {
    pub count: u32,
    #[serde(rename = "lastImport")]
    pub last_import: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Config {
    api_key: Option<String>,
    api_url: Option<String>,
    #[serde(default)]
    import_stats: HashMap<String, ImportStat>,
}

fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    std::path::Path::new(&home)
        .join(".config")
        .join("workscanner")
        .join("config.json")
}

fn read_config() -> Config {
    let path = config_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_config(cfg: &Config) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    // chmod 600 — only owner can read
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn get_auth_state() -> AuthState {
    let cfg = read_config();
    match cfg.api_key.filter(|k| !k.is_empty()) {
        Some(k) => AuthState {
            has_key: true,
            prefix: Some(k.chars().take(16).collect()),
            api_url: cfg.api_url.unwrap_or_else(|| "http://localhost:3000".to_string()),
        },
        None => AuthState {
            has_key: false,
            prefix: None,
            api_url: cfg.api_url.unwrap_or_else(|| "http://localhost:3000".to_string()),
        },
    }
}

pub fn set_api_key(key: &str, api_url: &str) -> Result<AuthState, String> {
    let mut cfg = read_config();
    cfg.api_key = Some(key.to_string());
    cfg.api_url = Some(api_url.to_string());
    write_config(&cfg)?;
    Ok(get_auth_state())
}

pub fn clear_api_key() -> Result<(), String> {
    let mut cfg = read_config();
    cfg.api_key = None;
    write_config(&cfg)
}

pub fn get_stored_key() -> Option<String> {
    read_config().api_key.filter(|k| !k.is_empty())
}

pub fn get_stored_url() -> String {
    read_config()
        .api_url
        .unwrap_or_else(|| "http://localhost:3000".to_string())
}

pub fn get_import_stats() -> HashMap<String, ImportStat> {
    read_config().import_stats
}

pub fn save_import_stat(source: &str, count: u32) {
    let mut cfg = read_config();
    let now = {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        // Format as YYYY-MM-DD using simple division
        let days = secs / 86400;
        let z = days as i64 + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
        let y = if m <= 2 { y + 1 } else { y };
        format!("{:04}-{:02}-{:02}", y, m, d)
    };
    cfg.import_stats.insert(source.to_string(), ImportStat {
        count,
        last_import: Some(now),
    });
    let _ = write_config(&cfg);
}
