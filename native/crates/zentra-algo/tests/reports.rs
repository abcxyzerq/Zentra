//! Ported from desktop-backtest-report.test.ts, desktop-backtest-redesign.test.ts (the paper MFE
//! case is in zentra-trading), desktop-algo-run-backtest.test.ts and the live sample of
//! desktop-mc-blend.test.ts.

mod common;

use std::cell::Cell;

use common::*;
use serde_json::json;
use zentra_algo::backtest::*;
use zentra_algo::export::*;
use zentra_algo::live_simulation::*;
use zentra_algo::monte_carlo::*;
use zentra_algo::properties::{StrategyProps, strategy_props};
use zentra_algo::reconcile::Direction;
use zentra_algo::report::*;
use zentra_algo::run_backtest::*;
use zentra_algo::script::*;
use zentra_algo::sweep::{RankBy, RunFigures, Split};
use zentra_algo::sweep_filter::*;
use zentra_core::Ohlcv;
use zentra_journal::time::utc;
use zentra_trading::paper::{PaperStats, days_from_civil};

fn trade(id: u32, side: Direction, open: i64, close: i64, pnl: f64) -> StrategyTrade {
    StrategyTrade { id: id.to_string(), side, qty: 0.1, entry: Fill { time: open * H, price: 1.1 }, exit: Some(Fill { time: close * H, price: 1.11 }), comment: "tp".into(), pnl }
}

fn result(trades: Vec<StrategyTrade>, equity: &[f64]) -> BacktestResult {
    BacktestResult {
        stats: PaperStats { trades: 0, wins: 0, losses: 0, win_rate: None, profit_factor: None, expectancy: None, average_win: None, average_loss: None, net_profit: 0.0, max_drawdown: 0.0, max_drawdown_pct: 0.0 },
        state: StrategyState::default(),
        executions: Vec::new(),
        trades,
        equity: equity.to_vec(),
        equity_time: (0..equity.len() as i64).map(|i| i * H).collect(),
        refused: Vec::new(),
        costs: 0.0,
        trade_meta: Default::default(),
        split: None,
    }
}

fn report(r: &BacktestResult) -> BacktestReport {
    backtest_report(r, 10_000.0, "EURUSD", None, utc)
}

#[test]
fn sums_closed_trades_against_the_balance() {
    let r = report(&result(vec![trade(1, Direction::Long, 0, 1, 100.0), trade(2, Direction::Short, 2, 3, -50.0)], &[10_000.0, 10_100.0, 10_100.0, 10_050.0]));
    assert_eq!((r.stats.trades, r.stats.wins, r.stats.losses, r.stats.net, r.stats.win_rate, r.stats.profit_factor), (2, 1, 1, 50.0, Some(0.5), Some(2.0)));
    close(r.net_pct, 0.005, 1e-12);
    assert_eq!((r.gross_profit, r.gross_loss), (100.0, 50.0));
    let t = &r.trades[0];
    assert_eq!((t.symbol.as_str(), t.net, t.opened_at, t.closed_at), ("EURUSD", 100.0, 0, H));
    assert_eq!(t.direction, zentra_journal::Direction::Long);
    assert_eq!(r.equity.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), [(0.0, 0.0), (H as f64, 100.0), (2.0 * H as f64, 100.0), (3.0 * H as f64, 50.0)]);
    assert_eq!(r.drawdown.iter().map(|p| p.y).collect::<Vec<_>>(), [0.0, 0.0, 0.0, -50.0]);
    assert_eq!(r.max_drawdown, 50.0);
    close(r.max_drawdown_pct, 50.0 / 10_100.0, 1e-12);
    assert_eq!(r.sides.iter().map(|s| (s.key.as_str(), s.trades, s.net)).collect::<Vec<_>>(), [("Long", 1, 100.0), ("Short", 1, -50.0)]);
    assert_eq!(r.returns.iter().filter(|b| b.value > 0).map(|b| b.tone).collect::<Vec<_>>(), [Tone::Loss, Tone::Profit]);
}

