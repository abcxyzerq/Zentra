//! The example strategies of `desktop/docs/examples`, with the numbers of their reference tests.

mod common;

use common::*;
use serde_json::json;
use zentra_algo::backtest::{BacktestOptions, BacktestResult, run_backtest};
use zentra_algo::reconcile::Direction;
use zentra_algo::script::{ScriptResult, ScriptTarget};
use zentra_core::Ohlcv;
use zentra_trading::paper::PaperSpec;

const HVN: &str = include_str!("../../../../desktop/docs/examples/hvn-absorption.js");
const NY: &str = include_str!("../../../../desktop/docs/examples/ny-open-breakout.js");
const IFVG: &str = include_str!("../../../../desktop/docs/examples/sweep-ifvg-fvg.js");
const RETEST: &str = include_str!("../../../../desktop/docs/examples/sweep-fvg-ifvg-retest.js");

const M: i64 = 60_000;
const DAY: i64 = 86_400_000;

fn backtest(bars: &[Ohlcv], target: &ScriptTarget) -> BacktestResult {
    let spec = PaperSpec { symbol: "X".into(), digits: 2, tick_size: 0.01, tick_value_profit: 1.0, tick_value_loss: 1.0, volume_min: 0.01, volume_max: 100.0, volume_step: 0.01, currency_profit: "USD".into(), spread: 0.0 };
    run_backtest(bars, target, &BacktestOptions::new(spec))
}

fn signals(t: &ScriptTarget) -> Vec<(usize, f64)> {
    t.signal.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect()
}

fn near(a: Option<f64>, b: f64) {
    assert!((a.unwrap() - b).abs() < 0.005, "{a:?} is not {b}");
}

fn labels(out: &ScriptResult) -> Vec<(i64, &str)> {
    out.labels.iter().map(|l| (l.bar, l.text.as_str())).collect()
}

type Row = [f64; 5];

fn timed(rows: &[Row], time: impl Fn(i64) -> i64) -> Vec<Ohlcv> {
    rows.iter().enumerate().map(|(i, r)| bar(time(i as i64), r[0], r[1], r[2], r[3], r[4])).collect()
}

fn minutes(rows: &[Row]) -> Vec<Ohlcv> {
    timed(rows, |i| i * M)
}

