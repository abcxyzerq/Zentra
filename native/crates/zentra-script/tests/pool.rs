//! The example strategies as JavaScript through `zentra-algo`'s backtester and sweep pool, against
//! the same strategies written in Rust that `zentra-algo` tests with the reference's numbers.

// The strategies are `zentra-algo`'s test files, which allow the first lint themselves.
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::type_complexity)]

mod common;
#[path = "../../zentra-algo/tests/strategies/mod.rs"]
mod strategies;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::*;
use serde_json::json;
use zentra_algo::pool::{BacktestPool, SweepError, SweepRequest, SweepResult, run_detail};
use zentra_algo::properties::strategy_prop_schema;
use zentra_algo::script::{Compile, PreparedBars, RunOptions, Script, ScriptError, ScriptRun, run_prepared};
use zentra_algo::sweep::SweepAxis;
use zentra_core::Ohlcv;
use zentra_script::{JsScript, compiler};
use zentra_trading::paper::PaperSpec;

use strategies::{hvn, ny_open, sweep_fvg_ifvg, sweep_ifvg_fvg};

/// A seeded random walk of 15-minute bars.
fn walk(n: i64) -> Arc<PreparedBars> {
    let mut seed = 7u64;
    let mut random = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut price = 100.0;
    let bars: Vec<Ohlcv> = (0..n)
        .map(|i| {
            let open = price;
            price += random() - 0.5;
            bar(1_704_672_000_000 + i * 900_000, open, open.max(price) + random() * 0.3, open.min(price) - random() * 0.3, price, 1.0 + (random() * 100.0).floor())
        })
        .collect();
    Arc::new(PreparedBars::new(bars, &Default::default()))
}

fn spec() -> PaperSpec {
    PaperSpec { symbol: "X".into(), digits: 2, tick_size: 0.01, tick_value_profit: 1.0, tick_value_loss: 1.0, volume_min: 0.01, volume_max: 100.0, volume_step: 0.01, currency_profit: "USD".into(), spread: 0.0 }
}

fn rust(f: fn(&mut ScriptRun) -> Result<(), ScriptError>) -> Compile {
    Arc::new(move || Ok(Box::new(f) as Box<dyn Script>))
}

fn sweep(pool: &mut BacktestPool, compile: Compile, axes: Vec<SweepAxis>) -> Result<SweepResult, SweepError> {
    let mut req = SweepRequest::new(compile, walk(3000), spec());
    req.axes = axes;
    pool.sweep(req, &AtomicBool::new(false), &mut |_, _, _, _| {})
}

#[test]
fn every_example_sweeps_the_same_in_javascript_as_in_rust() {
    let pivot = || vec![SweepAxis::range("pivot", 2.0, 9.0, 1.0, true), SweepAxis::range("rr", 1.0, 3.0, 1.0, false)];
    let examples: [(&str, fn(&mut ScriptRun) -> Result<(), ScriptError>, Vec<SweepAxis>); 4] = [
        (include_str!("../../../../desktop/docs/examples/hvn-absorption.js"), hvn::strategy, vec![SweepAxis::range("lookback", 40.0, 160.0, 20.0, true), SweepAxis::range("span", 1.0, 2.0, 1.0, true)]),
        (include_str!("../../../../desktop/docs/examples/ny-open-breakout.js"), ny_open::strategy, vec![SweepAxis::range("trendLen", 0.0, 8.0, 2.0, true), SweepAxis::range("stopFrac", 0.25, 1.0, 0.25, false)]),
        (include_str!("../../../../desktop/docs/examples/sweep-fvg-ifvg-retest.js"), sweep_fvg_ifvg::strategy, pivot()),
        (include_str!("../../../../desktop/docs/examples/sweep-ifvg-fvg.js"), sweep_ifvg_fvg::strategy, pivot()),
    ];
    let mut pool = BacktestPool::new(16);
    for (i, (source, closure, axes)) in examples.into_iter().enumerate() {
        let js = sweep(&mut pool, compiler(source), axes.clone()).unwrap();
        let native = sweep(&mut pool, rust(closure), axes).unwrap();
        assert_eq!(js.total_tested, native.total_tested, "example {i}");
        assert!(js.runs.iter().any(|r| r.figures.trades > 0), "example {i} never trades");
        assert_eq!(js.runs.len(), native.runs.len(), "example {i}");
        for (a, b) in js.runs.iter().zip(&native.runs) {
            assert_eq!((a.index, &a.inputs, a.figures.trades), (b.index, &b.inputs, b.figures.trades), "example {i}");
            assert!((a.figures.net - b.figures.net).abs() < 1e-6, "example {i}: {} != {}", a.figures.net, b.figures.net);
        }
    }
}

