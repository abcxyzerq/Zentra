//! Ported from desktop-algo-sweep-inputs.test.ts, desktop-algo-backtest-runner.test.ts, the
//! worker parts of desktop-backtest-redesign.test.ts and desktop-backtest-power.test.ts.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use zentra_algo::backtest::{BacktestOptions, run_backtest, run_backtest_figures};
use zentra_algo::pool::*;
use zentra_algo::properties::strategy_props;
use zentra_algo::report::backtest_report;
use zentra_algo::run_backtest::fallback_spec;
use zentra_algo::script::*;
use zentra_algo::sweep::*;
use zentra_core::Ohlcv;
use zentra_journal::time::utc;

#[test]
fn lists_the_values_of_a_range() {
    let v = |from, to, step, int| range_values(SweepRange { from, to, step }, int);
    assert_eq!(v(5.0, 20.0, 5.0, true), [5.0, 10.0, 15.0, 20.0]);
    assert_eq!(v(20.0, 5.0, 5.0, true), [5.0, 10.0, 15.0, 20.0]);
    assert_eq!(v(0.1, 0.3, 0.1, false), [0.1, 0.2, 0.3]);
    assert_eq!(v(1.0, 2.0, 0.4, true), [1.0, 2.0]);
    assert_eq!(v(1.0, 1.6, 0.4, true), [1.0]);
    assert!(v(1.0, 2.0, 0.0, true).is_empty());
    assert!(v(f64::NAN, 2.0, 1.0, true).is_empty());
}

fn inputs(v: Value) -> Inputs {
    v.as_object().cloned().unwrap()
}

#[test]
fn makes_every_combination() {
    let swept = [("fast", vec![json!(5), json!(10)]), ("slow", vec![json!(20), json!(30), json!(40)])];
    let combos = combinations(&inputs(json!({"fast": 9, "slow": 21, "src": "close"})), &swept);
    assert_eq!((run_count(&[2, 3]), combos.len()), (6, 6));
    assert_eq!(Value::Object(combos[0].clone()), json!({"fast": 5, "slow": 20, "src": "close"}));
    assert_eq!(Value::Object(combos[5].clone()), json!({"fast": 10, "slow": 40, "src": "close"}));
    assert_eq!(combinations(&inputs(json!({"a": 1})), &[]), [inputs(json!({"a": 1}))]);
}

#[test]
fn decodes_large_sweeps_by_index() {
    let axes = [
        SweepAxis::range("a", 1.0, 100.0, 1.0, true),
        SweepAxis::range("b", 1.0, 100.0, 1.0, true),
        SweepAxis::choices("stop", vec![json!("Sweep extreme"), json!("FVG edge")]),
    ];
    assert_eq!(axis_length(&axes[0]), 100.0);
    assert_eq!(axis_value_at(&axes[0], 99), json!(100));
    assert_eq!(sweep_count(&axes), 20_000.0);
    let base = inputs(json!({"fixed": 7}));
    for (i, a, b, stop) in [(0, 1, 1, "Sweep extreme"), (1, 1, 1, "FVG edge"), (2, 1, 2, "Sweep extreme"), (19_999, 100, 100, "FVG edge")] {
        assert_eq!(Value::Object(combination_at(&base, &axes, i)), json!({"fixed": 7, "a": a, "b": b, "stop": stop}));
    }
}

fn fig(net: f64, pf: Option<f64>, win: Option<f64>, dd: f64, trades: u32) -> RunFigures {
    RunFigures { net, profit_factor: pf, win_rate: win, max_drawdown: dd, trades, split: None }
}

#[test]
fn ranks_by_the_figure_asked_for() {
    let runs = [
        ("a", fig(100.0, Some(1.5), Some(0.5), 80.0, 10)),
        ("b", fig(300.0, Some(1.2), Some(0.4), 200.0, 30)),
        ("c", fig(50.0, None, Some(1.0), 10.0, 2)),
        ("d", fig(0.0, None, None, 0.0, 0)),
    ];
    let ids = |by| rank_runs(&runs, |r| &r.1, by).iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(ids(RankBy::Net), ["b", "a", "c", "d"]);
    assert_eq!(ids(RankBy::ProfitFactor), ["c", "a", "b", "d"]);
    assert_eq!(ids(RankBy::WinRate), ["c", "a", "b", "d"]);
    assert_eq!(ids(RankBy::Drawdown), ["d", "c", "a", "b"]);
}

