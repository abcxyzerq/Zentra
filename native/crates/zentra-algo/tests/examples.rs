//! Ported from desktop-algo-hvn-absorption, -ny-open-breakout, -sweep-fvg and
//! -sweep-fvg-ifvg.test.ts, with the scripts written as Rust in `strategies/`.

#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod common;
mod strategies;

use common::*;
use serde_json::{Value, json};
use strategies::{hvn, ny_open, sweep_fvg_ifvg, sweep_ifvg_fvg};
use zentra_algo::backtest::{BacktestOptions, run_backtest};
use zentra_algo::reconcile::Direction;
use zentra_algo::script::ScriptResult;
use zentra_core::Ohlcv;
use zentra_trading::paper::days_from_civil;

fn signals(s: &[Option<f64>]) -> Vec<(usize, f64)> {
    s.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect()
}

// ── HVN absorption ──

type Row = [f64; 5];

fn rows() -> Vec<Row> {
    let mut rows = vec![[100.0, 100.5, 99.5, 100.0, 10.0]; 10];
    rows.extend([[110.0, 110.5, 109.5, 110.0, 10.0]; 10]);
    rows.extend([
        [110.0, 110.0, 105.0, 105.0, 1.0],
        [105.0, 105.5, 101.0, 101.5, 1.0],
        [101.5, 101.8, 99.8, 101.2, 20.0],
        [101.2, 105.0, 101.0, 104.8, 5.0],
        [104.8, 110.2, 104.5, 110.0, 5.0],
        [110.0, 110.4, 109.6, 110.1, 5.0],
    ]);
    rows
}

fn volume_bars(rows: &[Row], time: impl Fn(usize) -> i64) -> Vec<Ohlcv> {
    rows.iter().enumerate().map(|(i, r)| Ohlcv { time_ms: time(i), open: r[0], high: r[1], low: r[2], close: r[3], volume: r[4] }).collect()
}

fn minutes(i: usize) -> i64 {
    i as i64 * M
}

fn hvn_run(bars: &[Ohlcv], lookback: i64, extra: &[(&str, Value)]) -> ScriptResult {
    let mut inputs = vec![("lookback", json!(lookback)), ("rows", json!(11)), ("span", json!(1))];
    inputs.extend_from_slice(extra);
    run(&hvn::strategy, bars, &inputs).unwrap()
}

#[test]
fn hvn_goes_long_on_absorption() {
    let bars = volume_bars(&rows(), minutes);
    let out = hvn_run(&bars, 20, &[]);
    let t = out.target.unwrap();
    assert_eq!(signals(&t.signal), [(22, 1.0), (24, 0.0)]);
    assert!(t.sl[22].unwrap() < 99.8 && t.sl[22].unwrap() > 99.5);
    close(t.tp[22].unwrap(), 110.0, 1e-9);
    assert_eq!(out.labels.iter().map(|l| (l.bar, l.text.as_str())).collect::<Vec<_>>(), [(22, "Absorption")]);
    let r = run_backtest(&bars, &t, &BacktestOptions::new(spec("X", 2, 0.01, 1.0)));
    assert_eq!(r.trades.len(), 1);
    assert_eq!((r.trades[0].side, r.trades[0].entry.price, r.trades[0].comment.as_str()), (Direction::Long, 101.2, "tp"));
}

#[test]
fn hvn_goes_short_on_the_mirror_and_needs_absorption() {
    let mirror: Vec<Row> = rows().iter().map(|r| [220.0 - r[0], 220.0 - r[2], 220.0 - r[1], 220.0 - r[3], r[4]]).collect();
    let t = hvn_run(&volume_bars(&mirror, minutes), 20, &[]).target.unwrap();
    assert_eq!(signals(&t.signal), [(22, -1.0), (24, 0.0)]);
    assert!(t.sl[22].unwrap() > 120.2);
    close(t.tp[22].unwrap(), 110.0, 1e-9);
    let mut quiet = rows();
    quiet[22][4] = 5.0;
    assert!(signals(&hvn_run(&volume_bars(&quiet, minutes), 20, &[]).target.unwrap().signal).is_empty());
}

#[test]
fn hvn_drops_bars_that_leave_the_window() {
    let mut rows = vec![[105.0, 105.5, 104.5, 105.0, 20.0]; 10];
    rows.extend([[100.0, 100.5, 99.5, 100.0, 1.0]; 10]);
    rows.extend([[110.0, 110.5, 109.5, 110.0, 10.0]; 30]);
    let bars = volume_bars(&rows, minutes);
    let levels = |lookback| -> Vec<i64> { hvn_run(&bars, lookback, &[]).boxes.iter().filter(|b| b.top == b.bottom && b.text.is_none()).map(|b| b.top.round() as i64).collect() };
    assert_eq!(levels(35), [110]);
    assert_eq!(levels(49), [105, 110]);
}

