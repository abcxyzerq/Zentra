//! The drawings of every symbol, one file each, plus one file for the drawing preferences.
//! This store is the single source of truth: charts hold a copy of their symbol's document.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use zentra_backend::storage::{PresetStore, atomic_write};
use zentra_drawings::{Controller, Manager, Settings};

const SETTINGS_KEY: &str = "native-drawing-settings";

/// Symbol name and whether its prices are demo data.
pub type Market = (String, bool);

/// Hex, so that names differing in case or in characters a file name cannot hold stay apart.
pub fn file_key(symbol: &str) -> String {
    let hex: String = symbol.bytes().map(|b| format!("{b:02x}")).collect();
    format!("native-drawings-{hex}")
}

#[derive(Default)]
struct Doc {
    value: Value,
    /// Raised by every change, so that charts know to reload.
    version: u64,
    unsaved: bool,
    /// The file could not be read, so it must not be overwritten.
    blocked: bool,
}

#[derive(Default)]
pub struct DrawingStore {
    /// `None` never touches the disk.
    dir: Option<PathBuf>,
    docs: HashMap<Market, Doc>,
    saved_settings: Settings,
    /// The market and revision of a controller driven through [`Self::switch`].
    context: Option<(Market, u64)>,
}

impl DrawingStore {
    pub fn new(dir: Option<PathBuf>) -> Self {
        DrawingStore { dir, ..Default::default() }
    }

    fn presets(&self) -> Option<PresetStore> {
        self.dir.as_ref().map(PresetStore::new)
    }

    pub fn load_settings(&mut self, controller: &mut Controller) -> Result<(), String> {
        let Some(store) = self.presets() else { return Ok(()) };
        if let Some(raw) = store.read(SETTINGS_KEY)? {
            controller.manager.settings = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        }
        self.saved_settings = controller.manager.settings.clone();
        Ok(())
    }

    /// Reads the file of `market` the first time it is asked for.
    pub fn open(&mut self, market: &Market) -> Result<(), String> {
        if self.docs.contains_key(market) {
            return Ok(());
        }
        let mut doc = Doc { value: json!({ "version": 1, "drawings": [] }), ..Default::default() };
        let mut result = Ok(());
        let (symbol, demo) = market;
        match self.presets().filter(|_| !demo).map(|s| s.read(&file_key(symbol))) {
            None | Some(Ok(None)) => {}
            Some(Err(e)) => {
                doc.blocked = true;
                result = Err(e);
            }
            Some(Ok(Some(raw))) => {
                let parsed = serde_json::from_str::<Value>(&raw)
                    .map_err(|e| e.to_string())
                    .and_then(|v| Manager::default().load(&v).map(|_| v));
                match parsed {
                    Ok(v) => doc.value = v,
                    Err(e) => {
                        // New drawings may only be written once the copy is safe.
                        if let Some(dir) = &self.dir {
                            let path = dir.join("presets").join(format!("{}.json.bad", file_key(symbol)));
                            doc.blocked = atomic_write(&path, raw.as_bytes()).is_err();
                        }
                        result = Err(format!("Could not read the drawings of {symbol}: {e}"));
                    }
                }
            }
        }
        self.docs.insert(market.clone(), doc);
        result
    }

    pub fn document(&self, market: &Market) -> (Value, u64) {
        self.docs.get(market).map_or((Value::Null, 0), |d| (d.value.clone(), d.version))
    }

    pub fn version(&self, market: &Market) -> u64 {
        self.docs.get(market).map_or(0, |d| d.version)
    }

    /// Takes the new document of `market`; returns its version.
    pub fn put(&mut self, market: &Market, mut value: Value) -> u64 {
        value["symbol"] = json!(market.0);
        let doc = self.docs.entry(market.clone()).or_default();
        doc.value = value;
        doc.version += 1;
        doc.unsaved = true;
        doc.version
    }

    /// Grows with every change of any market.
    pub fn changes(&self) -> u64 {
        self.docs.values().map(|d| d.version).sum()
    }

    /// True while a real symbol's drawings are not on disk.
    pub fn has_unsaved(&self, settings: &Settings) -> bool {
        *settings != self.saved_settings || self.docs.iter().any(|(m, d)| !m.1 && d.unsaved && !d.blocked)
    }

    /// Writes what changed. A failed write stays unsaved and is tried again.
    pub fn flush(&mut self, settings: &Settings, demo: bool) -> Result<(), String> {
        let store = self.presets();
        if *settings != self.saved_settings {
            if let Some(store) = store.as_ref().filter(|_| !demo) {
                store.write(SETTINGS_KEY, &serde_json::to_string(settings).map_err(|e| e.to_string())?)?;
            }
            self.saved_settings = settings.clone();
        }
        let Some(store) = store else { return Ok(()) };
        let mut result = Ok(());
        for ((symbol, demo), doc) in &mut self.docs {
            if *demo || !doc.unsaved || doc.blocked {
                continue;
            }
            match store.write(&file_key(symbol), &doc.value.to_string()) {
                Ok(()) => doc.unsaved = false,
                Err(e) => result = Err(format!("Could not save drawings: {e}")),
            }
        }
        result
    }

    fn take(&mut self, controller: &Controller) {
        if let Some((market, revision)) = self.context.clone()
            && controller.manager.revision() != revision
        {
            self.put(&market, controller.manager.document());
            self.context = Some((market, controller.manager.revision()));
        }
    }

    /// One controller on the store: saves its symbol, then shows the drawings of `symbol`.
    /// One chart without a workspace.
    #[allow(dead_code)]
    pub fn switch(&mut self, controller: &mut Controller, symbol: &str, demo: bool) -> Result<(), String> {
        let saved = self.save(controller);
        controller.reset();
        let market = (symbol.to_string(), demo);
        let opened = self.open(&market);
        let (value, _) = self.document(&market);
        let loaded = controller.manager.load(&value);
        self.context = Some((market, controller.manager.revision()));
        saved.and(opened).and(loaded)
    }

    /// One chart without a workspace.
    #[allow(dead_code)]
    pub fn save(&mut self, controller: &Controller) -> Result<(), String> {
        self.take(controller);
        let demo = self.context.as_ref().is_some_and(|c| c.0.1);
        self.flush(&controller.manager.settings, demo)
    }
}
