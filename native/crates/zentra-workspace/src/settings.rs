//! One typed model for chart, app and indicator settings: a schema of inputs with defaults and
//! ranges, and a form that holds a dialog's changes.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use zentra_core::{ChartType, InputKind, InputSchema, InputValue};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Number { min: f64, max: f64, step: f64 },
    Integer { min: i64, max: i64 },
    Bool,
    Choice(Vec<String>),
    /// `#rgb`, `#rrggbb` or `#rrggbbaa`.
    Colour,
    Source,
    Symbol,
    Timeframe,
    /// `HHMM-HHMM`.
    Session,
    Text,
}

pub const SOURCES: [&str; 7] = ["open", "high", "low", "close", "hl2", "hlc3", "ohlc4"];
/// The longest text a setting keeps.
const TEXT_MAX: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub key: String,
    pub title: String,
    pub kind: Kind,
    pub default: Value,
    /// What the round info mark beside the control says.
    pub hint: String,
    /// Inputs with the same non-empty value share one row of the dialog.
    pub inline: String,
}

impl Input {
    pub fn new(key: &str, title: &str, kind: Kind, default: Value) -> Self {
        Self { key: key.into(), title: title.into(), kind, default, hint: String::new(), inline: String::new() }
    }

    /// `value` as this input keeps it (numbers clamped to the range), or `None` when it is not one.
    pub fn accept(&self, value: &Value) -> Option<Value> {
        let text = || value.as_str().filter(|s| !s.is_empty() && s.len() <= TEXT_MAX);
        match &self.kind {
            Kind::Number { min, max, .. } => value.as_f64().filter(|v| v.is_finite()).map(|v| json!(v.clamp(*min, *max))),
            Kind::Integer { min, max } => {
                let v = value.as_i64().or_else(|| value.as_f64().filter(|v| v.is_finite()).map(|v| v.round() as i64));
                v.map(|v| json!(v.clamp(*min, *max)))
            }
            Kind::Bool => value.is_boolean().then(|| value.clone()),
            Kind::Choice(options) => text().filter(|s| options.iter().any(|o| o == s)).map(|s| json!(s)),
            Kind::Colour => text()
                .filter(|s| s.strip_prefix('#').is_some_and(|h| [3, 6, 8].contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit())))
                .map(|s| json!(s)),
            Kind::Source => text().filter(|s| SOURCES.contains(s)).map(|s| json!(s)),
            Kind::Symbol | Kind::Timeframe => text().map(|s| json!(s)),
            Kind::Session => text().filter(|s| is_session(s)).map(|s| json!(s)),
            Kind::Text => value.as_str().filter(|s| s.len() <= TEXT_MAX).map(|s| json!(s)),
        }
    }

    pub fn from_core(s: &InputSchema) -> Self {
        let default = match &s.default {
            InputValue::Int(v) => json!(v),
            InputValue::Float(v) => json!(v),
            InputValue::Bool(v) => json!(v),
            InputValue::Str(v) | InputValue::Color(v) => json!(v),
        };
        let kind = match s.kind {
            InputKind::Int => Kind::Integer { min: s.min.map_or(i64::MIN, |v| v as i64), max: s.max.map_or(i64::MAX, |v| v as i64) },
            InputKind::Float => Kind::Number { min: s.min.unwrap_or(f64::MIN), max: s.max.unwrap_or(f64::MAX), step: s.step.unwrap_or(0.1) },
            InputKind::Bool => Kind::Bool,
            InputKind::Select => Kind::Choice(s.options.iter().map(|o| o.to_string()).collect()),
            InputKind::Color => Kind::Colour,
            InputKind::Source => Kind::Source,
        };
        Self::new(s.key, s.title, kind, default)
    }
}

fn is_session(s: &str) -> bool {
    let hhmm = |t: &str| t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()) && t[..2] < *"24" && t[2..] < *"60";
    s.split_once('-').is_some_and(|(a, b)| hhmm(a) && hhmm(b))
}