#[test]
fn hvn_trades_the_previous_day_but_never_the_first() {
    let previous = [("source", json!("Previous day"))];
    let day = |i: usize| if i < 2 { 0 } else if i < 22 { DAY } else { 2 * DAY } + i as i64 * M;
    let t = hvn_run(&volume_bars(&rows(), day), 20, &previous).target.unwrap();
    assert_eq!(signals(&t.signal), [(22, 1.0), (24, 0.0)]);
    let first = |i: usize| if i < 22 { 0 } else { DAY } + i as i64 * M;
    assert!(signals(&hvn_run(&volume_bars(&rows(), first), 20, &previous).target.unwrap().signal).is_empty());
}

// ── NY open breakout ──

fn market(start: i64, open_utc: i64, slope: f64, jump: f64, days: i64) -> Vec<Ohlcv> {
    (0..days * 96)
        .map(|i| {
            let (d, m) = (i / 96, (i % 96) * 15);
            let last = d == days - 1;
            let p = 100.0 + slope * d as f64 + if last && m >= open_utc + 90 { jump } else { 0.0 };
            bar(start + d * DAY + m * M, p, p + 1.0, p - 1.0, p)
        })
        .collect()
}

fn winter() -> i64 {
    days_from_civil(2024, 1, 8) * DAY
}

/// (time, signal, stop) of each bar with a signal.
fn ny(bars: &[Ohlcv], extra: &[(&str, Value)]) -> Vec<(i64, f64, Option<f64>)> {
    let mut inputs = vec![("trendLen", json!(4)), ("minStopPct", json!(0))];
    for (k, v) in extra {
        inputs.retain(|i| i.0 != *k);
        inputs.push((*k, v.clone()));
    }
    let t = run(&ny_open::strategy, bars, &inputs).unwrap().target.unwrap();
    signals(&t.signal).into_iter().map(|(i, v)| (bars[i].time_ms, v, t.sl[i])).collect()
}

fn at(month: u32, day: u32, hour: i64, minute: i64) -> i64 {
    days_from_civil(2024, month, day) * DAY + hour * H + minute * M
}

fn times(s: &[(i64, f64, Option<f64>)]) -> Vec<(i64, f64)> {
    s.iter().map(|x| (x.0, x.1)).collect()
}

#[test]
fn ny_buys_the_break_and_sells_the_mirror() {
    let s: Vec<_> = ny(&market(winter(), 870, 0.1, 5.0, 12), &[]).into_iter().filter(|x| x.0 >= at(1, 19, 0, 0)).collect();
    assert_eq!(times(&s), [(at(1, 19, 16, 0), 1.0), (at(1, 19, 20, 45), 0.0)]);
    close(s[0].2.unwrap(), 101.1, 1e-9);
    let s = ny(&market(winter(), 870, -0.1, -5.0, 12), &[]);
    assert_eq!((s[0].0, s[0].1), (at(1, 19, 16, 0), -1.0));
    close(s[0].2.unwrap(), 98.9, 1e-9);
}

#[test]
fn ny_follows_daylight_saving_time() {
    let s = ny(&market(days_from_civil(2024, 7, 8) * DAY, 810, 0.1, 5.0, 12), &[]);
    assert_eq!(times(&s), [(at(7, 19, 15, 0), 1.0), (at(7, 19, 19, 45), 0.0)]);
}

#[test]
fn ny_skips_counter_trend_weekends_and_close_stops() {
    let bars = market(winter(), 870, 0.1, -5.0, 12);
    assert!(ny(&bars, &[]).is_empty());
    assert_eq!(ny(&bars, &[("trendLen", json!(0))])[0].1, -1.0);
    assert!(ny(&market(winter(), 870, 0.1, 5.0, 13), &[]).is_empty());
    assert!(ny(&market(winter(), 870, 0.1, 5.0, 12), &[("minStopPct", json!(6))]).is_empty());
    let hourly: Vec<Ohlcv> = (0..60).map(|i| flat(winter() + i * H, 1.0)).collect();
    assert!(run(&ny_open::strategy, &hourly, &[]).unwrap_err().to_string().contains("15- or 30-minute"));
}

// ── sweep → FVG / IFVG retest ──

