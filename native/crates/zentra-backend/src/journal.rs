//! Zentra Journal's storage. Keeps its data in `<app_data_dir>/journal`: one `journal.json`
//! and a `shots` folder of pictures. Journals kept by the earlier, separate journal server live
//! in the same folder as `journal.db`; `read_legacy_sqlite` reads that database once so the UI
//! can carry its trades, notes and pictures over.

use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// File-backed journal store rooted at `<app_data_dir>/journal`.
pub struct JournalStore {
    app_data_dir: PathBuf,
}

impl JournalStore {
    pub fn new(app_data_dir: impl Into<PathBuf>) -> Self {
        Self { app_data_dir: app_data_dir.into() }
    }

    fn data_dir(&self) -> Result<PathBuf, String> {
        let dir = self.app_data_dir.join("journal");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    fn shots_dir(&self) -> Result<PathBuf, String> {
        let dir = self.data_dir()?.join("shots");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    /// A picture's file in the shots folder. Names are ones this module made: letters, digits, `-`
    /// and one `.`, so a name from the caller can never point outside the folder.
    fn shot_path(&self, name: &str) -> Result<PathBuf, String> {
        let valid = !name.is_empty()
            && !name.starts_with('.')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
            && name.matches('.').count() == 1;
        if !valid {
            return Err("invalid picture name".into());
        }
        Ok(self.shots_dir()?.join(name))
    }

    /// The saved journal, or `None` before the first save.
    pub fn read(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(self.data_dir()?.join("journal.json")) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Save the journal atomically so a crash mid-write never leaves half a journal behind.
    pub fn write(&self, value: &str) -> Result<(), String> {
        let path = self.data_dir()?.join("journal.json");
        crate::storage::atomic_write(&path, value.as_bytes()).map_err(|e| e.to_string())
    }

    /// Save a picture with extension `ext` and return the generated file name.
    pub fn save_shot(&self, ext: &str, bytes: &[u8]) -> Result<String, String> {
        let name = new_shot_name(ext);
        fs::write(self.shot_path(&name)?, bytes).map_err(|e| e.to_string())?;
        Ok(name)
    }

    pub fn read_shot(&self, name: &str) -> Result<Vec<u8>, String> {
        fs::read(self.shot_path(name)?).map_err(|e| e.to_string())
    }

    /// Delete a picture; one already gone is fine.
    pub fn remove_shot(&self, name: &str) -> Result<(), String> {
        match fs::remove_file(self.shot_path(name)?) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    /// The earlier journal's data as JSON, or `None` when there is no earlier journal. Its
    /// pictures are copied into the shots folder and listed by the name they got. The database
    /// is opened read-only and left as it is.
    pub fn read_legacy_sqlite(&self) -> Result<Option<Value>, String> {
        let path = self.data_dir()?.join("journal.db");
        if !path.exists() {
            return Ok(None);
        }
        let db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| e.to_string())?;
        let mut shots = Vec::new();
        {
            let mut stmt = match db.prepare(
                "SELECT owner_type, owner_id, name, mime, data FROM attachments",
            ) {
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
                    fs::write(self.shot_path(&file)?, bytes).map_err(|e| e.to_string())?;
                    shots.push(json!({
                        "ownerType": row.get::<_, String>(0).map_err(|e| e.to_string())?,
                        "ownerId": row.get::<_, String>(1).map_err(|e| e.to_string())?,
                        "name": row.get::<_, String>(2).map_err(|e| e.to_string())?,
                        "file": file,
                    }));
                }
            }
        }
        Ok(Some(json!({
            "accounts": rows(&db, "SELECT id, name, alias, currency FROM accounts")?,
            "executions": rows(&db, "SELECT id, account_id, symbol, side, quantity, price, fee, executed_at, import_metadata_json FROM executions")?,
            "trades": rows(&db, "SELECT key, account_id, execution_ids_json, notes, tags_json, stop_loss, profit_target FROM trades")?,
            "days": rows(&db, "SELECT date, note FROM journal_days")?,
            "settings": rows(&db, "SELECT key, value FROM settings WHERE key = 'accountRules'")?,
            "shots": shots,
        })))
    }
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

/// Every row of `sql` as a JSON object keyed by column name. A table the database lacks (an
/// older journal) gives no rows.
fn rows(db: &Connection, sql: &str) -> Result<Vec<Value>, String> {
    let mut stmt = match db.prepare(sql) {
        Ok(stmt) => stmt,
        Err(e) if e.to_string().contains("no such") => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let names: Vec<String> = stmt.column_names().into_iter().map(|n| n.to_string()).collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("zentra-journal-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrip_journal_and_shots() {
        let dir = temp_dir("roundtrip");
        let store = JournalStore::new(&dir);
        assert_eq!(store.read().unwrap(), None);
        store.write(r#"{"trades":[]}"#).unwrap();
        assert_eq!(store.read().unwrap().as_deref(), Some(r#"{"trades":[]}"#));

        let name = store.save_shot("jpeg", b"\xff\xd8\xff").unwrap();
        assert!(name.ends_with(".jpg"), "{name}");
        assert_eq!(store.read_shot(&name).unwrap(), b"\xff\xd8\xff");
        store.remove_shot(&name).unwrap();
        assert!(store.read_shot(&name).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_shot_names() {
        let dir = temp_dir("bad-name");
        let store = JournalStore::new(&dir);
        for bad in ["", ".hidden.png", "../a.png", "a/b.png", "a.b.png", "noext", "a\\b.png"] {
            assert!(store.read_shot(bad).is_err(), "{bad}");
            assert!(store.remove_shot(bad).is_err(), "{bad}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_legacy_sqlite_returns_none() {
        let dir = temp_dir("no-legacy");
        let store = JournalStore::new(&dir);
        assert_eq!(store.read_legacy_sqlite().unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
