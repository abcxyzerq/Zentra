#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod journal;
mod mt5_bridge;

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

fn main() {
    let app = tauri::Builder::default()
        .manage(journal::JournalServer::default())
        .invoke_handler(tauri::generate_handler![read_preset, write_preset, remove_preset, journal::journal_url])
        .setup(|_app| {
            tauri::async_runtime::spawn(mt5_bridge::run(mt5_bridge::Config::from_env()));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to run Zentra");
    app.run(|handle, event| {
        // The journal's server must not outlive the app, or it keeps its port and database open.
        if let tauri::RunEvent::Exit = event {
            handle.state::<journal::JournalServer>().stop();
        }
    });
}
