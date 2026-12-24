//! The native app's own files: the workspace document and the saved layouts.

use std::path::PathBuf;

use zentra_backend::storage::{PresetStore, atomic_write};

pub const WORKSPACE_KEY: &str = "native-workspace";
pub const LAYOUTS_KEY: &str = "native-layouts";

/// One text file that is never overwritten while its contents could be lost.
#[derive(Default)]
pub struct TextFile {
    /// `None` never touches the disk.
    dir: Option<PathBuf>,
    key: &'static str,
    /// Unreadable and not copied: leave it alone.
    pub blocked: bool,
}

impl TextFile {
    pub fn new(dir: Option<PathBuf>, key: &'static str) -> Self {
        TextFile { dir, key, blocked: false }
    }

    /// Whether this run has a folder to keep the file in.
    #[allow(dead_code)]
    pub fn persistent(&self) -> bool {
        self.dir.is_some()
    }

    pub fn read(&mut self) -> Result<Option<String>, String> {
        let Some(dir) = &self.dir else { return Ok(None) };
        PresetStore::new(dir).read(self.key).inspect_err(|_| self.blocked = true)
    }

    /// Copies a damaged file to `.bad` before anything new is written over it.
    pub fn keep_bad(&mut self, raw: &str) -> Result<(), String> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let path = dir.join("presets").join(format!("{}.json.bad", self.key));
        atomic_write(&path, raw.as_bytes()).map_err(|e| {
            self.blocked = true;
            e.to_string()
        })
    }

    /// Atomic. Writes nothing without a folder or over a file that must stay.
    pub fn write(&self, text: &str) -> Result<(), String> {
        match &self.dir {
            Some(dir) if !self.blocked => PresetStore::new(dir).write(self.key, text),
            _ => Ok(()),
        }
    }
}