#[test]
fn tells_choices_from_numbers() {
    let spec = |kind, defval: Value, options: Option<&[&str]>| InputSpec { options: options.map(|o| o.iter().map(|s| s.to_string()).collect()), ..InputSpec::new("k", "K", kind, defval) };
    let stop = spec(InputType::String, json!("Sweep extreme"), Some(&["Sweep extreme", "FVG edge"]));
    let flag = spec(InputType::Bool, json!(true), None);
    assert!(sweepable(&stop) && is_choice_sweepable(&stop) && !is_numeric_sweepable(&stop));
    assert_eq!(choice_options(&stop), [json!("Sweep extreme"), json!("FVG edge")]);
    assert_eq!(choice_options(&flag), [json!(true), json!(false)]);
    assert!(sweepable(&flag) && !sweepable(&spec(InputType::String, json!("abc"), None)));
    assert!(is_numeric_sweepable(&spec(InputType::Int, json!(5), None)));
}

#[test]
fn keeps_the_exact_top_k_of_every_ranking() {
    let all: Vec<(u32, RunFigures)> = (0..500u32)
        .map(|i| (i, fig(f64::from(i * 37 % 500), Some(0.5 + f64::from(i * 73 % 500) / 100.0), Some(f64::from(i * 19 % 100) / 100.0), f64::from(i * 97 % 500), 10)))
        .collect();
    let mut top = TopK::new(5);
    for item in &all {
        top.add(item.clone(), &item.1);
    }
    let kept = top.results();
    assert!(kept.len() <= 20);
    for (by, _) in RankBy::ALL {
        let five = |runs: &[(u32, RunFigures)]| rank_runs(runs, |r| &r.1, by).iter().take(5).map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(five(&kept), five(&all));
    }
    let retained: Vec<u32> = retain_top_runs(&all, |r| &r.1, 5).iter().map(|r| r.0).collect();
    assert_eq!(retained, kept.iter().map(|r| r.0).collect::<Vec<_>>());
}

fn ma_cross(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    let (data, ta) = (cx.data, cx.ta);
    cx.strategy("MA cross", Some(true), Some(0.1));
    let fast = cx.input("fast", 5, InputOptions { min: Some(1.0), ..Default::default() })?.as_f64().unwrap_or(0.0);
    let slow = cx.input("slow", 12, InputOptions { min: Some(1.0), ..Default::default() })?.as_f64().unwrap_or(0.0);
    let (fast, slow) = (ta.ema(&data.close, fast)?, ta.ema(&data.close, slow)?);
    let (up, down) = (ta.crossover(&fast, &slow), ta.crossunder(&fast, &slow));
    let signal: Vec<Option<f64>> = (0..data.close.len()).map(|i| if up[i] { Some(1.0) } else if down[i] { Some(-1.0) } else { None }).collect();
    cx.target(&signal, TargetOptions::default())?;
    cx.plot(&fast, "Fast", PlotOptions::default());
    cx.draw_box(0.0, 1.0, 1.2, 1.1, BoxOptions::default())?;
    cx.label(0.0, 1.1, "X", LabelOptions::default())
}

fn compiled(script: impl Fn(&mut ScriptRun) -> Result<(), ScriptError> + Send + Sync + Clone + 'static) -> Compile {
    Arc::new(move || Ok(Box::new(script.clone()) as Box<dyn Script>))
}

fn make_bars(n: i64) -> Vec<Ohlcv> {
    let start = 1_767_225_600_000; // 2026-01-01
    let mut p = 1.1;
    (0..n)
        .map(|i| {
            p += (i as f64 / 8.0).sin() * 0.002 + (i as f64 / 3.0).cos() * 0.0008;
            Ohlcv { time_ms: start + i * H, open: p, high: p + 0.002, low: p - 0.002, close: p + 0.0005, volume: 10.0 }
        })
        .collect()
}

/// A request over `bars` from bar `from` on.
fn request(compile: Compile, bars: Vec<Ohlcv>, from: usize) -> SweepRequest {
    let spec = fallback_spec("EURUSD", &bars);
    let start = Some(bars[from].time_ms);
    let data = Arc::new(PreparedBars::new(bars, &ComparisonBars::new()));
    SweepRequest { name: "MA cross".into(), start, curve_points: 50, ..SweepRequest::new(compile, data, spec) }
}

fn sweep(pool: &mut BacktestPool, req: SweepRequest) -> Result<SweepResult, SweepError> {
    pool.sweep(req, &AtomicBool::new(false), &mut |_, _, _, _| {})
}

#[test]
fn figures_match_the_report() {
    let bars = make_bars(400);
    let spec = fallback_spec("EURUSD", &bars);
    let props = strategy_props(&inputs(json!({"initial_capital": 10000, "commission": 3, "slippage": 2})), 0.1);
    let start = bars[50].time_ms;
    let out = run(&ma_cross, &bars, &[]).unwrap();
    let target = out.target.unwrap();
    let opts = BacktestOptions { spec, props: Some(props.clone()), start: Some(start), split: None };
    let report = backtest_report(&run_backtest(&bars, &target, &opts), props.capital, "EURUSD", None, utc);
    let figs = run_backtest_figures(&bars, &target, &opts);
    assert!(figs.trades > 0);
    assert_eq!(figs.trades as usize, report.stats.trades);
    close(figs.net, report.stats.net, 1e-9);
    assert_eq!(figs.win_rate, report.stats.win_rate);
    assert_eq!(figs.profit_factor, report.stats.profit_factor);
    close(figs.max_drawdown, report.max_drawdown, 1e-9);
}

