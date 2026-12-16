#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent;
mod journal;
mod mt5_bridge;
mod power;
mod token;

use std::{fs, io::ErrorKind, path::PathBuf};
use tauri::Manager;

/// The file a chart preset lives in: `<app data>/presets/<name>.json`. The name is reduced to
/// letters, digits, `-`, `_` and `.` so a key can never point outside that folder.
fn preset_path(app: &tauri::AppHandle, key: &str) -> Result<PathBuf, String> {
    let name: String = key.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect();
    if name.is_empty() || name.starts_with('.') {
        return Err("invalid preset name".into());
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("presets");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{name}.json")))
}

/// The saved preset, or `None` when none has been saved yet.
#[tauri::command]
fn read_preset(app: tauri::AppHandle, key: String) -> Result<Option<String>, String> {
    match fs::read_to_string(preset_path(&app, &key)?) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Save a preset. Written beside the target and renamed over it, so a crash mid-write never
/// leaves a half-written preset behind.
#[tauri::command]
fn write_preset(app: tauri::AppHandle, key: String, value: String) -> Result<(), String> {
    let path = preset_path(&app, &key)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, value).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Delete a saved preset; one that was never saved is already gone.
#[tauri::command]
fn remove_preset(app: tauri::AppHandle, key: String) -> Result<(), String> {
    match fs::remove_file(preset_path(&app, &key)?) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// The week's economic calendar as JSON, for the Trade panel's news guard. The feed sends no CORS
/// headers, so the webview cannot fetch it itself. The URL is fixed: nothing from the page reaches it.
#[tauri::command]
async fn news_calendar() -> Result<String, String> {
    // shortcut: runs the system's curl (Windows 10+, macOS, most Linux); move to an HTTP client crate if a target lacks it.
    tauri::async_runtime::spawn_blocking(|| {
        let mut command = std::process::Command::new("curl");
        command.args(["-sSfL", "--max-time", "20", "https://nfs.faireconomy.media/ff_calendar_thisweek.json"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up.
        }
        let out = command.output().map_err(|e| format!("curl: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        String::from_utf8(out.stdout).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Shows a system notification: price alerts and trade events reach the user while Zentra sits
/// behind other windows.
#[tauri::command]
fn notify(app: tauri::AppHandle, title: String, body: String) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification().builder().title(title).body(body).show().map_err(|e| e.to_string())
}

/// The in-memory token that lets Zentra's own windows trade through the MT5 relays.
struct RelayToken(std::sync::Arc<str>);

#[tauri::command]
fn relay_token(state: tauri::State<RelayToken>) -> String {
    state.0.to_string()
}

fn main() {
    let relay: std::sync::Arc<str> = token::random_hex(32).into();
    tauri::Builder::default()
        .manage(RelayToken(relay.clone()))
        .plugin(tauri_plugin_notification::init())
        // Pop-outs are only views of the main window: left open on their own they kept the process,
        // and its agent and MetaTrader ports, alive, so the next launch could not take them.
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            read_preset,
            write_preset,
            remove_preset,
            journal::journal_read,
            journal::journal_write,
            journal::journal_shot_save,
            journal::journal_shot_read,
            journal::journal_shot_remove,
            journal::journal_legacy,
            news_calendar,
            notify,
            relay_token,
            power::power_saving,
            agent::agent_enable,
            agent::agent_token,
            agent::agent_token_reset,
            agent::agent_reply,
            agent::agent_cpu_sample
        ])
        .setup(move |app| {
            use tauri::Emitter;
            let handle = app.handle().clone();
            app.manage(agent::AgentServer::new(Box::new(move |id, method, params, session| {
                handle
                    .emit_to("main", "agent://request", serde_json::json!({"id": id, "method": method, "params": params, "session": session}))
                    .map_err(|_| "Zentra window not available".to_string())
            })));
            tauri::async_runtime::spawn(mt5_bridge::run(mt5_bridge::Config::from_env(relay.clone())));
            tauri::async_runtime::spawn(mt5_bridge::run(mt5_bridge::Config::algo_from_env(relay)));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run Zentra");
}
