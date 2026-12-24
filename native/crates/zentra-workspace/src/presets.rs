//! Saved layout presets: the grid and every chart's timeframe, indicators and look; never a
//! symbol, a drawing or what every tab shares.

use serde_json::{Map, Value, json};

use crate::workspace::{SETTING_KEYS, Workspace};

pub const NAME_MAX: usize = 60;
const ACCOUNT_KEY: &str = "desktop.replay-account";
/// The preset each tab last saved or applied, kept in the tab's `ext`.
const ACTIVE_KEY: &str = "desktop.layout";
const TAB_STATE: [&str; 6] = ["favorites", "timeframeFavorites", "symbolFavorites", "indicatorFavorites", "indicatorTemplates", "drawingTools"];

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub state: Value,
    /// The starred drawing tools, beside `state`.
    pub favorites: Option<Vec<String>>,
    pub saved_at: i64,
    rest: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub presets: Vec<Preset>,
    rest: Map<String, Value>,
    /// The text could not be read: copy the file before writing over it.
    pub damaged: bool,
}

fn drop_tab_state(state: &mut Map<String, Value>) {
    for key in TAB_STATE {
        state.remove(key);
    }
    if let Some(ext) = state.get_mut("ext").and_then(Value::as_object_mut) {
        ext.remove(ACCOUNT_KEY);
    }
}

fn charts(m: &mut Map<String, Value>) -> Vec<Map<String, Value>> {
    let a = m.remove("charts");
    a.as_ref().and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.as_object().cloned()).collect()
}

/// A workspace document as a preset keeps it.
pub fn snapshot(document: &Value) -> Value {
    let mut state = crate::object(Some(document));
    drop_tab_state(&mut state);
    let list: Vec<Value> = charts(&mut state)
        .into_iter()
        .map(|mut c| {
            for key in ["drawings", "symbol", "provider"] {
                c.remove(key);
            }
            Value::Object(c)
        })
        .collect();
    state.insert("charts".into(), Value::Array(list));
    Value::Object(state)
}

/// `preset` on the tab's own grid and charts: only the active chart takes the preset's
/// timeframe and indicators; it keeps its symbol, drawings and shared settings.
pub fn on_tab_content(live: &Value, preset: &Value) -> Value {
    let mut next = crate::object(Some(preset));
    drop_tab_state(&mut next);
    next.remove("theme");
    next.remove("timezone");
    let saved = charts(&mut next);
    let mut live = crate::object(Some(live));
    let mine = charts(&mut live);
    let active = next.get("activeCellId").cloned();
    let Some(source) = saved.iter().find(|c| c.get("id") == active.as_ref()).or(saved.first()) else {
        next.insert("charts".into(), json!([]));
        return Value::Object(next);
    };
    for key in ["layout", "trackSizes", "sync", "activeCellId"] {
        match live.get(key) {
            Some(v) => next.insert(key.into(), v.clone()),
            None => next.remove(key),
        };
    }
    let target = live.get("activeCellId").cloned().or_else(|| mine.first()?.get("id").cloned());
    let list: Vec<Value> = mine
        .into_iter()
        .map(|mine| {
            if mine.get("id") != target.as_ref() {
                return Value::Object(mine);
            }
            let mut chart = source.clone();
            for key in ["id", "symbol", "provider", "drawings"].iter().chain(&SETTING_KEYS) {
                match mine.get(*key) {
                    Some(v) => chart.insert((*key).into(), v.clone()),
                    // A preset's symbol stands in only for a chart without one.
                    None if *key == "symbol" => None,
                    None => chart.remove(*key),
                };
            }
            Value::Object(chart)
        })
        .collect();
    next.insert("charts".into(), Value::Array(list));
    Value::Object(next)
}

impl Library {
    pub fn read(raw: Option<&str>) -> Self {
        let Some(raw) = raw else { return Self::default() };
        let v: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
        let mut rest = crate::object(Some(&v));
        let Some(Value::Array(items)) = rest.remove("presets") else { return Self { damaged: true, ..Self::default() } };
        let mut lib = Self { rest, ..Self::default() };
        for item in items {
            let mut m = crate::object(Some(&item));
            let name = crate::text(m.remove("name").as_ref());
            let state = m.remove("state").filter(|s| !s.is_null());
            let (Some(name), Some(state)) = (name, state) else {
                lib.damaged = true;
                continue;
            };
            let favorites = m.remove("favorites").filter(Value::is_array).map(|f| crate::strings(Some(&f)));
            let saved_at = m.remove("savedAt").and_then(|v| v.as_i64()).unwrap_or(0);
            lib.presets.push(Preset { name, state, favorites, saved_at, rest: m });
        }
        lib
    }

