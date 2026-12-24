//! Ported from desktop-backtest-oos.test.ts (the preset tests belong to the app shell) and
//! desktop-mc-blend.test.ts's closed P&L curve.

mod common;

use std::collections::HashMap;

use common::*;
use serde_json::json;
use zentra_algo::backtest::*;
use zentra_algo::compare::*;
use zentra_algo::oos::*;
use zentra_algo::script::ScriptTarget;
use zentra_algo::sweep::*;
use zentra_core::Ohlcv;

#[test]
fn scores_trades_before_and_after_the_split_apart() {
    const N: f64 = f64::NAN;
    let prices = [1.0, 1.0, 1.005, 1.01, 1.01, 1.01, 1.005, 1.0];
    let bars: Vec<Ohlcv> = prices.iter().enumerate().map(|(i, &p)| flat(i as i64 * H, p)).collect();
    let target = ScriptTarget { signal: opt(&[1.0, N, 0.0, N, 1.0, N, 0.0, N]), volume: some(&[0.1; 8]), sl: some(&[0.0; 8]), tp: some(&[0.0; 8]), sized: None };
    let opts = BacktestOptions { split: Some(4 * H), ..BacktestOptions::new(eurusd()) };
    let f = run_backtest_figures(&bars, &target, &opts);
    let s = f.split.unwrap();
    assert_eq!((f.trades, s.is.trades, s.oos.trades), (2, 1, 1));
    assert!(s.is.net > 0.0 && s.oos.net < 0.0);
    close(s.is.net + s.oos.net, f.net, 1e-6);
    assert!(s.oos.max_drawdown > 0.0);
    assert_eq!(s.is.max_drawdown, 0.0);
    assert!(run_backtest_figures(&bars, &target, &BacktestOptions::new(eurusd())).split.is_none());
    assert_eq!(run_backtest_sweep_run(&bars, &target, &opts, 8).figures.split.unwrap().is.trades, 1);
}

fn fig(net: f64, trades: u32, profit_factor: Option<f64>) -> RunFigures {
    RunFigures { net, profit_factor, win_rate: Some(0.5), max_drawdown: 10.0, trades, split: None }
}

fn split(is_net: f64, oos_net: f64, is_trades: u32, oos_pf: Option<f64>) -> Split {
    Split { is: Box::new(fig(is_net, is_trades, Some(1.5))), oos: Box::new(fig(oos_net, 20, oos_pf)) }
}

fn plain(is_net: f64, oos_net: f64) -> Split {
    split(is_net, oos_net, 50, Some(1.5))
}

#[test]
fn ranks_on_the_in_sample_figures_only() {
    let a = RunFigures { split: Some(plain(10.0, 90.0)), ..fig(100.0, 50, Some(1.5)) };
    let b = RunFigures { split: Some(plain(50.0, 10.0)), ..fig(60.0, 50, Some(1.5)) };
    assert_eq!(rank_runs(&[a.clone(), b.clone()], |r| r, RankBy::Net), [b, a]);
}

#[test]
fn applies_the_overfit_rules() {
    assert_eq!(split_time(0, 1200, 1.0 / 3.0), 800);
    close(keep_ratio(&plain(40.0, 20.0), 8.0, 4.0).unwrap(), 1.0, 1e-9);
    close(keep_ratio(&plain(40.0, 5.0), 8.0, 4.0).unwrap(), 0.25, 1e-9);
    assert_eq!(keep_ratio(&plain(-5.0, 20.0), 8.0, 4.0), None);
    let r = OverfitRules::default();
    assert_eq!(cut_of(&plain(40.0, 20.0), Some(1.0), &r), None);
    assert_eq!(cut_of(&split(40.0, 20.0, 12, Some(1.5)), Some(1.0), &r), Some(Cut::Few));
    assert_eq!(cut_of(&plain(-5.0, 20.0), None, &r), Some(Cut::IsLoss));
    assert_eq!(cut_of(&split(40.0, -3.0, 50, Some(0.8)), Some(1.0), &r), Some(Cut::OosLoss));
    assert_eq!(cut_of(&plain(40.0, 2.0), Some(0.2), &r), Some(Cut::Fades));
    assert_eq!(cut_of(&split(-5.0, -3.0, 12, Some(0.5)), None, &r), Some(Cut::Few));
    assert_eq!(cut_of(&split(40.0, -3.0, 50, Some(0.8)), Some(-0.1), &r), Some(Cut::OosLoss));
    assert_eq!(cut_of(&split(40.0, 20.0, 50, None), Some(1.0), &r), None);
    let s = plain(40.0, 20.0);
    let spans = Spans { is: 8.0, oos: 4.0 };
    assert_eq!(check_run(&s, spans, Some(10.0), &r), SplitCheck { cut: None, keep: Some(1.0), peak: true });
    assert!(!check_run(&s, spans, Some(30.0), &r).peak);
    assert!(!check_run(&s, spans, None, &r).peak);
    assert_eq!(check_run(&s, spans, Some(10.0), &OverfitRules { cut_peaks: true, ..r }).cut, Some(Cut::Peak));
}