#[test]
fn reports_the_deepest_percent_fall_leaves_open_trades_out_and_reads_empty_runs() {
    let r = report(&result(vec![], &[10_000.0, 20_000.0, 15_000.0, 30_000.0, 24_000.0]));
    assert_eq!(r.max_drawdown, 6_000.0);
    close(r.max_drawdown_pct, 0.25, 1e-12);
    let open = StrategyTrade { exit: None, ..trade(3, Direction::Long, 0, 1, 20.0) };
    let r = report(&result(vec![open], &[10_000.0, 10_020.0]));
    assert_eq!(r.stats.trades, 0);
    assert_eq!(r.equity.last().map(|p| (p.x, p.y)), Some((H as f64, 20.0)));
    let r = report(&result(vec![], &[]));
    assert_eq!((r.stats.trades, r.net_pct, r.max_drawdown, r.max_drawdown_pct), (0, 0.0, 0.0, 0.0));
    assert!(r.returns.is_empty() && r.sides.is_empty());
}

#[test]
fn thins_curves_but_keeps_the_exact_drawdown() {
    let equity: Vec<f64> = (0..200).map(|i| if i == 53 { 8_500.0 } else { 10_000.0 + f64::from(i) }).collect();
    let r = backtest_report(&result(vec![], &equity), 10_000.0, "EURUSD", Some(20), utc);
    assert!(r.equity.len() <= 21);
    assert_eq!(r.drawdown.len(), r.equity.len());
    assert_eq!(r.max_drawdown, 10_052.0 - 8_500.0);
    assert_eq!(r.equity.last().unwrap().x, 199.0 * H as f64);
}

/// 2026-11-01.
fn t0() -> i64 {
    days_from_civil(2026, 11, 1) * DAY
}

fn btc() -> zentra_trading::paper::PaperSpec {
    spec("BTCUSD", 2, 1.0, 1.0)
}

fn days(rows: &[[f64; 4]]) -> Vec<Ohlcv> {
    rows.iter().enumerate().map(|(i, r)| bar(t0() + i as i64 * DAY, r[0], r[1], r[2], r[3])).collect()
}

fn btc_run(bars: &[Ohlcv], signal: &[f64]) -> (BacktestResult, BacktestReport) {
    let n = signal.len();
    let target = ScriptTarget { signal: opt(signal), volume: some(&vec![1.0; n]), sl: some(&vec![0.0; n]), tp: some(&vec![0.0; n]), sized: None };
    let bt = run_backtest(bars, &target, &BacktestOptions { props: Some(StrategyProps::default()), ..BacktestOptions::new(btc()) });
    let report = backtest_report(&bt, 10_000.0, "BTCUSD", None, utc);
    (bt, report)
}

#[test]
fn carries_excursions_into_the_analytics() {
    const N: f64 = f64::NAN;
    let bars = days(&[[100.0, 102.0, 98.0, 100.0], [100.0, 115.0, 95.0, 110.0], [110.0, 118.0, 108.0, 112.0], [112.0, 114.0, 105.0, 106.0], [106.0, 116.0, 104.0, 115.0], [115.0; 4]]);
    let a = btc_run(&bars, &[1.0, N, -1.0, N, 0.0, N]).1.analytics;
    assert_eq!(a.trade_details.len(), 2);
    let (t1, t2) = (&a.trade_details[0], &a.trade_details[1]);
    assert_eq!((t1.side, t1.net, t1.mfe, t1.mae), (Direction::Long, 12.0, 18.0, -5.0));
    assert!(t1.bars >= 2);
    assert_eq!((t2.side, t2.net, t2.cum_net), (Direction::Short, -3.0, 9.0));
    assert_eq!((a.performance.all.net_profit, a.performance.long.net_profit, a.performance.short.net_profit), (9.0, 12.0, -3.0));
    assert_eq!((a.trades_analysis.all.closed, a.trades_analysis.all.wins, a.trades_analysis.all.losses), (2, 1, 1));
    assert!(!a.daily_pnl.is_empty());
    assert_eq!(a.weekday_pnl.len(), 7);
    assert!(a.pnl_bins.len() >= 2);
}

