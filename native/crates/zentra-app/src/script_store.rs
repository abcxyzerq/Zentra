//! The saved scripts and their unsaved drafts, in the same form as the old Zentra keeps them.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::persist::TextFile;

pub const SCRIPTS_KEY: &str = "zentra.scripts";
pub const DRAFTS_KEY: &str = "zentra.scripts.drafts";

#[derive(Debug, Clone, PartialEq)]
pub struct SavedScript {
    pub id: String,
    pub name: String,
    pub source: String,
    pub favorite: bool,
    /// Written by an agent and not saved by the user since.
    pub by_agent: bool,
    /// The agent session that created it.
    pub owner: Option<String>,
    /// The whole saved entry: fields this app does not know survive.
    rest: Map<String, Value>,
}

impl SavedScript {
    pub fn new(name: &str, source: &str) -> Self {
        SavedScript { id: new_id(), name: name.into(), source: source.into(), favorite: false, by_agent: false, owner: None, rest: Map::new() }
    }

    /// When it was last saved (epoch ms).
    pub fn updated_at(&self) -> Option<i64> {
        self.rest.get("updatedAt").and_then(Value::as_i64)
    }

    fn read(v: &Value) -> Option<Self> {
        let text = |key: &str| v[key].as_str().map(str::to_string);
        Some(SavedScript {
            id: text("id")?,
            source: text("source")?,
            name: text("name").unwrap_or_default(),
            favorite: v["favorite"].as_bool().unwrap_or(false),
            by_agent: v["author"].as_str() == Some("agent"),
            owner: text("owner"),
            rest: v.as_object()?.clone(),
        })
    }

    fn write(&self) -> Value {
        let mut out = self.rest.clone();
        out.insert("id".into(), json!(self.id));
        out.insert("name".into(), json!(self.name));
        out.insert("source".into(), json!(self.source));
        let mut set = |key: &str, value: Option<Value>| match value {
            Some(v) => drop(out.insert(key.into(), v)),
            None => drop(out.remove(key)),
        };
        set("favorite", self.favorite.then_some(json!(true)));
        set("author", self.by_agent.then_some(json!("agent")));
        set("owner", self.owner.as_ref().map(|o| json!(o)));
        Value::Object(out)
    }
}

