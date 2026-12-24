//! 50,000 bars through every indicator. Release only:
//! `cargo test --release -p zentra-indicators --test speed -- --nocapture`
mod common;
use common::*;
use serde_json::json;
use std::time::Instant;
use zentra_indicators::*;

/// A walk of `n` bars, `step` ms apart, with swings and gaps.
fn walk(n: usize, step: i64, phase: f64) -> Vec<Ohlcv> {
    let mut price = 100.0;
    (0..n)
        .map(|i| {
            let x = i as f64 + phase;
            let open = price;
            price += (x * 0.37).sin() * 0.8 + (x * 0.051).sin() * 0.5 + (x * 1.9).sin() * 0.4;
            bar(utc(2026, 1, 5, 0, 0) + i as i64 * step, open, open.max(price) + 0.3, open.min(price) - 0.3, price)
        })
        .collect()
}

#[test]
#[cfg_attr(debug_assertions, ignore = "run with --release")]
fn fifty_thousand_bars() {
    let bars = walk(50_000, MIN, 0.0);
    let mut slow = Vec::new();
    for d in catalogue() {
        // Everything that costs is switched on, and timeframe limits are out of the way.
        let inputs = match d.type_id {
            "killzones" => json!({ "show_range": true, "show_midpoints": true }),
            "desktop.session-levels" => json!({ "show_d_open": true, "dhl": true, "ds": true, "whl": true, "mhl": true, "use_h1": true, "use_v1": true }),
            "desktop.cisd" => json!({ "keepLevels": true, "showTable": true }),
            "smt-divergence" => json!({ "cf_corr": "Score", "cf_shortfall": "Score", "cf_fractal": "Score", "symbol2": "US30" }),
            "htf-candles" => json!({ "trace_show": true, "daily_name": true }),
            _ => json!({}),
        };
        let mut c = Chart::new(d.type_id, bars.clone(), "1", inputs);
        c.symbol = "NAS100";
        let source = |r: &Request| {
            let step = zentra_core::timeframe_to_ms(&r.timeframe);
            walk(r.limit, step, if r.symbol == "NAS100" { 0.0 } else { 7.0 })
        };
        // Comparison bars land first; SMT reads them over the same times as the chart.
        let comp = walk(50_000, MIN, 7.0);
        let first = c.update();
        for f in first.fetch {
            let answers = f.requests.iter().map(|r| if r.timeframe == "1" { comp.clone() } else { source(r) }).collect();
            c.supply(f.id, answers);
        }
        let start = Instant::now();
        let out = c.compute();
        let full = start.elapsed().as_secs_f64() * 1000.0;
        for f in out.fetch {
            c.supply(f.id, f.requests.iter().map(|r| if r.timeframe == "1" { comp.clone() } else { source(r) }).collect());
        }
        c.update();
        let last = c.bars.last_mut().unwrap();
        last.high += 1.0;
        last.close += 0.5;
        let start = Instant::now();
        c.update();
        let tick = start.elapsed().as_secs_f64() * 1000.0;
        let mut next = *c.bars.last().unwrap();
        next.time_ms += MIN;
        c.bars.push(next);
        let start = Instant::now();
        c.update();
        let new_bar = start.elapsed().as_secs_f64() * 1000.0;
        println!("{:<32} full {full:7.3} ms   tick {tick:7.3} ms   new bar {new_bar:7.3} ms", d.type_id);
        if full.max(tick).max(new_bar) >= 20.0 {
            slow.push(d.type_id);
        }
    }
    assert!(slow.is_empty(), "over 20 ms: {slow:?}");
}
