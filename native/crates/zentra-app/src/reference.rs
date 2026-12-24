//! `--demo-reference`: the made-up data of the reference pictures, clock included. It is built
//! into the program; nothing is read, written or connected.

use std::sync::OnceLock;

use serde_json::{Value, json};
use zentra_core::Ohlcv;

static FIXTURE: OnceLock<Value> = OnceLock::new();
static CUSTOM: OnceLock<()> = OnceLock::new();

/// Another fixture in place of the built-in one, for `--demo-old`. Call before the first read.
pub fn use_file(path: &std::path::Path) {
    if let Some(v) = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        let _ = CUSTOM.set(());
        let _ = FIXTURE.set(v);
    }
}

/// Whether `--demo-old` gave its own data.
pub fn is_custom() -> bool {
    CUSTOM.get().is_some()
}

pub fn fixture() -> &'static Value {
    FIXTURE.get_or_init(|| serde_json::from_str(include_str!("../../../../reference/ui/fixture.json")).unwrap_or(Value::Null))
}

/// The fixture's time.
pub fn now() -> i64 {
    fixture()["now"].as_i64().unwrap_or(0)
}

pub fn bars(symbol: &str, timeframe: &str) -> Vec<Ohlcv> {
    if let Some(found) = fixture()["bars"].get(format!("{} {timeframe}", symbol.trim_start_matches("mt5:"))) {
        return rows(found);
    }
    let key = format!("{symbol} {}", zentra_core::format_timeframe_label(timeframe).to_uppercase());
    let key = match timeframe {
        "60" => format!("{symbol} H1"),
        "240" => format!("{symbol} H4"),
        "D" => format!("{symbol} D1"),
        "5" => format!("{symbol} M5"),
        "15" => format!("{symbol} M15"),
        _ => key,
    };
    rows(&fixture()["bars"][key.as_str()])
}

/// The longer series behind the backtest pictures; other markets fall back to [`bars`].
pub fn backtest_bars(symbol: &str, timeframe: &str) -> Vec<Ohlcv> {
    static TOOLS: OnceLock<Value> = OnceLock::new();
    let tools = TOOLS.get_or_init(|| serde_json::from_str(include_str!("../../../../reference/ui/tools-fixture.json")).unwrap_or(Value::Null));
    match rows(&tools["bars"][format!("{symbol} {timeframe}")]) {
        found if found.is_empty() => bars(symbol, timeframe),
        found => found,
    }
}

fn rows(v: &Value) -> Vec<Ohlcv> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let n = |i: usize| r[i].as_f64().unwrap_or(0.0);
            Ohlcv { time_ms: r[0].as_i64().unwrap_or(0), open: n(1), high: n(2), low: n(3), close: n(4), volume: n(5) }
        })
        .collect()
}

/// The `data` of a `snapshot` or `deals` request.
pub fn read(request: &Value) -> Value {
    let f = fixture();
    if request["op"] == "deals" {
        let offset = request["offset"].as_u64().unwrap_or(0) as usize;
        let from = request["from"].as_i64().unwrap_or(0);
        let mut all = f["deals"].as_array().cloned().unwrap_or_default();
        all.retain(|d| d["time"].as_i64().unwrap_or(0) >= from);
        return json!({ "total": all.len(), "deals": all.into_iter().skip(offset).collect::<Vec<_>>() });
    }
    let mut data = f["snapshot"].clone();
    if let Some(spec) = request["symbol"].as_str().and_then(|s| f["spec"].get(s)) {
        data["spec"] = spec.clone();
    }
    data
}