// The Properties tab case of `desktop-strategy-props`.
#[test]
fn a_strategy_gets_a_properties_tab_and_backtests_with_its_values() {
    let flat = Arc::new(PreparedBars::new(closes(&[1.0, 2.0, 3.0, 4.0, 5.0]), &Default::default()));
    let declared = |source: &str| run_prepared(&JsScript::compile(source).unwrap(), &PreparedBars::default(), &Default::default(), RunOptions { tolerant: true, headless: false }).unwrap().strategy;
    assert_eq!(declared("indicator('I'); plot(close);"), None);
    let source = "strategy('S', { volume: 0.3 }); target(close.map((_, i) => (i < 3 ? 1 : 0)));";
    let volume = declared(source).unwrap();
    assert_eq!(strategy_prop_schema(volume).iter().find(|p| p.key == "order_size").unwrap().defval, json!(0.3));
    for capital in [2000.0, 3000.0] {
        let mut req = SweepRequest::new(compiler(source), flat.clone(), spec());
        req.prop_values = inputs(json!({ "initial_capital": capital }));
        let (detail, _) = run_detail(&req).unwrap();
        let report = detail.report;
        assert!(report.stats.net != 0.0 && (report.net_pct * capital - report.stats.net).abs() < 1e-9);
    }
}

/// Reports when a run has come back from the engine.
struct Counted(JsScript, Arc<AtomicUsize>);

impl Script for Counted {
    fn run(&self, cx: &mut ScriptRun) -> Result<(), ScriptError> {
        let out = self.0.run(cx);
        self.1.fetch_add(1, Ordering::SeqCst);
        out
    }
}

/// A script that loops for ever once it has bars.
const FOREVER: &str = "strategy('S'); if (close.length) for (;;) {} target(close);";

fn forever(returned: Arc<AtomicUsize>) -> Compile {
    Arc::new(move || Ok(Box::new(Counted(JsScript::compile(FOREVER)?, returned.clone())) as Box<dyn Script>))
}

fn wait_for(returned: &AtomicUsize) {
    let from = Instant::now();
    while returned.load(Ordering::SeqCst) == 0 {
        assert!(from.elapsed() < Duration::from_secs(9), "the script still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn cancelling_a_sweep_of_a_looping_script_returns_and_the_loop_ends() {
    let returned = Arc::new(AtomicUsize::new(0));
    let mut pool = BacktestPool::new(4);
    let cancel = AtomicBool::new(false);
    let req = SweepRequest { combos: Some(vec![Default::default()]), ..SweepRequest::new(forever(returned.clone()), walk(100), spec()) };
    let (waited, out) = std::thread::scope(|s| {
        let at = s.spawn(|| {
            std::thread::sleep(Duration::from_millis(500));
            cancel.store(true, Ordering::SeqCst);
            Instant::now()
        });
        let out = pool.sweep(req, &cancel, &mut |_, _, _, _| {});
        (at.join().unwrap().elapsed(), out)
    });
    assert_eq!(out.unwrap_err(), SweepError::Cancelled);
    assert!(waited < Duration::from_millis(100), "{waited:?}");
    wait_for(&returned);
    // The same pool works afterwards.
    assert!(sweep(&mut pool, compiler("strategy('S'); target(close.map(() => 1));"), Vec::new()).is_ok());
}

#[test]
fn the_time_limit_stops_a_looping_script_in_a_sweep() {
    for timeout in [Duration::from_millis(300), Duration::from_secs(10)] {
        let returned = Arc::new(AtomicUsize::new(0));
        let mut pool = BacktestPool::new(4).with_timeout(timeout);
        let err = sweep(&mut pool, forever(returned.clone()), Vec::new()).unwrap_err().to_string();
        // Whichever limit is first: the pool's, or the engine's own 5 s.
        let limit = if timeout.as_secs() < 5 { "0.3 s" } else { "5 s" };
        assert!(err.contains(&format!("longer than {limit}")), "{err}");
        wait_for(&returned);
    }
}
