#![allow(dead_code)]

use zentra_algo::script::*;
use zentra_algo::ta::Series;
use zentra_core::Ohlcv;
use zentra_trading::paper::PaperSpec;

pub const H: i64 = 3_600_000;
pub const DAY: i64 = 86_400_000;
pub const M: i64 = 60_000;

pub fn spec(symbol: &str, digits: u32, tick: f64, value: f64) -> PaperSpec {
    PaperSpec {
        symbol: symbol.into(),
        digits,
        tick_size: tick,
        tick_value_profit: value,
        tick_value_loss: value,
        volume_min: 0.01,
        volume_max: 100.0,
        volume_step: 0.01,
        currency_profit: "USD".into(),
        spread: 0.0,
    }
}

pub fn eurusd() -> PaperSpec {
    spec("EURUSD", 5, 0.00001, 1.0)
}

pub fn bar(time_ms: i64, open: f64, high: f64, low: f64, close: f64) -> Ohlcv {
    Ohlcv { time_ms, open, high, low, close, volume: 1.0 }
}

pub fn flat(time_ms: i64, price: f64) -> Ohlcv {
    bar(time_ms, price, price, price, price)
}

pub fn some(values: &[f64]) -> Series {
    values.iter().map(|&v| Some(v)).collect()
}

/// NaN stands for a gap.
pub fn opt(values: &[f64]) -> Series {
    values.iter().map(|&v| (!v.is_nan()).then_some(v)).collect()
}

pub fn run(script: &dyn Script, bars: &[Ohlcv], inputs: &[(&str, serde_json::Value)]) -> Result<ScriptResult, ScriptError> {
    let inputs: Inputs = inputs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    run_prepared(script, &PreparedBars::new(bars.to_vec(), &ComparisonBars::new()), &inputs, RunOptions::default())
}

pub fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} != {b}");
}