fn sample() -> Vec<McTrade> {
    (0..30).map(|i| if i % 5 != 0 && i % 7 != 0 { McTrade { net: 240.0, mae: -60.0 } } else { McTrade { net: -180.0, mae: -210.0 } }).collect()
}

#[test]
fn monte_carlo_orders_bands_and_paths() {
    let opts = MonteCarloOptions { runs: 300.0, sample_paths: 20, ..MonteCarloOptions::new(10_000.0, Method::Resample) };
    let sim = run_monte_carlo(&sample(), &opts);
    assert_eq!((sim.trade_count, sim.sampled_paths.len()), (30, 20));
    assert_eq!((sim.sampled_paths[0].tag.as_str(), sim.sampled_paths[19].tag.as_str()), ("Worst", "Best"));
    assert!(sim.sampled_paths[19].final_net >= sim.sampled_paths[0].final_net);
    let p = &sim.percentiles;
    for i in 0..sim.trade_count {
        assert!(p.p5[i] <= p.p25[i] && p.p25[i] <= p.p50[i] && p.p50[i] <= p.p75[i] && p.p75[i] <= p.p95[i]);
    }
    assert!(sim.actual_open_max_dd > 0.0);
    close(sim.outcome_dist.bins.last().unwrap().cumulative_pct, 100.0, 1e-4);
    close(sim.drawdown_dist.bins.last().unwrap().cumulative_pct, 100.0, 1e-4);
}

#[test]
fn shuffles_keep_the_net_and_empty_lists_are_safe() {
    let sim = run_monte_carlo(&sample(), &MonteCarloOptions { runs: 150.0, sample_paths: 15, ..MonteCarloOptions::new(10_000.0, Method::Shuffle) });
    let total: f64 = sample().iter().map(|t| t.net).sum();
    assert_eq!(sim.prob_of_profit, 100.0);
    close(sim.median_outcome, total, 1e-6);
    close(sim.sampled_paths[0].final_net, total, 1e-6);
    let sim = run_monte_carlo(&[], &MonteCarloOptions::new(10_000.0, Method::Resample));
    assert_eq!((sim.trade_count, sim.prob_of_profit), (0, 0.0));
    assert!(sim.sampled_paths.is_empty());
}

#[derive(Debug, Clone)]
struct Run(&'static str, &'static str, RunFigures);

impl FilterableRun for Run {
    fn symbol(&self) -> &str {
        self.0
    }
    fn timeframe(&self) -> &str {
        self.1
    }
    fn figures(&self) -> &RunFigures {
        &self.2
    }
}

fn runs() -> Vec<Run> {
    let fig = |net, pf, win, dd, trades| RunFigures { net, profit_factor: Some(pf), win_rate: Some(win), max_drawdown: dd, trades, split: None };
    vec![
        Run("BTCUSD", "5", fig(3500.0, 1.8, 0.55, 900.0, 74)),
        Run("BTCUSD", "15", fig(1200.0, 1.3, 0.48, 600.0, 12)),
        Run("ETHUSD", "5", fig(-400.0, 0.85, 0.35, 1800.0, 65)),
        Run("ETHUSD", "15", fig(2100.0, 2.1, 0.62, 500.0, 40)),
        Run("XAUUSD", "60", fig(4200.0, 2.6, 0.7, 450.0, 8)),
    ]
}

fn names(runs: &[Run]) -> Vec<String> {
    runs.iter().map(|r| format!("{}:{}", r.0, r.1)).collect()
}