fn choice(options: &[&str]) -> Kind {
    Kind::Choice(options.iter().map(|o| o.to_string()).collect())
}

pub fn chart_schema() -> Vec<Input> {
    let types: Vec<&str> = ChartType::ALL.iter().map(ChartType::id).collect();
    let bool = |k: &str, t: &str, d: bool| Input::new(k, t, Kind::Bool, json!(d));
    vec![
        Input::new("priceStyle", "Chart type", choice(&types), json!("candlestick")),
        Input::new("upColor", "Up colour", Kind::Colour, json!("#26a69a")),
        Input::new("downColor", "Down colour", Kind::Colour, json!("#ef5350")),
        bool("sessionBreaks", "Session breaks", false),
        bool("showLastPriceLine", "Last price line", true),
        bool("includeOverlaysInAutoScale", "Fit overlays in the price scale", false),
        bool("gridLines", "Grid lines", true),
        bool("watermark", "Watermark", false),
        bool("indicatorTitles", "Indicator titles", true),
        bool("indicatorValues", "Indicator values", true),
        Input::new("priceScale", "Price scale", choice(&["linear", "logarithmic", "percentage", "indexed"]), json!("linear")),
        Input::new("rightOffset", "Right margin (bars)", Kind::Integer { min: 0, max: 500 }, json!(10)),
    ]
}

pub fn app_schema() -> Vec<Input> {
    let zones: Vec<&str> = crate::time::ZONES.iter().map(|z| z.0).collect();
    vec![
        Input::new("theme", "Theme", choice(&["quiet-dark", "quiet-light", "halo-dark", "halo-light", "dark", "light", "pastel-dark", "pastel"]), json!("quiet-dark")),
        Input::new("timezone", "Time zone", choice(&zones), json!("Etc/UTC")),
        Input::new("language", "Language", choice(&["en", "vi"]), json!("en")),
        Input::new("favoritesMode", "Show favorites as", choice(&["wheel", "bar"]), json!("wheel")),
    ]
}

/// A settings dialog: changes show at once, OK keeps them, Cancel restores, Reset takes defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub schema: Vec<Input>,
    original: BTreeMap<String, Value>,
    values: BTreeMap<String, Value>,
}

/// The keys that changed and their new values.
pub type ChangeSet = BTreeMap<String, Value>;

impl Form {
    /// Opens on `saved`; a missing or bad value takes its default.
    pub fn open(schema: Vec<Input>, saved: &serde_json::Map<String, Value>) -> Self {
        let values: BTreeMap<String, Value> = schema
            .iter()
            .map(|i| (i.key.clone(), saved.get(&i.key).and_then(|v| i.accept(v)).unwrap_or_else(|| i.default.clone())))
            .collect();
        Self { schema, original: values.clone(), values }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Returns the change to apply now, if the value is valid and new.
    pub fn set(&mut self, key: &str, value: &Value) -> Option<ChangeSet> {
        let v = self.schema.iter().find(|i| i.key == key)?.accept(value)?;
        if self.values.get(key) == Some(&v) {
            return None;
        }
        self.values.insert(key.into(), v.clone());
        Some(ChangeSet::from([(key.to_string(), v)]))
    }

    fn move_to(&mut self, next: BTreeMap<String, Value>) -> ChangeSet {
        let changes = next.iter().filter(|(k, v)| self.values.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), v.clone())).collect();
        self.values = next;
        changes
    }

    pub fn reset(&mut self) -> ChangeSet {
        let defaults = self.schema.iter().map(|i| (i.key.clone(), i.default.clone())).collect();
        self.move_to(defaults)
    }

    /// Returns what to apply to get back to the values the dialog opened on.
    pub fn cancel(&mut self) -> ChangeSet {
        self.move_to(self.original.clone())
    }

    /// What OK keeps.
    pub fn changes(&self) -> ChangeSet {
        self.values.iter().filter(|(k, v)| self.original.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn values(&self) -> &BTreeMap<String, Value> {
        &self.values
    }
}
