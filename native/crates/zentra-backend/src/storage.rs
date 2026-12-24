//! Atomic file persistence and OS-standard app-data paths.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const LEGACY_APP_ID: &str = "com.vela.desktop";

/// Resolves the OS standard app-data directory for Zentra.
pub fn default_app_data_dir() -> io::Result<PathBuf> {
    os_app_data_dir("Zentra")
}

/// Resolves today's Tauri app-data directory (`com.vela.desktop`) if the OS env var is present.
pub fn legacy_app_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(appdata).join(LEGACY_APP_ID));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return Some(
                PathBuf::from(profile)
                    .join("AppData")
                    .join("Roaming")
                    .join(LEGACY_APP_ID),
            );
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(LEGACY_APP_ID)
        })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return Some(PathBuf::from(xdg).join(LEGACY_APP_ID));
        }
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".local").join("share").join(LEGACY_APP_ID))
    }
}

fn os_app_data_dir(name: &str) -> io::Result<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Ok(PathBuf::from(appdata).join(name));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return Ok(PathBuf::from(profile).join("AppData").join("Roaming").join(name));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(home).join("Library").join("Application Support").join(name));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return Ok(PathBuf::from(xdg).join(name));
        }
        if let Some(home) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(home).join(".local").join("share").join(name));
        }
    }
    std::env::current_dir().map(|d| d.join(name))
}

/// Writes `bytes` to a unique sibling temp file and renames it over `path`.
/// Never removes `path` before renaming, so a failed rename leaves the original intact.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT_TMP: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("tmp");
    let tmp = path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()));
    if let Err(e) = fs::write(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Key-value file store under `<app_data_dir>/presets/{name}.json`.
pub struct PresetStore {
    root: PathBuf,
}

impl PresetStore {
    pub fn new(app_data_dir: impl Into<PathBuf>) -> Self {
        Self { root: app_data_dir.into().join("presets") }
    }

    fn key_path(&self, key: &str) -> Result<PathBuf, String> {
        let stem = key.strip_suffix(".json").unwrap_or(key);
        let safe: String = stem
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect();
        if safe.is_empty() || safe.starts_with('.') {
            return Err("invalid preset key".into());
        }
        Ok(self.root.join(format!("{safe}.json")))
    }

    pub fn read(&self, key: &str) -> Result<Option<String>, String> {
        let path = self.key_path(key)?;
        match fs::read_to_string(path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn write(&self, key: &str, value: &str) -> Result<(), String> {
        let path = self.key_path(key)?;
        atomic_write(&path, value.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn remove(&self, key: &str) -> Result<(), String> {
        let path = self.key_path(key)?;
        match fs::remove_file(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir()
            .join(format!("zentra-storage-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = temp_dir("replace");
        let file = dir.join("state.json");
        atomic_write(&file, b"first").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "first");
        atomic_write(&file, b"second").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "second");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preset_store_roundtrip_and_json_extension() {
        let dir = temp_dir("preset");
        let store = PresetStore::new(&dir);
        assert_eq!(store.read("layout").unwrap(), None);
        store.write("layout", r#"{"theme":"dark"}"#).unwrap();
        assert!(dir.join("presets").join("layout.json").exists());
        assert_eq!(store.read("layout").unwrap().as_deref(), Some(r#"{"theme":"dark"}"#));
        assert_eq!(store.read("layout.json").unwrap().as_deref(), Some(r#"{"theme":"dark"}"#));
        store.remove("layout").unwrap();
        assert_eq!(store.read("layout").unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preset_store_sanitizes_and_blocks_traversal() {
        let dir = temp_dir("reject");
        let store = PresetStore::new(&dir);
        for bad in ["", ".hidden", "../secret", "..\\secret"] {
            assert!(store.read(bad).is_err(), "{bad}");
            assert!(store.write(bad, "x").is_err(), "{bad}");
            assert!(store.remove(bad).is_err(), "{bad}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
