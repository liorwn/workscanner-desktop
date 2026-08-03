use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Default)]
pub struct AppState {
    pub imessage_running: AtomicBool,
    pub whatsapp_running: AtomicBool,
    pub telegram_running: AtomicBool,
}

/// RAII guard — resets the flag to false when dropped.
pub struct ScanGuard<'a>(&'a AtomicBool);

impl<'a> ScanGuard<'a> {
    pub fn acquire(flag: &'a AtomicBool, name: &str) -> Result<Self, String> {
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map_err(|_| format!("{} import is already in progress", name))?;
        Ok(ScanGuard(flag))
    }
}

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
