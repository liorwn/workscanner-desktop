use serde::{Deserialize, Serialize};
use std::io::Read;

#[derive(Debug, Serialize, Deserialize)]
pub struct FdaStatus {
    pub granted: bool,
    pub reason: Option<String>,
}

/// Returns the path of the currently running binary (for FDA troubleshooting).
pub fn current_exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "unknown".to_string())
}

/// Detect FDA by trying to read 1 byte from chat.db.
/// errno 1 (EPERM) = no FDA. errno 2 (ENOENT) = Messages not set up.
pub fn fda_check() -> FdaStatus {
    let home = std::env::var("HOME").unwrap_or_default();
    let path = format!("{}/Library/Messages/chat.db", home);

    match std::fs::File::open(&path) {
        Ok(mut f) => {
            let mut buf = [0u8; 1];
            match f.read(&mut buf) {
                Ok(_) => FdaStatus { granted: true, reason: None },
                Err(e) => FdaStatus {
                    granted: false,
                    reason: Some(format!("read error: {}", e)),
                },
            }
        }
        Err(e) => {
            use std::io::ErrorKind;
            match e.kind() {
                ErrorKind::PermissionDenied => FdaStatus {
                    granted: false,
                    reason: Some(format!(
                        "Permission denied. Binary path: {}",
                        current_exe_path()
                    )),
                },
                ErrorKind::NotFound => FdaStatus {
                    granted: false,
                    reason: Some("Messages database not found — iMessage not set up on this Mac".to_string()),
                },
                _ => FdaStatus {
                    granted: false,
                    reason: Some(format!("{} (binary: {})", e, current_exe_path())),
                },
            }
        }
    }
}

/// Open System Settings → Privacy & Security → Full Disk Access via deep link.
pub fn open_fda_settings() -> Result<(), String> {
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
