#![forbid(unsafe_code)]

//! Headless drawing tools: model, projection, shape commands, manager and input controller.

pub mod controller;
pub mod geometry;
pub mod manager;
pub mod model;
pub mod project;
pub mod shape;
pub mod tools;

pub use controller::{BODY_TOLERANCE, Controller, Cursor, Input, Key, Mode, Mods, Response};
pub use geometry::{Magnet, Pt, Rect};
pub use manager::{Manager, Settings};
pub use model::{Anchor, Document, Drawing, DrawingStyle, Level};
pub use project::{Chart, PaneRect, View};
pub use shape::{Align, Cmd, Color, Dash, Kind};
pub use tools::{Cache, DETECT, Group, Interaction, LEVELS, Mark, TOOLS, Tool, default_style, picks, tool};

type Catalog = fn(&str) -> Option<&'static str>;

static CATALOG: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();

/// The app's translations for the texts drawn here; the first call wins.
pub fn set_catalog(catalog: Catalog) {
    let _ = CATALOG.set(catalog);
}

type TimeText = fn(i64, &str, bool) -> String;

static TIME_TEXT: std::sync::OnceLock<TimeText> = std::sync::OnceLock::new();

/// How the chart writes a moment: time, zone, and whether the hour belongs. The first call wins.
pub fn set_time_text(text: TimeText) {
    let _ = TIME_TEXT.set(text);
}

pub(crate) fn time_text(time_ms: i64, zone: &str, hours: bool) -> String {
    TIME_TEXT.get().map_or_else(|| time_ms.to_string(), |f| f(time_ms, zone, hours))
}

/// Message catalog hook: the text of a stable id, else its English.
pub fn msg(id: &'static str, default_en: &'static str) -> &'static str {
    CATALOG.get().and_then(|c| c(id)).unwrap_or(default_en)
}