#[test]
fn chooses_the_thread_count() {
    for (total, bars, cores, want) in [(4, 5_000, 16, 1), (200, 10_000, 24, 6), (200, 10_000, 16, 4), (200, 10_000, 4, 1), (200, 100_000, 16, 2), (200, 200_000, 16, 1)] {
        assert_eq!(choose_worker_count(total, bars, cores), want, "{total} {bars} {cores}");
    }
}

#[test]
fn sweeps_explicit_combinations_and_looks_up_another() {
    let compile = compiled(ma_cross);
    assert_eq!(script_schema((compile)().unwrap().as_ref()).iter().map(|i| i.key.clone()).collect::<Vec<_>>(), ["fast", "slow"]);
    let combos: Vec<Inputs> = [(4, 10), (5, 12), (6, 16), (8, 20)].iter().map(|(f, s)| inputs(json!({"fast": f, "slow": s}))).collect();
    let req = SweepRequest { combos: Some(combos.clone()), ..request(compile, make_bars(300), 40) };
    let mut progress = Vec::new();
    let result = BacktestPool::new(4).sweep(req.clone(), &AtomicBool::new(false), &mut |done, total, _, _| progress.push((done, total))).unwrap();
    assert_eq!(progress.last(), Some(&(4, 4)));
    assert_eq!(result.runs.len(), 4);
    let (_, detail) = result.detail.unwrap();
    assert!(detail.report.equity.len() <= 51);
    let (_, figures) = run_detail(&SweepRequest { base: combos[2].clone(), ..req }).unwrap();
    close(figures.net, result.runs[2].figures.net, 1e-9);
}

fn axes(fast: (f64, f64), slow: (f64, f64)) -> Vec<SweepAxis> {
    vec![SweepAxis::range("fast", fast.0, fast.1, 1.0, true), SweepAxis::range("slow", slow.0, slow.1, 2.0, true)]
}

#[test]
fn gives_the_same_result_for_any_thread_count() {
    let req = SweepRequest { axes: axes((3.0, 8.0), (10.0, 18.0)), top_k: 5, ..request(compiled(ma_cross), make_bars(250), 40) };
    let mut one = BacktestPool::new(4);
    let mut three = BacktestPool::new(12);
    let single = sweep(&mut one, req.clone()).unwrap();
    let split = sweep(&mut three, req.clone()).unwrap();
    assert_eq!((one.threads(), three.threads()), (1, 3));
    assert_eq!((single.total_tested, split.total_tested), (30, 30));
    for (by, _) in RankBy::ALL {
        let top = |r: &SweepResult| rank_runs(&r.runs, |r| &r.figures, by).into_iter().take(5).collect::<Vec<_>>();
        assert_eq!(top(&single), top(&split));
    }
    assert_eq!(single.runs, split.runs);
    // The pool stays alive for the next sweep.
    assert_eq!(sweep(&mut three, req).unwrap().runs, single.runs);
    assert_eq!(three.threads(), 3);
}

#[test]
fn ranks_on_the_in_sample_part_and_keeps_every_split_figure() {
    let bars = make_bars(300);
    let split = Some(bars[200].time_ms);
    let req = SweepRequest { axes: axes((3.0, 6.0), (10.0, 14.0)), top_k: 3, split, ..request(compiled(ma_cross), bars, 40) };
    let result = sweep(&mut BacktestPool::new(4), req).unwrap();
    let stats = result.split_stats.unwrap();
    assert_eq!(stats.len(), 12 * 4);
    assert!(stats.iter().all(|v| !v.is_nan()));
    for r in &result.runs {
        let o = r.index as usize * 4;
        let s = r.figures.split.as_ref().unwrap();
        close(stats[o], s.is.net, 1e-8);
        assert_eq!(stats[o + 1], f64::from(s.is.trades));
        close(stats[o + 2], s.oos.net, 1e-8);
    }
    let best = (0..12).map(|i| stats[i * 4]).fold(f64::NEG_INFINITY, f64::max);
    let detail = result.detail.unwrap().0;
    close(result.runs.iter().find(|r| r.index == detail).unwrap().figures.split.as_ref().unwrap().is.net, best, 1e-8);
}