#[test]
fn finds_the_neighbors_and_counts_every_combination() {
    let axes = [SweepAxis::choices("a", vec![json!(1), json!(2), json!(3)]), SweepAxis::range("b", 1.0, 4.0, 1.0, true)];
    let mut nets: Vec<f64> = (0..12).map(f64::from).collect();
    assert_eq!(neighbor_median(&nets, &axes, 5, 1), Some(5.0));
    assert_eq!(neighbor_median(&nets, &axes, 0, 1), Some(2.5));
    nets[1] = f64::NAN;
    assert_eq!(neighbor_median(&nets, &axes, 0, 1), Some(4.0));
    assert_eq!(neighbor_median(&[3.0], &[], 0, 1), None);

    let axes = [SweepAxis::choices("a", vec![json!(1), json!(2), json!(3)])];
    let stats = [40.0, 50.0, 20.0, 1.5, 40.0, 10.0, 20.0, 1.5, 40.0, 50.0, -5.0, 0.6];
    let spans = Spans { is: 8.0, oos: 4.0 };
    let rules = OverfitRules::default();
    let c = check_combo(&stats, &axes, 0, spans, &rules).unwrap();
    assert_eq!((c.cut, c.keep), (None, Some(1.0)));
    assert_eq!(check_combo(&stats, &axes, 1, spans, &rules).unwrap().cut, Some(Cut::Few));
    assert!(check_combo(&[f64::NAN; 4], &[], 0, spans, &rules).is_none());
    assert_eq!(
        summarize_split(&stats, &axes, spans, &rules),
        SplitSummary { combos: 3, holds: 1, profitable_oos: 2, median_oos: Some(20.0), cuts: Cuts { few: 1, oos_loss: 1, ..Cuts::default() }, flagged: 0 }
    );
}

fn slots(pairs: &[(&str, usize)]) -> HashMap<String, usize> {
    pairs.iter().map(|&(k, v)| (k.to_string(), v)).collect()
}

#[test]
fn keeps_color_slots() {
    let first = color_slots(&["a", "b", "c"], &HashMap::new());
    assert_eq!(first, slots(&[("a", 0), ("b", 1), ("c", 2)]));
    assert_eq!(color_slots(&["a", "c", "d"], &first), slots(&[("a", 0), ("c", 2), ("d", 1)]));
    let ids: Vec<String> = (0..MAX_COMPARED + 2).map(|i| format!("s{i}")).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let got = color_slots(&ids, &slots(&[("s0", 3), ("s1", 3)]));
    assert_eq!(got.len(), MAX_COMPARED);
    let mut used: Vec<usize> = got.values().copied().collect();
    used.sort();
    assert_eq!(used, (0..MAX_COMPARED).collect::<Vec<_>>());
    assert_eq!(got["s0"], 3);
}

#[test]
fn sums_curves_splits_trades_and_folds_exits() {
    let p = |x, y| Point { x, y };
    let a = vec![p(0.0, 0.0), p(10.0, 100.0)];
    let b = vec![p(5.0, -20.0), p(10.0, 40.0)];
    assert_eq!(sum_curves(&[a, b], 3), [p(0.0, 0.0), p(5.0, -20.0), p(10.0, 140.0)]);
    assert!(sum_curves(&[], 3).is_empty());
    close(curve_drawdown(&[0.0, 100.0, 50.0, 120.0], 1000.0), 50.0 / 1100.0, 1e-12);
    let (is, oos) = split_trades(&[(1, 10.0), (2, -4.0), (5, 7.0)], 5);
    assert_eq!(is, SideFigures { net: 6.0, trades: 2, gross_win: 10.0, gross_loss: 4.0 });
    assert_eq!(oos, SideFigures { net: 7.0, trades: 1, gross_win: 7.0, gross_loss: 0.0 });
    assert_eq!(exit_mix(&["tp", "sl", "tp", "close", "x", "y"], 3), [("tp".into(), 2), ("close".into(), 1), ("Other".into(), 3)]);
}

#[test]
fn closed_pnl_curve_steps_up_as_trades_close() {
    assert_eq!(closed_pnl_curve([(10, 5.0), (30, -2.0), (99, 4.0)], 0, 60, 4), [0.0, 5.0, 3.0, 7.0]);
}