/// shortcut: a comment or string holding `strategy(` reads as a strategy; parse the script if that bites.
pub fn is_strategy(source: &str) -> bool {
    source.match_indices("strategy").any(|(at, word)| {
        let before = source[..at].chars().next_back();
        !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') && source[at + word.len()..].trim_start().starts_with('(')
    })
}

/// A random version 4 UUID.
pub fn new_id() -> String {
    let mut b = [0u8; 16];
    // Without a random source the clock still gives a new id.
    if getrandom::fill(&mut b).is_err() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        b = now.to_le_bytes();
    }
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

pub struct ScriptStore {
    scripts: Vec<SavedScript>,
    /// Entries that could not be read as a script; written back as they are.
    kept: Vec<Value>,
    drafts: Map<String, Value>,
    scripts_file: TextFile,
    drafts_file: TextFile,
    /// Counts every change of a script, so views know when to look again.
    pub revision: u64,
    pub error: Option<String>,
}

impl ScriptStore {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let mut store = ScriptStore {
            scripts: Vec::new(),
            kept: Vec::new(),
            drafts: Map::new(),
            scripts_file: TextFile::new(dir.clone(), SCRIPTS_KEY),
            drafts_file: TextFile::new(dir, DRAFTS_KEY),
            revision: 0,
            error: None,
        };
        let (scripts, error) = load(&mut store.scripts_file);
        let (drafts, drafts_error) = load(&mut store.drafts_file);
        store.error = error.or(drafts_error);
        for v in scripts.as_array().into_iter().flatten() {
            match SavedScript::read(v) {
                Some(s) => store.scripts.push(s),
                None => store.kept.push(v.clone()),
            }
        }
        if let Value::Object(map) = drafts {
            store.drafts = map;
        }
        store
    }

    fn persist(&mut self) {
        self.revision += 1;
        let all: Vec<Value> = self.scripts.iter().map(SavedScript::write).chain(self.kept.iter().cloned()).collect();
        self.error = self.scripts_file.write(&Value::Array(all).to_string()).err();
    }

    /// Favourites first, then by name.
    pub fn list(&self) -> Vec<&SavedScript> {
        let mut out: Vec<&SavedScript> = self.scripts.iter().collect();
        out.sort_by_cached_key(|s| (!s.favorite, s.name.to_lowercase()));
        out
    }

    pub fn get(&self, id: &str) -> Option<&SavedScript> {
        self.scripts.iter().find(|s| s.id == id)
    }

    /// Adds or replaces a script and drops its draft. A save by the user (`owner` and `by_agent`
    /// unset by the caller) takes the agent mark away.
    pub fn save(&mut self, mut script: SavedScript, now_ms: i64) {
        script.rest.insert("updatedAt".into(), json!(now_ms));
        let id = script.id.clone();
        match self.scripts.iter_mut().find(|s| s.id == id) {
            Some(old) => *old = script,
            None => self.scripts.push(script),
        }
        self.set_draft(&id, None);
        self.persist();
    }

    pub fn remove(&mut self, id: &str) {
        self.scripts.retain(|s| s.id != id);
        self.set_draft(id, None);
        self.persist();
    }

    /// The code and any draft stay as they are.
    pub fn rename(&mut self, id: &str, name: &str) {
        if let Some(s) = self.scripts.iter_mut().find(|s| s.id == id) {
            s.name = name.into();
            self.persist();
        }
    }

    pub fn set_favorite(&mut self, id: &str, on: bool) {
        if let Some(s) = self.scripts.iter_mut().find(|s| s.id == id) {
            s.favorite = on;
            self.persist();
        }
    }

    pub fn draft(&self, id: &str) -> Option<&str> {
        self.drafts.get(id)?.as_str()
    }

    /// Unsaved editor text. `write_drafts` puts it on the disk, so typing does not write a file per key.
    pub fn set_draft(&mut self, id: &str, source: Option<&str>) {
        let changed = match source {
            Some(text) => self.drafts.insert(id.into(), json!(text)).is_none_or(|old| old != json!(text)),
            None => self.drafts.remove(id).is_some(),
        };
        if changed && source.is_none() {
            self.write_drafts();
        }
    }

    pub fn write_drafts(&mut self) {
        if let Err(e) = self.drafts_file.write(&Value::Object(self.drafts.clone()).to_string()) {
            self.error = Some(e);
        }
    }
}

/// The file's JSON; a damaged file is copied to `.bad` first.
fn load(file: &mut TextFile) -> (Value, Option<String>) {
    match file.read() {
        Ok(None) => (Value::Null, None),
        Ok(Some(raw)) => match serde_json::from_str(&raw) {
            Ok(v) => (v, None),
            Err(e) => (Value::Null, Some(file.keep_bad(&raw).err().unwrap_or_else(|| e.to_string()))),
        },
        Err(e) => (Value::Null, Some(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strategy_is_known_by_its_call() {
        assert!(is_strategy("strategy ('x')"));
        assert!(!is_strategy("mystrategy('x')"));
        assert!(!is_strategy("// my strategy"));
    }

    #[test]
    fn scripts_survive_a_restart_with_the_fields_of_others() {
        let dir = std::env::temp_dir().join(format!("zentra-scripts-{}", new_id()));
        std::fs::create_dir_all(dir.join("presets")).unwrap();
        std::fs::write(dir.join("presets/zentra.scripts.json"), r#"[{"id":"a","name":"A","source":"x","later":7},{"odd":1}]"#).unwrap();
        let mut store = ScriptStore::new(Some(dir.clone()));
        store.set_draft("a", Some("y"));
        store.write_drafts();
        assert_eq!(ScriptStore::new(Some(dir.clone())).draft("a"), Some("y"));
        let script = SavedScript { source: "y".into(), ..store.get("a").unwrap().clone() };
        store.save(script, 5);
        let store = ScriptStore::new(Some(dir.clone()));
        assert_eq!((store.get("a").unwrap().source.as_str(), store.draft("a")), ("y", None));
        let raw = std::fs::read_to_string(dir.join("presets/zentra.scripts.json")).unwrap();
        assert!(raw.contains("\"later\":7") && raw.contains("\"odd\":1"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
