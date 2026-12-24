//! Times the engine on an example strategy, and writes the bars it used so that
//! `native/scripts/bench-node.mjs` runs the same data.
//! `cargo run --release -p zentra-script --example bench`, then `node native/scripts/bench-node.mjs <bars file>`.

use std::time::Instant;

use zentra_algo::script::{Inputs, PreparedBars, RunOptions, run_prepared};
use zentra_core::Ohlcv;
use zentra_script::JsScript;

fn main() {
    let source = include_str!("../../../../desktop/docs/examples/sweep-ifvg-fvg.js");
    // A seeded random walk of minute bars.
    let mut seed = 1u64;
    let mut random = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut price = 100.0;
    let bars: Vec<Ohlcv> = (0..50_000)
        .map(|i| {
            let open = price;
            price += random() - 0.5;
            let (high, low) = (open.max(price) + random() * 0.3, open.min(price) - random() * 0.3);
            Ohlcv { time_ms: 1_704_672_000_000 + i * 60_000, open, high, low, close: price, volume: 1.0 + (random() * 100.0).floor() }
        })
        .collect();
    let file = std::env::temp_dir().join("zentra-bench-bars.json");
    let rows: Vec<_> = bars.iter().map(|b| serde_json::json!([b.time_ms, b.open, b.high, b.low, b.close, b.volume])).collect();
    std::fs::write(&file, serde_json::to_string(&rows).expect("bars")).expect("write bars");
    println!("bars written to {}", file.display());

    let data = PreparedBars::new(bars, &Default::default());
    let opts = RunOptions { tolerant: false, headless: true };
    let ms = |from: Instant| from.elapsed().as_secs_f64() * 1000.0;

    let start = Instant::now();
    let script = JsScript::compile(source).expect("compile");
    let mut inputs = Inputs::new();
    run_prepared(&script, &data, &inputs, opts).expect("run");
    println!("first run (new isolate, compile, load bars): {:.1} ms", ms(start));

    for _ in 0..20 {
        run_prepared(&script, &data, &inputs, opts).expect("run");
    }
    let start = Instant::now();
    for _ in 0..50 {
        run_prepared(&script, &data, &inputs, opts).expect("run");
    }
    println!("following runs: {:.2} ms each", ms(start) / 50.0);

    let start = Instant::now();
    let mut entries = 0;
    for i in 0..200u32 {
        inputs.insert("pivot".into(), (2 + i % 20).into());
        inputs.insert("rr".into(), (1 + i / 20).into());
        let out = run_prepared(&script, &data, &inputs, opts).expect("run");
        entries += out.target.map_or(0, |t| t.signal.iter().flatten().filter(|v| **v != 0.0).count());
    }
    println!("sweep of 200: {:.0} ms ({entries} entries)", ms(start));
}