#[test]
fn streams_every_outcome_and_curve() {
    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        cx.strategy("LiveSweep", None, Some(1.0));
        let k = cx.input("k", 1, InputOptions::default())?.as_i64().unwrap_or(1) as usize;
        let signal: Vec<Option<f64>> = (0..cx.data.close.len()).map(|i| Some(if i % (k + 1) == 0 { 1.0 } else { -1.0 })).collect();
        cx.target(&signal, TargetOptions::default())
    };
    let bars: Vec<Ohlcv> = (0..12).map(|i| {
        let c = 100.0 + (i % 4) as f64 * 3.0;
        bar(i * DAY, c, c + 2.0, c - 2.0, c)
    }).collect();
    let req = SweepRequest { combos: Some((1..5).map(|k| inputs(json!({"k": k}))).collect()), spec: spec("BTCUSD", 2, 1.0, 1.0), curve_points: 60, ..request(compiled(script), bars, 0) };
    let (mut outcomes, mut curves) = (0, 0);
    BacktestPool::new(4)
        .sweep(req, &AtomicBool::new(false), &mut |_, _, _, batch| {
            outcomes += batch.outcomes.len();
            curves += batch.curves.len();
        })
        .unwrap();
    assert_eq!((outcomes, curves), (4, 4));
}

#[test]
fn reports_a_script_that_is_not_a_strategy_and_script_errors() {
    let plot_only = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        cx.indicator("Only plot", None, None);
        Ok(())
    };
    let req = SweepRequest { name: "Only plot".into(), ..request(compiled(plot_only), make_bars(30), 0) };
    let err = sweep(&mut BacktestPool::new(4), req).unwrap_err();
    assert_eq!(err.to_string(), "Only plot is not a strategy: it never calls target().");
    let fails = |_: &mut ScriptRun| -> Result<(), ScriptError> { Err("bad".into()) };
    assert_eq!(sweep(&mut BacktestPool::new(4), request(compiled(fails), make_bars(30), 0)).unwrap_err().to_string(), "bad");
    let panics = |_: &mut ScriptRun| -> Result<(), ScriptError> { panic!("engine bug") };
    let mut pool = BacktestPool::new(4);
    assert_eq!(sweep(&mut pool, request(compiled(panics), make_bars(30), 0)).unwrap_err().to_string(), "Backtest worker crashed.");
    // The thread survives a panicking script.
    assert!(sweep(&mut pool, request(compiled(ma_cross), make_bars(30), 0)).is_ok());
    let huge = SweepRequest { axes: vec![SweepAxis::range("fast", 0.0, 1e18, 1.0, true)], ..request(compiled(ma_cross), make_bars(30), 0) };
    assert_eq!(sweep(&mut pool, huge).unwrap_err().to_string(), "Sweep range produces too many combinations.");
}

#[test]
fn cancels_within_100_ms() {
    let slow = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        std::thread::sleep(Duration::from_millis(5));
        ma_cross(cx)
    };
    // Endless in practice: a billion combinations, never built in memory.
    let req = SweepRequest { axes: axes((1.0, 100_000.0), (1.0, 20_000.0)), ..request(compiled(slow), make_bars(50), 0) };
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let at = Arc::new(Mutex::new(Instant::now()));
    let stamp = at.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        *stamp.lock().unwrap() = Instant::now();
        flag.store(true, Ordering::Relaxed);
    });
    let result = BacktestPool::new(8).sweep(req, &cancel, &mut |_, _, _, _| {});
    let took = at.lock().unwrap().elapsed();
    canceller.join().unwrap();
    assert_eq!(result.unwrap_err(), SweepError::Cancelled);
    assert!(took < Duration::from_millis(100), "{took:?}");
}

#[test]
fn stops_a_script_that_hangs() {
    let hang = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        std::thread::sleep(Duration::from_millis(500));
        ma_cross(cx)
    };
    let mut pool = BacktestPool::new(4).with_timeout(Duration::from_millis(100));
    let err = sweep(&mut pool, request(compiled(hang), make_bars(30), 0)).unwrap_err();
    assert_eq!(err.to_string(), "The script ran longer than 0.1 s and was stopped. Look for an endless loop.");
    assert_eq!(pool.threads(), 0);
    assert!(sweep(&mut pool, request(compiled(ma_cross), make_bars(30), 0)).is_ok());
}

#[test]
fn holds_efficiency_mode_across_sweeps_and_releases_it_after_the_last() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let mut pool = BacktestPool::new(4).with_power_saving(move |on| seen.lock().unwrap().push(on));
    let req = request(compiled(ma_cross), make_bars(120), 20);
    sweep(&mut pool, req.clone()).unwrap();
    sweep(&mut pool, req).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(*calls.lock().unwrap(), [true, true]);
    std::thread::sleep(Duration::from_millis(1000));
    assert_eq!(*calls.lock().unwrap(), [true, true, false]);
}