    pub fn write(&self) -> String {
        let presets: Vec<Value> = self
            .presets
            .iter()
            .map(|p| {
                let mut m = p.rest.clone();
                m.insert("name".into(), json!(p.name));
                m.insert("state".into(), p.state.clone());
                m.insert("savedAt".into(), json!(p.saved_at));
                if let Some(f) = &p.favorites {
                    m.insert("favorites".into(), json!(f));
                }
                Value::Object(m)
            })
            .collect();
        let mut m = self.rest.clone();
        m.insert("presets".into(), Value::Array(presets));
        Value::Object(m).to_string()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.presets.iter().any(|p| p.name == clean(name))
    }

    /// The preset the tab last saved or applied, offered for a one-click update.
    pub fn active_of<'a>(&self, ws: &'a Workspace) -> Option<&'a str> {
        ws.rest.get("ext")?.get(ACTIVE_KEY)?.as_str().filter(|n| self.contains(n))
    }

    /// Saves the tab under `name`, replacing one of that name (ask first: [`Self::contains`]).
    pub fn save(&mut self, name: &str, ws: &mut Workspace, favorites: &[String], now_ms: i64) -> bool {
        let name = clean(name);
        if name.is_empty() {
            return false;
        }
        set_active(ws, &name);
        let preset = Preset { state: snapshot(&ws.to_value()), favorites: Some(favorites.to_vec()), saved_at: now_ms, name, rest: Map::new() };
        match self.presets.iter_mut().find(|p| p.name == preset.name) {
            Some(p) => *p = Preset { rest: std::mem::take(&mut p.rest), ..preset },
            None => {
                self.presets.push(preset);
                self.presets.sort_by_key(|p| p.name.to_lowercase());
            }
        }
        true
    }

    /// Applies a preset to the tab. Returns the starred drawing tools to set, if it holds any.
    pub fn apply(&self, name: &str, ws: &mut Workspace) -> Option<Option<Vec<String>>> {
        let preset = self.presets.iter().find(|p| p.name == name)?;
        let mut next = Workspace::from_value(&on_tab_content(&ws.to_value(), &preset.state));
        // What the preset did not carry stays as the tab has it.
        for (k, v) in &ws.rest {
            next.rest.entry(k.clone()).or_insert_with(|| v.clone());
        }
        // The tab's `ext` entries (its demo account) stay unless the preset has its own.
        if let (Some(mine), Some(theirs)) = (ws.rest.get("ext").and_then(Value::as_object), next.rest.get_mut("ext").and_then(Value::as_object_mut)) {
            for (k, v) in mine {
                theirs.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        *ws = next;
        set_active(ws, name);
        Some(preset.favorites.clone())
    }

    /// `replace` allows taking another preset's name, which removes that one.
    pub fn rename(&mut self, from: &str, to: &str, replace: bool) -> bool {
        let to = clean(to);
        if to.is_empty() || to == from || !self.presets.iter().any(|p| p.name == from) || (self.contains(&to) && !replace) {
            return false;
        }
        self.presets.retain(|p| p.name != to);
        for p in &mut self.presets {
            if p.name == from {
                p.name = to.clone();
            }
        }
        self.presets.sort_by_key(|p| p.name.to_lowercase());
        true
    }

    pub fn delete(&mut self, name: &str) -> bool {
        let n = self.presets.len();
        self.presets.retain(|p| p.name != name);
        n != self.presets.len()
    }
}

fn clean(name: &str) -> String {
    name.trim().chars().take(NAME_MAX).collect()
}

fn set_active(ws: &mut Workspace, name: &str) {
    let ext = ws.rest.entry("ext").or_insert_with(|| json!({}));
    if !ext.is_object() {
        *ext = json!({});
    }
    ext[ACTIVE_KEY] = json!(clean(name));
}

/// Where one saved text lives: the app's file, with the older webview copy as a fallback. The
/// caller does the reading and writing.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredText {
    pub current: Option<String>,
    /// The file exists but could not be read: this session must not overwrite it.
    pub file_writable: bool,
}

impl StoredText {
    /// `file` is the outcome of reading the file (`Err` when it exists but cannot be read).
    pub fn load(file: Result<Option<String>, ()>, fallback: Option<String>) -> Self {
        let file_writable = file.is_ok();
        Self { current: file.ok().flatten().or(fallback), file_writable }
    }

    /// Records a new value; returns true when it goes to the file, false for the fallback. A
    /// caller whose file write fails writes the fallback too.
    pub fn set(&mut self, value: &str) -> bool {
        self.current = Some(value.to_string());
        self.file_writable
    }
}
