//! Logic of the Zentra workspace: grids, tabs, sync, the saved document, layout presets,
//! shortcuts, settings, the quick wheel and replay planning. No UI, no timers, no files: the
//! caller passes the time in and reads and writes the text.
#![forbid(unsafe_code)]

pub mod app;
pub mod drawings;
pub mod grid;
pub mod platform;
pub mod presets;
pub mod replay;
pub mod settings;
pub mod shortcuts;
pub mod time;
pub mod wheel;
pub mod window_sync;
pub mod workspace;

use serde_json::{Map, Value};

/// The string entries of a JSON array, without repeats.
pub(crate) fn strings(v: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    }
    out
}

pub(crate) fn object(v: Option<&Value>) -> Map<String, Value> {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

pub(crate) fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}
