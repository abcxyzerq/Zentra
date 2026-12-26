//! Chart settings, indicator settings and saved layouts. Changes show at once; Cancel restores
//! the document the dialog opened on.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use zentra_workspace::app::App as Doc;
use zentra_workspace::presets::Library;
use zentra_workspace::settings::{ChangeSet, Form, Input, Kind};

use super::cell::input_to_value;
use super::import_app::{ImportDialog, ImportMsg};
use super::prefs::{PrefMsg, Prefs};
use super::study_app;
use super::i18n::msg;
use super::{App, Message};

#[derive(Debug, Clone)]
pub enum DialogMsg {
    OpenChart,
    /// The same on one of its pages.
    OpenChartAt(usize),
    Pref(PrefMsg),
    /// Instance id of an indicator of the active chart.
    OpenIndicator(String),
    OpenVolume,
    OpenLayouts,
    Set(String, Value),
    Typed(String, String),
    Popover(String),
    Ok,
    Cancel,
    Reset,
    LayoutName(String),
    LayoutSave,
    LayoutLoad(String),
    LayoutRename(String),
    LayoutDelete(String),
    Confirm,
    Deny,
}


/// Stands for the volume in [`SettingsDialog::target`].
const VOLUME: usize = usize::MAX;

pub struct SettingsDialog {
    /// Position in the chart's indicator list.
    pub target: usize,
    pub title: String,
    pub form: Form,
    /// What is typed in the text fields, valid or not.
    pub typed: BTreeMap<String, String>,
    before: Doc,
    /// The input whose colour picker or time list is open.
    pub open: Option<String>,
    /// The settings of a Strategies canvas chart: its id and the look it had.
    canvas: Option<(String, Option<Map<String, Value>>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Question {
    Replace(String),
    Rename(String, String),
    Delete(String),
}

pub struct LayoutDialog {
    pub library: Library,
    pub name: String,
    /// The layout being renamed to what is typed.
    pub renaming: Option<String>,
    pub question: Option<Question>,
    pub error: Option<String>,
}

pub enum Dialog {
    Settings(Box<SettingsDialog>),
    Prefs(Prefs),
    Layouts(LayoutDialog),
    Import(ImportDialog),
}

fn core_input(schema: &zentra_core::InputSchema) -> Input {
    let mut out = Input::from_core(schema);
    out.title = format!("{}\u{1}{}", schema.group, out.title);
    out.hint = schema.hint.into();
    out
}

/// Where a chart setting lives in the saved chart; `rendererConfig` otherwise.
const REST_KEYS: [&str; 5] = ["priceStyle", "watermark", "indicatorTitles", "indicatorValues", "statuslineParts"];

impl App {
    fn open_dialog(&mut self, target: usize, title: String, schema: Vec<Input>, saved: &Map<String, Value>) {
        let form = Form::open(schema, saved);
        let typed = form.values().iter().map(|(k, v)| (k.clone(), plain(v))).collect();
        self.menu = None;
        self.wheel.close();
        self.dialog = Some(Dialog::Settings(Box::new(SettingsDialog { target, title, form, typed, before: self.doc.clone(), open: None, canvas: None })));
    }

    /// "Settings…" of a canvas chart: the chart settings, kept with that chart alone.
    pub(super) fn open_canvas_settings(&mut self, chart: &str) {
        let Some(node) = self.strategies.canvas.charts.iter().find(|n| n.id == chart) else { return };
        let look = node.look.clone();
        let config = Value::Object(look.clone().unwrap_or_default());
        let mut saved = look.clone().unwrap_or_default();
        let mut palette = zentra_chart::ChartPalette::of(self.theme_id());
        super::cell::paint_config(&mut palette, &config);
        saved.entry("priceStyle").or_insert_with(|| json!("line"));
        saved.insert("upColor".into(), json!(super::script_app::hex(palette.bull)));
        saved.insert("downColor".into(), json!(super::script_app::hex(palette.bear)));
        if let Some(grid) = saved.get("grid").cloned() {
            saved.insert("gridLines".into(), grid);
        }
        // A canvas chart has no legend: no indicator titles or values to set.
        let schema = zentra_workspace::settings::chart_schema().into_iter().filter(|i| !i.key.starts_with("indicator")).collect();
        let title = format!("{} · {}", node.symbol.trim_start_matches("mt5:"), msg("settings.heading", "Settings"));
        self.open_dialog(0, title, schema, &saved);
        if let Some(Dialog::Settings(d)) = &mut self.dialog {
            d.canvas = Some((chart.into(), look));
        }
    }

    fn apply_to_canvas(&mut self, chart: &str, changes: ChangeSet) {
        let Some(node) = self.strategies.canvas.charts.iter_mut().find(|n| n.id == chart) else { return };
        let look = node.look.get_or_insert_with(Map::new);
        for (key, value) in changes {
            match key.as_str() {
                "upColor" | "downColor" => {
                    let candles = look.entry("candles").or_insert_with(|| json!({}));
                    if !candles.is_object() {
                        *candles = json!({});
                    }
                    candles[if key == "upColor" { "up" } else { "down" }] = value;
                }
                "gridLines" => {
                    look.insert("grid".into(), value);
                }
                _ => {
                    look.insert(key, value);
                }
            }
        }
        self.save_strategies();
    }

    fn apply_dialog(&mut self, changes: ChangeSet) {
        let Some(Dialog::Settings(d)) = &self.dialog else { return };
        match d.canvas.as_ref().map(|c| c.0.clone()) {
            Some(chart) => self.apply_to_canvas(&chart, changes),
            None => {
                let at = d.target;
                if at == VOLUME {
                    return self.set_volume(changes);
                }
                self.apply_changes(Some(at), changes);
            }
        }
    }

    pub(super) fn apply_changes(&mut self, target_indicator: Option<usize>, changes: ChangeSet) {
        if changes.is_empty() {
            return;
        }
        if let Some(at) = target_indicator {
            let mut list = self.indicator_list();
            for (key, value) in changes {
                list[at]["inputs"][key] = value;
            }
            self.edit_chart(|rest| {
                rest.insert("indicators".into(), list);
            });
            return;
        }
        for (key, value) in changes {
            match key.as_str() {
                "theme" | "timezone" => {
                    let tab = self.active.0.clone();
                    if let Some(t) = self.doc.tab_mut(&tab) {
                        t.workspace.rest.insert(key, value);
                    }
                }
                "language" => {
                    self.doc.rest.insert(key, value);
                }
                "upColor" | "downColor" => {
                    let side = if key == "upColor" { "up" } else { "down" };
                    let mut candles = self.workspace().active().rest.get("rendererConfig").map(|c| c["candles"].clone()).unwrap_or_default();
                    if !candles.is_object() {
                        candles = json!({});
                    }
                    candles[side] = value;
                    self.set_config("candles", candles);
                }
                "gridLines" => self.set_config("grid", value),
                k if REST_KEYS.contains(&k) => self.edit_chart(|rest| {
                    rest.insert(key, value);
                }),
                _ => self.set_config(&key, value),
            }
        }
        self.share();
    }

    /// Takes the chart settings back to the built-in ones, which depend on the theme.
    pub(super) fn reset_chart(&mut self) {
        self.edit_chart(|rest| {
            rest.remove("rendererConfig");
            for key in REST_KEYS {
                rest.remove(key);
            }
        });
        self.share();
        // The other charts hold their own copy of the shared look.
        let chart = self.workspace().active().rest.clone();
        for w in &mut self.doc.windows {
            for tab in w.tabs.iter_mut() {
                for c in tab.workspace.all_charts_mut() {
                    c.rest.remove("rendererConfig");
                    for key in REST_KEYS {
                        match chart.get(key) {
                            Some(v) => c.rest.insert(key.into(), v.clone()),
                            None => c.rest.remove(key),
                        };
                    }
                }
            }
        }
    }

    pub(super) fn update_dialog(&mut self, m: DialogMsg) {
        use DialogMsg as M;
        match m {
            M::OpenChart => {
                self.menu = None;
                self.wheel.close();
                self.dialog = Some(Dialog::Prefs(Prefs::default()));
            }
            M::OpenChartAt(tab) => {
                self.update_dialog(M::OpenChart);
                self.update_dialog(M::Pref(super::prefs::PrefMsg::Tab(tab)));
            }
            M::Pref(m) => self.update_prefs(m),
            M::OpenVolume => {
                let saved = self.chart_config()["volume"].as_object().cloned().unwrap_or_default();
                // What is chosen shows at half its strength.
                let look = zentra_chart::ChartPalette::of(self.theme_id());
                let ink = |c: iced::Color| json!(format!("{}{:02x}", super::script_app::hex(c), (c.a * 510.0).min(255.0).round() as u8));
                let height = (look.volume_height * 100.0).round() as i64;
                let mut schema = vec![
                    Input::new("upColor", &format!("\u{1}{}", msg("volume.up", "Up color")), Kind::Colour, ink(look.volume_up)),
                    Input::new("downColor", &format!("\u{1}{}", msg("volume.down", "Down color")), Kind::Colour, ink(look.volume_down)),
                    Input::new("height", &format!("\u{1}{}", msg("volume.height", "Height %")), Kind::Integer { min: 5, max: 100 }, json!(height)),
                ];
                schema[2].hint = msg("volume.height.hint", "How much of the pane the tallest volume bar fills.").into();
                self.open_dialog(VOLUME, msg("data.volume", "Volume").to_string(), schema, &saved);
            }
            M::OpenIndicator(instance) => {
                let core = self.built_in().count();
                let own = self.studies.len();
                if let Some((j, s)) = self.script_studies.iter().enumerate().find(|s| s.1.instance == instance) {
                    let (title, schema) = (s.label(), s.dialog_schema());
                    let saved: Map<String, Value> = s.values();
                    self.open_dialog(core + own + j, title, schema, &saved);
                    return;
                }
                if let Some((j, study)) = self.studies.iter().enumerate().find(|s| s.1.instance == instance) {
                    let Some(desc) = study_app::descriptor(study.type_id) else { return };
                    let saved: Map<String, Value> = study.inputs.iter().map(|(k, v)| (k.clone(), input_to_value(v))).collect();
                    let title = study_app::title(desc.type_id).to_string();
                    self.open_dialog(core + j, title, study_app::dialog_schema(desc), &saved);
                    return;
                }
                let Some((at, indicator)) = self.built_in().enumerate().find(|i| i.1.instance_id == instance) else { return };
                let Some(desc) = self.engine.indicators.registry().get(&indicator.indicator_id) else { return };
                let title = desc.short_name.to_string();
                let schema = desc.inputs.iter().map(core_input).collect();
                let saved: Map<String, Value> = indicator.inputs.iter().map(|(k, v)| (k.clone(), input_to_value(v))).collect();
                self.open_dialog(at, title, schema, &saved);
            }
            M::OpenLayouts => {
                self.menu = None;
                let raw = self.layouts_file.read();
                let mut error = raw.as_ref().err().cloned();
                let raw = raw.ok().flatten();
                let library = Library::read(raw.as_deref().or(self.layouts_memory.as_deref()));
                if library.damaged
                    && let Some(raw) = &raw
                {
                    error = Some(match self.layouts_file.keep_bad(raw) {
                        Ok(()) => msg("error.layouts.damaged", "Some saved layouts could not be read; a .bad copy was kept.").into(),
                        Err(e) => e,
                    });
                }
                let name = library.active_of(self.workspace()).unwrap_or_default().to_string();
                self.dialog = Some(Dialog::Layouts(LayoutDialog { library, name, renaming: None, question: None, error }));
            }
            M::Set(key, value) => self.set_setting(key, value),
            M::Popover(key) => {
                if let Some(Dialog::Settings(d)) = &mut self.dialog {
                    d.open = if d.open.as_ref() == Some(&key) { None } else { Some(key) };
                    d.typed.remove("hex");
                }
            }
            M::Typed(key, text) => {
                let Some(Dialog::Settings(d)) = &mut self.dialog else { return };
                // One half of a session, typed as "18:00".
                if let Some((key, half)) = key.rsplit_once('#') {
                    let now = d.form.get(key).and_then(Value::as_str).unwrap_or_default();
                    let mut ends: Vec<String> = now.splitn(2, '-').map(str::to_string).collect();
                    ends.resize(2, String::new());
                    ends[usize::from(half == "1")] = text.trim().replace(':', "");
                    d.typed.insert(format!("{key}#{half}"), text);
                    let (key, value) = (key.to_string(), ends.join("-"));
                    return self.set_setting(key, json!(value));
                }
                if key == "hex" {
                    let target = d.open.clone();
                    d.typed.insert(key, text.clone());
                    if let Some(target) = target {
                        self.set_setting(target, json!(text.trim()));
                    }
                    return;
                }
                let Some(input) = d.form.schema.iter().find(|i| i.key == key) else { return };
                let value = match input.kind {
                    Kind::Number { .. } => text.trim().parse::<f64>().ok().map(|v| json!(v)),
                    Kind::Integer { .. } => text.trim().parse::<i64>().ok().map(|v| json!(v)),
                    _ => Some(json!(text.trim())),
                };
                d.typed.insert(key.clone(), text);
                if let Some(value) = value {
                    self.set_setting(key, value);
                }
            }
            M::Ok => self.dialog = None,
            M::Cancel => {
                if let Some(Dialog::Settings(d)) = self.dialog.take() {
                    match d.canvas {
                        Some((chart, look)) => {
                            if let Some(node) = self.strategies.canvas.charts.iter_mut().find(|n| n.id == chart) {
                                node.look = look;
                                self.save_strategies();
                            }
                        }
                        None => self.doc = d.before,
                    }
                }
            }
            M::Reset => {
                let Some(Dialog::Settings(d)) = &mut self.dialog else { return };
                let changes = d.form.reset();
                d.typed = d.form.values().iter().map(|(k, v)| (k.clone(), plain(v))).collect();
                // The volume's defaults are the style's own, so nothing of them is kept.
                match d.target == VOLUME && d.canvas.is_none() {
                    true => self.reset_volume(),
                    false => self.apply_dialog(changes),
                }
            }
            M::LayoutName(name) => {
                if let Some(Dialog::Layouts(d)) = &mut self.dialog {
                    d.name = name;
                    d.question = None;
                }
            }
            M::LayoutSave => {
                let Some(Dialog::Layouts(d)) = &mut self.dialog else { return };
                let name = d.name.trim().to_string();
                if name.is_empty() {
                    return;
                }
                match d.renaming.clone() {
                    Some(from) if from != name && d.library.contains(&name) => d.question = Some(Question::Rename(from, name)),
                    Some(from) => {
                        d.library.rename(&from, &name, false);
                        d.renaming = None;
                        self.write_layouts();
                    }
                    None if d.library.contains(&name) => d.question = Some(Question::Replace(name)),
                    None => self.save_layout(&name),
                }
            }
            M::LayoutRename(name) => {
                if let Some(Dialog::Layouts(d)) = &mut self.dialog {
                    d.name = name.clone();
                    d.renaming = Some(name);
                    d.question = None;
                }
            }
            M::LayoutDelete(name) => {
                if let Some(Dialog::Layouts(d)) = &mut self.dialog {
                    d.question = Some(Question::Delete(name));
                }
            }
            M::Confirm => {
                let Some(Dialog::Layouts(d)) = &mut self.dialog else { return };
                match d.question.take() {
                    Some(Question::Replace(name)) => self.save_layout(&name),
                    Some(Question::Rename(from, to)) => {
                        d.library.rename(&from, &to, true);
                        d.renaming = None;
                        self.write_layouts();
                    }
                    Some(Question::Delete(name)) => {
                        d.library.delete(&name);
                        self.write_layouts();
                    }
                    None => {}
                }
            }
            M::Deny => {
                if let Some(Dialog::Layouts(d)) = &mut self.dialog {
                    d.question = None;
                    d.renaming = None;
                }
            }
            M::LayoutLoad(name) => {
                let Some(Dialog::Layouts(d)) = &self.dialog else { return };
                let library = d.library.clone();
                let tab = self.active.0.clone();
                let favorites = self.doc.tab_mut(&tab).and_then(|t| library.apply(&name, &mut t.workspace));
                if let Some(favorites) = favorites {
                    if let Some(favorites) = favorites {
                        self.view_state.drawings.manager.settings.favourites = favorites;
                    }
                    self.share();
                    self.dialog = None;
                }
            }
        }
    }

    fn set_setting(&mut self, key: String, value: Value) {
        let Some(Dialog::Settings(d)) = &mut self.dialog else { return };
        let Some(changes) = d.form.set(&key, &value) else { return };
        if let Some(Some(input)) = changes.contains_key(&key).then(|| d.form.schema.iter().find(|i| i.key == key))
            && input.kind == Kind::Session
            && d.open.is_some()
        {
            d.typed.remove(&format!("{key}#0"));
            d.typed.remove(&format!("{key}#1"));
            d.open = None;
        }
        // A picked value shows in its text field; a typed one keeps what was typed.
        if let Some(v) = changes.get(&key)
            && !matches!(d.form.schema.iter().find(|i| i.key == key).map(|i| &i.kind), Some(Kind::Number { .. } | Kind::Integer { .. }))
        {
            d.typed.insert(key, plain(v));
        }
        self.apply_dialog(changes);
    }

    fn save_layout(&mut self, name: &str) {
        let Some(Dialog::Layouts(d)) = &mut self.dialog else { return };
        let favorites = self.cells[&self.active].view_state.drawings.manager.settings.favourites.clone();
        let tab = self.active.0.clone();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        if let Some(t) = self.doc.tab_mut(&tab) {
            d.library.save(name, &mut t.workspace, &favorites, now);
        }
        self.write_layouts();
    }

    fn write_layouts(&mut self) {
        let Some(Dialog::Layouts(d)) = &mut self.dialog else { return };
        let text = d.library.write();
        match self.layouts_file.write(&text) {
            Ok(()) => d.error = None,
            Err(e) => d.error = Some(format!("{}: {e}", msg("error.layouts.save", "Could not save the layouts"))),
        }
        // Kept for this run, also without a data folder or after a failed write.
        self.layouts_memory = Some(text);
    }

    /// Escape closes a dialog. Settings were applied as they changed: only Cancel takes them back.
    pub(super) fn dismiss_dialog(&mut self) -> Option<Message> {
        match &self.dialog {
            Some(Dialog::Settings(_)) => Some(Message::Dialog(DialogMsg::Ok)),
            Some(Dialog::Prefs(p)) => Some(Message::Dialog(if p.open.is_some() { DialogMsg::Pref(PrefMsg::Close) } else { DialogMsg::Ok })),
            Some(Dialog::Layouts(d)) if d.question.is_some() => Some(Message::Dialog(DialogMsg::Deny)),
            Some(Dialog::Layouts(_)) => Some(Message::Dialog(DialogMsg::Ok)),
            Some(Dialog::Import(_)) => Some(Message::Import(ImportMsg::Close)),
            None => None,
        }
    }
}

fn plain(v: &Value) -> String {
    match v.as_f64() {
        // A whole number reads without its ".0".
        Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
        _ => v.as_str().map_or_else(|| v.to_string(), str::to_string),
    }
}
