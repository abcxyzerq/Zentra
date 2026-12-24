//! Settings a single tool has. They are kept by name beside the common style fields.

use serde_json::Value;

use super::Ctx;
use crate::geometry::Pt;
use crate::model::DrawingStyle;
use crate::shape::{Color, Dash, Out, Stroke};

impl DrawingStyle {
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.extra.get(key).and_then(Value::as_bool).unwrap_or(default)
    }
    pub fn number(&self, key: &str, default: f64) -> f64 {
        self.extra.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(default)
    }
    pub fn word<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.extra.get(key).and_then(Value::as_str).unwrap_or(default)
    }
}

/// Point size of a named text size.
pub(super) fn step_size(step: &str) -> f64 {
    match step {
        "tiny" => 10.0,
        "small" => 12.0,
        "large" => 18.0,
        "huge" => 28.0,
        _ => 14.0,
    }
}

/// `digits` with a comma between thousands.
pub fn grouped(digits: &str) -> String {
    let start = digits.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let end = digits.find('.').unwrap_or(digits.len());
    let mut out = String::with_capacity(digits.len() + 4);
    for (i, ch) in digits.char_indices() {
        if i > start && i < end && (end - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A price as a tag on the chart writes it: fewer decimals the larger it is.
pub fn price_tag(price: f64) -> String {
    let places = match price.abs() {
        a if a >= 100.0 => 0,
        a if a >= 1.0 => 2,
        a if a >= 0.01 => 4,
        _ => 6,
    };
    grouped(&format!("{price:.places$}"))
}

impl Ctx<'_, '_> {
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.d.style.flag(key, default)
    }
    pub fn number(&self, key: &str, default: f64) -> f64 {
        self.d.style.number(key, default)
    }
    pub fn word<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.d.style.word(key, default)
    }
    /// The colour under `key`, else `fallback`.
    pub fn paint(&self, key: &str, fallback: Color) -> Color {
        self.d.style.extra.get(key).and_then(Value::as_str).and_then(Color::hex).unwrap_or(fallback)
    }
    /// A zone's colour with its own alpha; one saved without takes `fillOpacity`, else `fallback`'s.
    pub fn zone(&self, value: &Option<String>, fallback: &str) -> Color {
        let base = Color::hex(fallback).unwrap_or(crate::shape::WHITE);
        match value.as_deref().map(|v| (v.trim_start_matches('#').len(), Color::hex(v))) {
            Some((8, Some(c))) => c,
            Some((_, Some(c))) => c.alpha(self.d.style.fill_opacity.unwrap_or(f64::from(base.3) / 255.0)),
            _ => base,
        }
    }
    /// The picked fill, if there is one.
    pub fn filled(&self) -> Option<Color> {
        let c = self.d.style.fill_color.as_deref().and_then(Color::hex)?;
        Some(match self.d.style.fill_opacity {
            Some(a) if c.3 == 255 => c.alpha(a),
            _ => c,
        })
    }
    pub fn dash_of(&self, key: &str, default: Dash) -> Dash {
        match self.d.style.extra.get(key).and_then(Value::as_str) {
            Some("solid") => Dash::Solid,
            Some("dashed") => Dash::Dashed,
            Some("dotted") => Dash::Dotted,
            _ => default,
        }
    }
    /// A line whose colour and dash are under the two keys.
    pub fn line_of(&self, color: &str, dash: &str, fallback: Stroke) -> Stroke {
        Stroke { color: self.paint(color, fallback.color), dash: self.dash_of(dash, fallback.dash), ..fallback }
    }
}

pub(super) fn quad(o: &mut Out, l: f64, t: f64, r: f64, b: f64, color: Color, hit: bool) {
    use crate::geometry::pt;
    let corners: [Pt; 4] = [pt(l, t), pt(r, t), pt(r, b), pt(l, b)];
    o.fill(&corners, color, hit);
}