const BASE: [[f64; 4]; 11] = [
    [100.0, 101.0, 99.0, 100.0],
    [100.0, 100.5, 98.5, 99.0],
    [99.0, 99.0, 97.0, 97.5],
    [97.5, 99.0, 97.5, 98.5],
    [98.5, 99.5, 98.0, 99.0],
    [99.0, 99.0, 97.8, 98.0],
    [98.0, 98.0, 96.5, 96.8],
    [96.8, 97.5, 96.2, 97.2],
    [97.2, 97.6, 96.9, 97.5],
    [97.5, 98.6, 97.4, 98.4],
    [98.4, 99.5, 98.2, 99.3],
];

fn ohlc(rows: &[[f64; 4]]) -> Vec<Ohlcv> {
    rows.iter().enumerate().map(|(i, r)| bar(minutes(i), r[0], r[1], r[2], r[3])).collect()
}

#[test]
fn retest_goes_long_or_short_once_inverted() {
    let mut long = BASE.to_vec();
    long.extend([[99.3, 99.8, 99.0, 99.6], [99.6, 99.4, 98.1, 98.9], [98.9, 105.0, 98.6, 104.8]]);
    let t = run(&sweep_fvg_ifvg::strategy, &ohlc(&long), &[("pivot", json!(2))]).unwrap().target.unwrap();
    assert_eq!(signals(&t.signal), [(12, 1.0), (13, 0.0)]);
    assert_eq!(t.sl[12], Some(96.2));
    close(t.tp[12].unwrap(), 98.9 + 2.0 * (98.9 - 96.2), 1e-9);
    let mut short = BASE.to_vec();
    short.extend([[99.3, 99.3, 97.0, 97.2], [97.2, 98.0, 97.1, 97.5]]);
    let t = run(&sweep_fvg_ifvg::strategy, &ohlc(&short), &[("pivot", json!(2))]).unwrap().target.unwrap();
    assert_eq!(signals(&t.signal), [(12, -1.0)]);
    assert_eq!(t.sl[12], Some(98.2));
    close(t.tp[12].unwrap(), 97.5 - 2.0 * (98.2 - 97.5), 1e-9);
}

// ── sweep → IFVG → FVG retest ──

fn ifvg_rows() -> Vec<[f64; 4]> {
    let mut rows = BASE.to_vec();
    rows.extend([
        [99.3, 99.8, 99.0, 99.6],
        [99.6, 99.4, 98.1, 98.9],
        [98.9, 99.5, 98.6, 99.2],
        [99.2, 101.0, 99.0, 100.8],
        [100.8, 103.0, 100.5, 102.8],
        [102.8, 104.5, 102.5, 104.0],
        [104.0, 104.2, 103.5, 103.8],
    ]);
    rows
}

fn ifvg_run(rows: &[[f64; 4]], extra: &[(&str, Value)]) -> ScriptResult {
    let mut inputs = vec![("pivot", json!(2))];
    inputs.extend_from_slice(extra);
    run(&sweep_ifvg_fvg::strategy, &ohlc(rows), &inputs).unwrap()
}

#[test]
fn inverted_gap_retest_goes_long() {
    let out = ifvg_run(&ifvg_rows(), &[]);
    let t = out.target.unwrap();
    assert_eq!(signals(&t.signal), [(12, 1.0), (16, 0.0)]);
    assert_eq!(t.sl[12], Some(96.2));
    close(t.tp[12].unwrap() - 98.9, 2.0 * (98.9 - 96.2), 1e-9);
    assert_eq!(out.labels.iter().map(|l| (l.bar, l.text.as_str())).collect::<Vec<_>>(), [(7, "Sweep"), (12, "Retest")]);
    assert_eq!(out.boxes.iter().map(|b| b.text.as_deref().unwrap_or("")).collect::<Vec<_>>(), ["SSL", "IFVG", "FVG", "", ""]);
    let r = run_backtest(&ohlc(&ifvg_rows()), &t, &BacktestOptions::new(spec("X", 2, 0.01, 1.0)));
    assert_eq!(r.trades.len(), 1);
    assert_eq!((r.trades[0].side, r.trades[0].entry.price, r.trades[0].comment.as_str()), (Direction::Long, 98.9, "tp"));
}

#[test]
fn inverted_gap_stop_at_the_edge_and_no_trade_without_the_gap() {
    let t = ifvg_run(&ifvg_rows(), &[("stop", json!("FVG edge"))]).target.unwrap();
    assert_eq!(t.sl[12], Some(97.6));
    close(t.tp[12].unwrap() - 98.9, 2.0 * (98.9 - 97.6), 1e-9);
    let mut rows = ifvg_rows();
    rows[7][1] = 97.9;
    assert!(signals(&ifvg_run(&rows, &[]).target.unwrap().signal).is_empty());
}
