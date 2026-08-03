mod audio;
mod commands;
mod db;
mod state;

use commands::auth::{self, AuthState, ImportStat};
use commands::imessage::ImportResult as ImessageResult;
use commands::permissions::FdaStatus;
use commands::whatsapp::ImportResult as WhatsappResult;
use commands::telegram::ImportResult as TelegramResult;
use state::{AppState, ScanGuard};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
fn get_auth_state() -> AuthState {
    auth::get_auth_state()
}

#[tauri::command]
fn set_api_key(key: String, api_url: Option<String>) -> Result<AuthState, String> {
    let url = api_url.unwrap_or_else(|| "http://localhost:3000".to_string());
    auth::set_api_key(&key, &url)
}

#[tauri::command]
fn clear_api_key() -> Result<(), String> {
    auth::clear_api_key()
}

#[tauri::command]
fn get_import_stats() -> std::collections::HashMap<String, ImportStat> {
    auth::get_import_stats()
}

#[tauri::command]
fn fda_check() -> FdaStatus {
    commands::permissions::fda_check()
}

#[tauri::command]
fn open_fda_settings() -> Result<(), String> {
    commands::permissions::open_fda_settings()
}

#[tauri::command]
async fn import_imessage(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    since: Option<String>,
    max_group_size: Option<u32>,
) -> Result<ImessageResult, String> {
    let _guard = ScanGuard::acquire(&state.imessage_running, "iMessage")?;
    let api_key = auth::get_stored_key().ok_or("No API key — paste one in the onboarding screen")?;
    let api_url = auth::get_stored_url();
    commands::imessage::import_imessage(app, since, max_group_size.unwrap_or(50), api_key, api_url).await
}

#[tauri::command]
async fn import_whatsapp_db(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    since: Option<String>,
    max_group_size: Option<u32>,
) -> Result<WhatsappResult, String> {
    let _guard = ScanGuard::acquire(&state.whatsapp_running, "WhatsApp")?;
    let api_key = auth::get_stored_key().ok_or("No API key — paste one in the onboarding screen")?;
    let api_url = auth::get_stored_url();
    commands::whatsapp::import_whatsapp_db(app, since, max_group_size.unwrap_or(10), api_key, api_url).await
}

#[tauri::command]
async fn import_whatsapp_txt(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    paths: Vec<String>,
) -> Result<WhatsappResult, String> {
    let _guard = ScanGuard::acquire(&state.whatsapp_running, "WhatsApp")?;
    let api_key = auth::get_stored_key().ok_or("No API key — paste one in the onboarding screen")?;
    let api_url = auth::get_stored_url();
    commands::whatsapp::import_whatsapp_txt(app, paths, api_key, api_url).await
}

#[tauri::command]
async fn import_telegram(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    json_path: String,
) -> Result<TelegramResult, String> {
    let _guard = ScanGuard::acquire(&state.telegram_running, "Telegram")?;
    let api_key = auth::get_stored_key().ok_or("No API key — paste one in the onboarding screen")?;
    let api_url = auth::get_stored_url();
    commands::telegram::import_telegram(app, json_path, api_key, api_url).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = Arc::new(AppState::default());
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_auth_state,
            set_api_key,
            clear_api_key,
            get_import_stats,
            fda_check,
            open_fda_settings,
            import_imessage,
            import_whatsapp_db,
            import_whatsapp_txt,
            import_telegram,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
