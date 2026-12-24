#![allow(dead_code)]

use serde_json::Value;
use zentra_algo::script::{ComparisonBars, Inputs, PreparedBars, RunOptions, ScriptError, ScriptResult, run_prepared};
use zentra_core::Ohlcv;
use zentra_script::JsScript;

pub fn bar(time_ms: i64, open: f64, high: f64, low: f64, close: f64, volume: f64) -> Ohlcv {
    Ohlcv { time_ms, open, high, low, close, volume }
}

/// Minute bars around the given closes, two wide.
pub fn closes(closes: &[f64]) -> Vec<Ohlcv> {
    closes.iter().enumerate().map(|(i, &c)| bar(i as i64 * 60_000, c, c + 1.0, c - 1.0, c, 10.0)).collect()
}

pub fn inputs(v: Value) -> Inputs {
    v.as_object().cloned().unwrap()
}

pub fn run_with(source: &str, bars: Vec<Ohlcv>, over: Value, comparisons: &ComparisonBars, opts: RunOptions) -> Result<ScriptResult, ScriptError> {
    let script = JsScript::compile(source)?;
    run_prepared(&script, &PreparedBars::new(bars, comparisons), &inputs(over), opts)
}

pub fn run(source: &str, bars: Vec<Ohlcv>, over: Value) -> Result<ScriptResult, ScriptError> {
    run_with(source, bars, over, &ComparisonBars::new(), RunOptions::default())
}