// Ten heavy bars around 100 and ten around 110 make the two HVNs; a thin drop reaches 100,
// bar 22 wicks through it and closes back above on heavy volume, then price runs up to 110.
fn hvn_rows() -> Vec<Row> {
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

fn hvn_inputs() -> serde_json::Value {
    json!({ "lookback": 20, "rows": 11, "span": 1 })
}

#[test]
fn hvn_goes_long_on_absorption() {
    let bars = minutes(&hvn_rows());
    let out = run(HVN, bars.clone(), hvn_inputs()).unwrap();
    let t = out.target.as_ref().unwrap();
    assert_eq!(signals(t), [(22, 1.0), (24, 0.0)]);
    let sl = t.sl[22].unwrap();
    assert!(sl < 99.8 && sl > 99.5, "{sl}");
    near(t.tp[22], 110.0);
    assert_eq!(labels(&out), [(22, "Absorption")]);
    let r = backtest(&bars, t);
    assert_eq!(r.trades.len(), 1);
    assert_eq!((r.trades[0].side, r.trades[0].entry.price, r.trades[0].comment.as_str()), (Direction::Long, 101.2, "tp"));
}

#[test]
fn hvn_goes_short_on_the_mirror_image() {
    let mirror: Vec<Row> = hvn_rows().iter().map(|&[o, h, l, c, v]| [220.0 - o, 220.0 - l, 220.0 - h, 220.0 - c, v]).collect();
    let t = run(HVN, minutes(&mirror), hvn_inputs()).unwrap().target.unwrap();
    assert_eq!(signals(&t), [(22, -1.0), (24, 0.0)]);
    assert!(t.sl[22].unwrap() > 120.2);
    near(t.tp[22], 110.0);
}

#[test]
fn hvn_does_not_trade_a_touch_without_absorption() {
    let mut rows = hvn_rows();
    rows[22][4] = 5.0; // the same wick on below-average volume
    let t = run(HVN, minutes(&rows), hvn_inputs()).unwrap().target.unwrap();
    assert!(signals(&t).is_empty());
}

#[test]
fn hvn_drops_bars_that_leave_the_rolling_window() {
    // Heavy trade at 105 first, then light at 100 and heavy at 110. A 35-bar window holds only
    // the last two, yet spans 105: the old heavy volume there must be gone.
    let mut rows = vec![[105.0, 105.5, 104.5, 105.0, 20.0]; 10];
    rows.extend([[100.0, 100.5, 99.5, 100.0, 1.0]; 10]);
    rows.extend([[110.0, 110.5, 109.5, 110.0, 10.0]; 30]);
    let levels = |lookback: u32| -> Vec<i64> {
        let out = run(HVN, minutes(&rows), json!({ "lookback": lookback, "rows": 11, "span": 1 })).unwrap();
        out.boxes.iter().filter(|b| b.top == b.bottom && b.text.is_none()).map(|b| b.top.round() as i64).collect()
    };
    assert_eq!(levels(35), [110]);
    assert_eq!(levels(49), [105, 110]);
}

#[test]
fn hvn_trades_the_previous_days_profile_but_never_the_first_days() {
    // Bars 2 to 21 make up day 1, so its profile matches the rolling one above.
    let day = |i: i64| (if i < 2 { 0 } else if i < 22 { DAY } else { 2 * DAY }) + i * M;
    let previous = json!({ "lookback": 20, "rows": 11, "span": 1, "source": "Previous day" });
    let t = run(HVN, timed(&hvn_rows(), day), previous.clone()).unwrap().target.unwrap();
    assert_eq!(signals(&t), [(22, 1.0), (24, 0.0)]);
    let first = |i: i64| (if i < 22 { 0 } else { DAY }) + i * M;
    let none = run(HVN, timed(&hvn_rows(), first), previous).unwrap().target.unwrap();
    assert!(signals(&none).is_empty());
}

/// Monday 2024-01-08 and 2024-07-08, 00:00 UTC.
const WINTER: i64 = 1_704_672_000_000;
const SUMMER: i64 = 1_720_396_800_000;
/// 2024-01-19 and 2024-07-19, 00:00 UTC.
const WINTER_19: i64 = WINTER + 11 * DAY;
const SUMMER_19: i64 = SUMMER + 11 * DAY;

/// 15-minute bars for `days` days; see the reference test.
fn market(start: i64, open_utc: i64, slope: f64, jump: f64, days: i64) -> Vec<Ohlcv> {
    (0..days * 96)
        .map(|i| {
            let (d, m) = (i / 96, (i % 96) * 15);
            let p = 100.0 + slope * d as f64 + if d == days - 1 && m >= open_utc + 90 { jump } else { 0.0 };
            bar(start + d * DAY + m * M, p, p + 1.0, p - 1.0, p, 1.0)
        })
        .collect()
}

/// `(bar time, signal, stop)` of each bar that asks for something.
fn ny(bars: &[Ohlcv], extra: serde_json::Value) -> Vec<(i64, f64, Option<f64>)> {
    let mut over = inputs(json!({ "trendLen": 4, "minStopPct": 0 }));
    over.extend(inputs(extra));
    let t = run(NY, bars.to_vec(), over.into()).unwrap().target.unwrap();
    signals(&t).into_iter().map(|(i, v)| (bars[i].time_ms, v, t.sl[i])).collect()
}

fn at(day: i64, hour: i64, minute: i64) -> i64 {
    day + (hour * 60 + minute) * M
}

const WINTER_OPEN: i64 = 14 * 60 + 30;

#[test]
fn ny_buys_the_break_with_the_trend_and_is_flat_by_16() {
    let s: Vec<_> = ny(&market(WINTER, WINTER_OPEN, 0.1, 5.0, 12), json!({})).into_iter().filter(|x| x.0 >= WINTER_19).collect();
    assert_eq!(s.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(at(WINTER_19, 16, 0), 1.0), (at(WINTER_19, 20, 45), 0.0)]);
    near(s[0].2, 101.1);
}

#[test]
fn ny_sells_the_mirror_image_in_a_falling_market() {
    let s = ny(&market(WINTER, WINTER_OPEN, -0.1, -5.0, 12), json!({}));
    assert_eq!((s[0].0, s[0].1), (at(WINTER_19, 16, 0), -1.0));
    near(s[0].2, 98.9);
}

#[test]
fn ny_follows_new_york_daylight_saving_time() {
    let s = ny(&market(SUMMER, 13 * 60 + 30, 0.1, 5.0, 12), json!({}));
    assert_eq!(s.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(at(SUMMER_19, 15, 0), 1.0), (at(SUMMER_19, 19, 45), 0.0)]);
}

