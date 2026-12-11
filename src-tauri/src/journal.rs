//! Zentra Journal's storage. The journal itself is part of the app's UI; here it keeps its data in
//! `<app data>/journal`: one `journal.json` and a `shots` folder of pictures. Journals kept by the
//! earlier, separate journal server live in the same folder as `journal.db`; `journal_legacy`
//! reads that database once so the UI can carry its trades, notes and pictures over.

use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;

fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("journal");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn shots_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = data_dir(app)?.join("shots");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// A picture's file in the shots folder. Names are ones this module made: letters, digits, `-`
/// and one `.`, so a name from the page can never point outside the folder.
fn shot_path(app: &tauri::AppHandle, name: &str) -> Result<PathBuf, String> {
    let valid = !name.is_empty()
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        && name.matches('.').count() == 1;
    if !valid {
        return Err("invalid picture name".into());
    }
    Ok(shots_dir(app)?.join(name))
}

/// A new picture name with the extension of its kind; unknown kinds are saved as `.png`.
fn new_shot_name(ext: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let ext = match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        _ => "png",
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{now:x}-{:x}.{ext}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// The saved journal, or `None` before the first save.
#[tauri::command]
pub fn journal_read(app: tauri::AppHandle) -> Result<Option<String>, String> {
    match fs::read_to_string(data_dir(&app)?.join("journal.json")) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Save the journal: written beside the file and renamed over it, so a crash mid-write never
/// leaves half a journal behind.
#[tauri::command]
pub fn journal_write(app: tauri::AppHandle, value: String) -> Result<(), String> {
    let path = data_dir(&app)?.join("journal.json");
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, value).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Save a picture sent as the request's raw body; the `x-ext` header names its kind. Returns
/// the name it is kept under.
#[tauri::command]
pub fn journal_shot_save(app: tauri::AppHandle, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected the picture's bytes".into());
    };
    let ext = request.headers().get("x-ext").and_then(|v| v.to_str().ok()).unwrap_or("png");
    let name = new_shot_name(ext);
    fs::write(shot_path(&app, &name)?, bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

#[tauri::command]
pub fn journal_shot_read(app: tauri::AppHandle, name: String) -> Result<tauri::ipc::Response, String> {
    fs::read(shot_path(&app, &name)?).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

/// Delete a picture; one already gone is fine.
#[tauri::command]
pub fn journal_shot_remove(app: tauri::AppHandle, name: String) -> Result<(), String> {
    match fs::remove_file(shot_path(&app, &name)?) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Every row of `sql` as a JSON object keyed by column name. A table the database lacks (an
/// older journal) gives no rows.
fn rows(db: &Connection, sql: &str) -> Result<Vec<Value>, String> {
    let mut stmt = match db.prepare(sql) {
        Ok(stmt) => stmt,
        Err(e) if e.to_string().contains("no such") => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let names: Vec<String> = stmt.column_names().map(|n| n.to_string()).collect();
    let mapped = stmt
        .query_map([], |row| {
            let mut obj = Map::new();
            for (i, name) in names.iter().enumerate() {
                let value = match row.get_ref(i)? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(n) => json!(n),
                    rusqlite::types::ValueRef::Real(n) => json!(n),
                    rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    rusqlite::types::ValueRef::Blob(_) => Value::Null,
                };
                obj.insert(name.clone(), value);
            }
            Ok(Value::Object(obj))
        })
        .map_err(|e| e.to_string())?;
    mapped.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// The earlier journal's data as JSON, or `None` when there is no earlier journal. Its pictures
/// are copied into the shots folder and listed by the name they got. The database is opened
/// read-only and left as it is.
#[tauri::command]
pub fn journal_legacy(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = data_dir(&app)?.join("journal.db");
    if !path.exists() {
        return Ok(None);
    }
    let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| e.to_string())?;
    let mut shots = Vec::new();
    {
        let mut stmt = match db.prepare("SELECT owner_type, owner_id, name, mime, data FROM attachments") {
            Ok(stmt) => Some(stmt),
            Err(e) if e.to_string().contains("no such") => None,
            Err(e) => return Err(e.to_string()),
        };
        if let Some(stmt) = stmt.as_mut() {
            let mut cursor = stmt.query([]).map_err(|e| e.to_string())?;
            while let Some(row) = cursor.next().map_err(|e| e.to_string())? {
                let mime: String = row.get(3).map_err(|e| e.to_string())?;
                let bytes: Vec<u8> = row.get(4).map_err(|e| e.to_string())?;
                let file = new_shot_name(mime.rsplit('/').next().unwrap_or("png"));
                fs::write(shot_path(&app, &file)?, bytes).map_err(|e| e.to_string())?;
                shots.push(json!({
                    "ownerType": row.get::<_, String>(0).map_err(|e| e.to_string())?,
                    "ownerId": row.get::<_, String>(1).map_err(|e| e.to_string())?,
                    "name": row.get::<_, String>(2).map_err(|e| e.to_string())?,
                    "file": file,
                }));
            }
        }
    }
    let dump = json!({
        "accounts": rows(&db, "SELECT id, name, alias, currency FROM accounts")?,
        "executions": rows(&db, "SELECT id, account_id, symbol, side, quantity, price, fee, executed_at, import_metadata_json FROM executions")?,
        "trades": rows(&db, "SELECT key, account_id, execution_ids_json, notes, tags_json, stop_loss, profit_target FROM trades")?,
        "days": rows(&db, "SELECT date, note FROM journal_days")?,
        "settings": rows(&db, "SELECT key, value FROM settings WHERE key = 'accountRules'")?,
        "shots": shots,
    });
    Ok(Some(dump.to_string()))
}