#[test]
fn filters_ranks_and_groups_sweep_runs() {
    let mut f = SweepFilter { min_trades: Some(20), profitable_only: true, ..SweepFilter::new(RankBy::Net) };
    assert_eq!(f.active(), 2);
    assert_eq!(names(&filter_and_rank(&runs(), &f).0), ["BTCUSD:5", "ETHUSD:15"]);
    f.symbols = vec!["ETHUSD".into()];
    f.timeframes = vec!["15".into()];
    (f.min_profit_factor, f.min_win_rate_pct, f.max_drawdown) = (Some(2.0), Some(60.0), Some(600.0));
    assert_eq!(f.active(), 7);
    assert_eq!(names(&filter_and_rank(&runs(), &f).1), ["ETHUSD:15"]);
    let matched = filter_and_rank(&runs(), &SweepFilter::new(RankBy::Net)).0;
    assert_eq!(names(&best_per_symbol(&matched)), ["XAUUSD:60", "BTCUSD:5", "ETHUSD:15"]);
    let matrix = symbol_timeframe_matrix(&matched, &["BTCUSD", "ETHUSD"], &["5", "15"]);
    assert_eq!(matrix[&("BTCUSD".into(), "5".into())].2.net, 3500.0);
    assert_eq!(matrix[&("ETHUSD".into(), "15".into())].2.net, 2100.0);
}

fn payload() -> ExportPayload {
    let bars = days(&[[100.0, 101.0, 99.0, 100.0], [100.0, 110.0, 98.0, 108.0], [108.0, 112.0, 107.0, 110.0]]);
    let report = btc_run(&bars, &[1.0, 0.0, f64::NAN]).1;
    let row = |symbol: &str, tf: &str, rr: f64, net, pf, win, dd, trades| SweepRow {
        symbol: symbol.into(),
        timeframe: tf.into(),
        inputs: [("rr".to_string(), json!(rr))].into_iter().collect(),
        figures: RunFigures { net, profit_factor: pf, win_rate: Some(win), max_drawdown: dd, trades, split: None },
    };
    ExportPayload {
        strategy_name: "FVG & Sweep <v1>".into(),
        symbol: "BTCUSD".into(),
        timeframe: "5m".into(),
        from: bars[0].time_ms,
        to: bars[2].time_ms,
        report,
        props: StrategyProps::default(),
        costs: 0.0,
        inputs: vec![("rr".into(), json!(2))],
        swept_keys: vec!["rr".into()],
        sweep_runs: vec![row("BTCUSD", "5m", 2.0, 8.0, None, 1.0, 0.0, 1), row("ETHUSD", "15m", 2.5, 4.0, Some(1.5), 0.5, 2.0, 2)],
    }
}

#[test]
fn exports_one_run_as_html_xml_and_xlsx() {
    let p = payload();
    let html = backtest_html(&p);
    for part in ["<!DOCTYPE html>", "FVG &amp; Sweep &lt;v1&gt;", "<svg ", "Trades Log", "Sweep Runs (2)"] {
        assert!(html.contains(part), "{part}");
    }
    assert!(!html.contains("<v1>"));
    let xml = backtest_xml(&p, 0);
    for part in [r#"<?xml version="1.0" encoding="UTF-8"?>"#, r#"<?mso-application progid="Excel.Sheet"?>"#, "ss:Name=\"Summary\"", "ss:Name=\"Breakdown\"", "ss:Name=\"Trades Log\"", "ss:Name=\"Equity Curve\"", "ss:Name=\"Sweep Runs\"", "FVG &amp; Sweep &lt;v1&gt;"] {
        assert!(xml.contains(part), "{part}");
    }
    let xlsx = backtest_xlsx(&p);
    assert!(xlsx.len() > 500);
    assert_eq!(&xlsx[..4], b"PK\x03\x04");
    let text = String::from_utf8_lossy(&xlsx);
    for part in ["[Content_Types].xml", "xl/workbook.xml", "xl/worksheets/sheet1.xml", "xl/worksheets/sheet5.xml", "Sweep Runs"] {
        assert!(text.contains(part), "{part}");
    }
    assert_eq!(export_filename(&p, "xlsx"), "fvg-sweep-v1-btcusd-5m-2026-11-01_2026-11-03.xlsx");
}