#[test]
fn ny_skips_a_break_against_the_trend_unless_the_trend_is_off() {
    let bars = market(WINTER, WINTER_OPEN, 0.1, -5.0, 12);
    assert!(ny(&bars, json!({})).is_empty());
    assert_eq!(ny(&bars, json!({ "trendLen": 0 }))[0].1, -1.0);
}

#[test]
fn ny_skips_weekends_and_stops_that_are_too_close() {
    assert!(ny(&market(WINTER, WINTER_OPEN, 0.1, 5.0, 13), json!({})).is_empty());
    assert!(ny(&market(WINTER, WINTER_OPEN, 0.1, 5.0, 12), json!({ "minStopPct": 6 })).is_empty());
}

#[test]
fn ny_asks_for_a_15_or_30_minute_chart() {
    let hourly = (0..60).map(|i| bar(WINTER + i * 60 * M, 1.0, 1.0, 1.0, 1.0, 1.0)).collect();
    let err = run(NY, hourly, json!({})).unwrap_err();
    assert!(err.message.contains("15- or 30-minute"), "{err}");
}

fn flat_volume(rows: &[[f64; 4]]) -> Vec<Ohlcv> {
    rows.iter().enumerate().map(|(i, &[o, h, l, c])| bar(i as i64 * M, o, h, l, c, 1.0)).collect()
}

// 2-bar swing low 97 at bar 2; the sweep at bar 7 (low 96.2, close back above 97).
const SWEEP: [[f64; 4]; 11] = [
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

fn ifvg_rows() -> Vec<[f64; 4]> {
    let mut rows = SWEEP.to_vec();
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

#[test]
fn ifvg_goes_long_on_the_retest() {
    let bars = flat_volume(&ifvg_rows());
    let out = run(IFVG, bars.clone(), json!({ "pivot": 2 })).unwrap();
    let t = out.target.as_ref().unwrap();
    assert_eq!(signals(t), [(12, 1.0), (16, 0.0)]);
    assert_eq!(t.sl[12], Some(96.2));
    near(t.tp[12].map(|v| v - 98.9), 2.0 * (98.9 - 96.2));
    assert_eq!(labels(&out), [(7, "Sweep"), (12, "Retest")]);
    assert_eq!(out.boxes.iter().map(|b| b.text.as_deref().unwrap_or("")).collect::<Vec<_>>(), ["SSL", "IFVG", "FVG", "", ""]);
    let r = backtest(&bars, t);
    assert_eq!(r.trades.len(), 1);
    assert_eq!((r.trades[0].side, r.trades[0].entry.price, r.trades[0].comment.as_str()), (Direction::Long, 98.9, "tp"));
}

#[test]
fn ifvg_puts_the_stop_at_the_far_edge_of_the_gap_when_asked() {
    let t = run(IFVG, flat_volume(&ifvg_rows()), json!({ "pivot": 2, "stop": "FVG edge" })).unwrap().target.unwrap();
    assert_eq!(t.sl[12], Some(97.6));
    near(t.tp[12].map(|v| v - 98.9), 2.0 * (98.9 - 97.6));
}

#[test]
fn ifvg_does_not_trade_without_the_inverted_gap() {
    let mut rows = ifvg_rows();
    rows[7][1] = 97.9; // the bar after the drop no longer leaves a bearish gap
    let t = run(IFVG, flat_volume(&rows), json!({ "pivot": 2 })).unwrap().target.unwrap();
    assert!(signals(&t).is_empty());
}

#[test]
fn retest_goes_long_with_the_stop_at_the_sweep() {
    let mut rows = SWEEP.to_vec();
    rows.extend([[99.3, 99.8, 99.0, 99.6], [99.6, 99.4, 98.1, 98.9], [98.9, 105.0, 98.6, 104.8]]);
    let t = run(RETEST, flat_volume(&rows), json!({ "pivot": 2 })).unwrap().target.unwrap();
    assert_eq!(signals(&t), [(12, 1.0), (13, 0.0)]);
    assert_eq!(t.sl[12], Some(96.2));
    near(t.tp[12], 98.9 + 2.0 * (98.9 - 96.2));
}

#[test]
fn retest_goes_short_once_a_close_inverts_the_gap() {
    let mut rows = SWEEP.to_vec();
    rows.extend([[99.3, 99.3, 97.0, 97.2], [97.2, 98.0, 97.1, 97.5]]);
    let t = run(RETEST, flat_volume(&rows), json!({ "pivot": 2 })).unwrap().target.unwrap();
    assert_eq!(signals(&t), [(12, -1.0)]);
    assert_eq!(t.sl[12], Some(98.2));
    near(t.tp[12], 97.5 - 2.0 * (98.2 - 97.5));
}
