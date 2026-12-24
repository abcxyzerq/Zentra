//! The example strategies of desktop/docs/examples, written as Rust closures behind the script
//! trait. Same rules and numbers as the scripts.

pub mod hvn;
pub mod ny_open;
pub mod sweep_fvg_ifvg;
pub mod sweep_ifvg_fvg;

use zentra_algo::script::*;

pub const UP: &str = "#089981";
pub const DOWN: &str = "#f23645";
pub const CLEAR: &str = "rgba(0, 0, 0, 0)";

pub fn number(cx: &mut ScriptRun, key: &str, defval: impl Into<serde_json::Value>) -> Result<f64, ScriptError> {
    cx.input_number(key, defval)
}

pub fn text(cx: &mut ScriptRun, key: &str, defval: &str, options: &[&str]) -> Result<String, ScriptError> {
    let value = cx.input(key, defval, InputOptions { options: Some(options.iter().map(|s| s.to_string()).collect()), ..Default::default() })?;
    Ok(value.as_str().unwrap_or(defval).to_string())
}

pub fn paint(color: &str, border: &str, text: &str) -> BoxOptions {
    let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
    BoxOptions { color: some(color), border: some(border), text: some(text), text_color: some(text).and(some(border)) }
}

pub fn tag(up: bool, color: &str) -> LabelOptions {
    LabelOptions { style: Some(if up { "up" } else { "down" }.into()), color: Some(color.into()), text_color: Some("#ffffff".into()), size: None }
}

/// Prices seen from one direction: for shorts every price is negated.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub dir: f64,
    pub data: &'a PreparedBars,
}

impl View<'_> {
    pub fn lo(&self, i: usize) -> f64 {
        if self.dir > 0.0 { self.data.low[i] } else { -self.data.high[i] }
    }
    pub fn hi(&self, i: usize) -> f64 {
        if self.dir > 0.0 { self.data.high[i] } else { -self.data.low[i] }
    }
    pub fn op(&self, i: usize) -> f64 {
        self.dir * self.data.open[i]
    }
    pub fn cl(&self, i: usize) -> f64 {
        self.dir * self.data.close[i]
    }
    pub fn real(&self, v: f64) -> f64 {
        self.dir * v
    }
}