fn sheet_names(xml: &str) -> Vec<String> {
    xml.split("<Worksheet ss:Name=\"").skip(1).map(|s| s.split('"').next().unwrap().to_string()).collect()
}

#[test]
fn exports_a_comparison() {
    let payload = payload();
    let figures = |net: f64, oos: Option<f64>| {
        let fig = |net, pf, dd, trades| RunFigures { net, profit_factor: Some(pf), win_rate: Some(0.5), max_drawdown: dd, trades, split: None };
        RunFigures { split: oos.map(|oos| Split { is: Box::new(fig(net - oos, 2.0, 100.0, 2)), oos: Box::new(fig(oos, 1.2, 100.0, 2)) }), ..fig(net, 1.5, 200.0, 4) }
    };
    let row = |strategy: &str, figures, check: Option<&str>| CompareRow { strategy: strategy.into(), symbol: "BTCUSD".into(), timeframe: "5m".into(), figures, capital: 10_000.0, check: check.map(Into::into) };
    let comparison = ComparisonPayload {
        from: payload.from,
        to: payload.to,
        rows: vec![row("FVG & Sweep <v1>", figures(500.0, Some(120.0)), Some("Holds up")), row("Breakout", figures(-250.0, None), None)],
        reports: vec![payload.clone(), ExportPayload { strategy_name: "Breakout".into(), ..payload.clone() }],
    };
    let xml = comparison_xml(&comparison, 0);
    let sheets = sheet_names(&xml);
    assert_eq!(sheets[0], "Comparison");
    assert!(sheets.contains(&"1 Summary · FVG &amp; Sweep &lt;v1&gt;".to_string()), "{sheets:?}");
    assert!(sheets.contains(&"2 Trades Log · Breakout".to_string()));
    assert!(!sheets.iter().any(|n| n.contains("Sweep Runs")));
    assert!(xml.contains(r#"<Data ss:Type="Number">500</Data></Cell><Cell><Data ss:Type="Number">5</Data></Cell>"#));
    assert!(xml.contains(r#"<Data ss:Type="Number">120</Data>"#) && xml.contains("Holds up"));
    let long = ComparisonPayload { reports: vec![ExportPayload { strategy_name: "A strategy with a very long name indeed".into(), ..payload.clone() }, payload], ..comparison.clone() };
    let names = sheet_names(&comparison_xml(&long, 0));
    let plain: Vec<String> = names.iter().map(|n| n.replace("&amp;", "_").replace("&lt;", "_").replace("&gt;", "_")).collect();
    assert!(plain.iter().all(|n| n.chars().count() <= 31), "{plain:?}");
    assert_eq!(plain.iter().collect::<std::collections::HashSet<_>>().len(), plain.len());
    let xlsx = comparison_xlsx(&comparison);
    let text = String::from_utf8_lossy(&xlsx);
    assert!(text.contains("Comparison") && text.contains("xl/worksheets/sheet9.xml"));
    let html = comparison_html(&comparison);
    assert_eq!(html.matches("<!DOCTYPE html>").count(), 1);
    assert!(html.contains("Comparison of FVG &amp; Sweep &lt;v1&gt;, Breakout"));
    assert_eq!(html.matches("<h2>Trades Log").count(), 2);
    assert_eq!(comparison_filename(&comparison, "xlsx"), "backtest-comparison-2-strategies-2026-11-01_2026-11-03.xlsx");
}

#[test]
fn live_simulation_accumulates_streamed_runs() {
    let mut live = LiveSimulation::default();
    assert_eq!(live.count, 0);
    let empty = live.snapshot(10_000.0, 2.0);
    assert_eq!(empty.runs, 0);
    assert!(empty.sampled_paths.is_empty());
    let outcome = |net, max_drawdown, trades, win| LiveOutcome { net, max_drawdown, trades, win_rate: win };
    let curve = |net, max_drawdown, win_rate, equity: [f64; 3], max_loss_streak| LiveCurve { net, max_drawdown, win_rate, points: resample_net_curve(&equity, 10_000.0, LIVE_CURVE_STEPS), max_loss_streak };
    live.add(LiveBatch {
        outcomes: vec![outcome(-400.0, 700.0, 12, Some(0.3)), outcome(250.0, 300.0, 15, Some(0.5)), outcome(1100.0, 220.0, 18, Some(0.65))],
        curves: vec![
            curve(-400.0, 700.0, 30.0, [10_000.0, 9_800.0, 9_600.0], 4),
            curve(250.0, 300.0, 50.0, [10_000.0, 10_100.0, 10_250.0], 2),
            curve(1100.0, 220.0, 65.0, [10_000.0, 10_500.0, 11_100.0], 1),
        ],
    });
    assert!(live.dirty);
    let snap = live.snapshot(10_000.0, 2.0);
    assert!(!live.dirty);
    assert_eq!(snap.runs, 3);
    close(snap.prob_of_profit, 2.0 / 3.0 * 100.0, 1e-4);
    assert_eq!(snap.median_outcome, 250.0);
    assert_eq!(snap.sampled_paths.iter().map(|p| p.tag.as_str()).collect::<Vec<_>>(), ["Worst", "P50", "Best"]);
    assert_eq!(snap.sampled_paths[2].final_net, 1100.0);
    assert_eq!(snap.actual_curve.len(), LIVE_CURVE_STEPS);
    assert!(!snap.outcome_dist.bins.is_empty());
}

#[test]
fn live_sample_covers_every_run() {
    let mut live = LiveSimulation::default();
    for o in [LiveOutcome { net: 100.0, max_drawdown: 10.0, trades: 5, win_rate: Some(0.6) }, LiveOutcome { net: 0.0, max_drawdown: 0.0, trades: 0, win_rate: None }] {
        for _ in 0..6000 {
            live.add(LiveBatch { outcomes: vec![o], curves: vec![] });
        }
    }
    let snap = live.snapshot(10_000.0, 2.0);
    assert_eq!(snap.runs, 12_000);
    assert!(snap.prob_of_profit > 40.0 && snap.prob_of_profit < 60.0, "{}", snap.prob_of_profit);
}

fn wave() -> Vec<Ohlcv> {
    (0..40)
        .map(|i| {
            let p = 1.1 + (i as f64 / 3.0).sin() * 0.01;
            bar(i * H, p, p + 0.001, p - 0.001, p + 0.0005)
        })
        .collect()
}

fn square(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    cx.strategy("Square", None, Some(0.1));
    let signal: Vec<Option<f64>> = (0..cx.data.bars.len()).map(|i| Some(if i % 8 < 4 { 1.0 } else { 0.0 })).collect();
    cx.target(&signal, TargetOptions { volume: Some(vec![Some(0.1); signal.len()]), ..TargetOptions::default() })
}

#[allow(clippy::too_many_arguments)]
fn load(source: &str, symbol: &str, from: i64, to: i64, now: i64, cache: &mut Option<BarCache>, history: &[Ohlcv], asked: &Cell<u32>) -> Result<LoadedBars, String> {
    let inputs = Inputs::new();
    let req = LoadRequest { source, symbol, timeframe: "60", from, to, inputs: &inputs, now };
    load_strategy_bars(
        &req,
        cache,
        |_, a, b| {
            asked.set(asked.get() + 1);
            Ok(history.iter().filter(|x| x.time_ms >= a && x.time_ms <= b).copied().collect())
        },
        |_| Some("SP500".into()),
        || Ok(vec![InputSpec::new("cmp", "cmp", InputType::Symbol, json!(""))]),
    )
}

#[test]
fn backtests_what_run_backtest_reports_and_reuses_the_bars() {
    let (bars, asked, mut cache) = (wave(), Cell::new(0), None);
    let loaded = load("s", "EURUSD", 10 * H, 39 * H, 0, &mut cache, &bars, &asked).unwrap();
    let run = backtest_strategy(&square, &loaded, &Inputs::new(), &Inputs::new(), None, "EURUSD", 10 * H, "", utc).unwrap();
    let props = strategy_props(&Inputs::new(), 0.1);
    let target = common::run(&square, &bars, &[]).unwrap().target.unwrap();
    let opts = BacktestOptions { spec: fallback_spec("EURUSD", &bars), props: Some(props.clone()), start: Some(10 * H), split: None };
    let want = backtest_report(&run_backtest(&bars, &target, &opts), props.capital, "EURUSD", None, utc);
    assert_eq!((&run.report.trades, &run.report.stats, &run.report.equity), (&want.trades, &want.stats, &want.equity));
    assert!(run.report.stats.trades > 0);
    assert_eq!((run.bars, run.first), (30, 10 * H));
    load("s", "EURUSD", 10 * H, 39 * H, BARS_FRESH_MS, &mut cache, &bars, &asked).unwrap();
    assert_eq!(asked.get(), 1);
    load("s", "EURUSD", 10 * H, 39 * H, BARS_FRESH_MS + 1, &mut cache, &bars, &asked).unwrap();
    assert_eq!(asked.get(), 2);
}

#[test]
fn rejects_a_script_without_target_and_an_empty_range() {
    let (bars, asked, mut cache) = (wave(), Cell::new(0), None);
    let loaded = load("s", "EURUSD", 0, 39 * H, 0, &mut cache, &bars, &asked).unwrap();
    let nothing = |_: &mut ScriptRun| -> Result<(), ScriptError> { Ok(()) };
    let err = backtest_strategy(&nothing, &loaded, &Inputs::new(), &Inputs::new(), None, "EURUSD", 0, "Foo", utc).unwrap_err();
    assert_eq!(err, "Foo is not a strategy: it never calls target().");
    let err = load("s", "EURUSD", 500 * H, 600 * H, 0, &mut None, &bars, &asked).unwrap_err();
    assert!(err.starts_with("No EURUSD bars between "), "{err}");
}

#[test]
fn loads_the_compared_symbol_once() {
    let (bars, asked, mut cache) = (wave(), Cell::new(0), None);
    for _ in 0..2 {
        let loaded = load("symbolBars(x)", "NAS100", 10 * H, 39 * H, 0, &mut cache, &bars, &asked).unwrap();
        assert_eq!(loaded.comparisons[""].symbol, "SP500");
        assert_eq!(loaded.comparisons[""].bars.len(), bars.len());
    }
    assert_eq!(asked.get(), 2);
}

#[test]
fn warms_up_over_a_year_within_the_bar_caps() {
    let from = days_from_civil(2024, 1, 1) * DAY;
    let before = |step: i64| (from - warm_up_from(from, step)) / step;
    assert_eq!((before(H), before(M), before(7 * DAY)), (365 * 24, 30_000, 300));
    assert_eq!(warm_up_from(5 * H, H), 0);
    let history: Vec<Ohlcv> = (0..410 * 24).map(|i| flat(i * H, 1.0)).collect();
    let loaded = load("s", "EURUSD", 400 * DAY, 410 * DAY, 0, &mut None, &history, &Cell::new(0)).unwrap();
    let days: std::collections::HashSet<i64> = loaded.loaded.iter().filter(|b| b.time_ms < 400 * DAY).map(|b| b.time_ms / DAY).collect();
    assert!(days.len() >= 300);
    assert_eq!(loaded.traded, 240);
}

#[test]
fn writes_money_and_large_numbers_as_the_reference_does() {
    let mut p = payload();
    p.sweep_runs[0].figures.net = 1.005;
    p.sweep_runs[1].figures.net = -1_234_567.125;
    p.costs = 3.0e25;
    let html = backtest_html(&p);
    assert!(html.contains("+1.01 USD") && html.contains("-1,234,567.13 USD"));
    assert!(html.contains("<label>Trades</label><strong>1</strong>"));
    assert!(backtest_xml(&p, 0).contains("e+25</Data>"));
    assert_eq!(zentra_trading::paper::to_fixed(1.5e26, 2), "1.5e+26");
}
