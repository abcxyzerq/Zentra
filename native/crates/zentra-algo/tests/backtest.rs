//! Ported from desktop-algo-backtest.test.ts and desktop-strategy-props.test.ts.

mod common;

use common::*;
use serde_json::{Value, json};
use zentra_algo::backtest::{BacktestOptions, run_backtest};
use zentra_algo::properties::*;
use zentra_algo::reconcile::*;
use zentra_algo::script::*;
use zentra_core::Ohlcv;

const TICK: f64 = 0.00001;

fn want(side: WantSide, sl: f64, tp: f64) -> Want {
    Want { side, volume: 0.1, sl, tp, since: Some(0) }
}

fn held(side: Direction, sl: f64, tp: f64) -> Holding {
    Holding { side, volume: 0.1, sl, tp }
}

#[test]
fn plan_opens_closes_and_reverses() {
    use Direction::*;
    let open = |side| Action::Open { side, volume: 0.1, sl: 0.0, tp: 0.0 };
    assert_eq!(plan(None, want(WantSide::Long, 1.09, 0.0), TICK), vec![Action::Open { side: Long, volume: 0.1, sl: 1.09, tp: 0.0 }]);
    assert_eq!(plan(None, want(WantSide::Flat, 0.0, 0.0), TICK), vec![]);
    assert_eq!(plan(Some(held(Long, 0.0, 0.0)), want(WantSide::Flat, 0.0, 0.0), TICK), vec![Action::Close]);
    assert_eq!(plan(Some(held(Long, 0.0, 0.0)), want(WantSide::Short, 0.0, 0.0), TICK), vec![Action::Close, open(Short)]);
}

#[test]
fn plan_is_idempotent_and_only_moves_stops_while_held() {
    let h = Some(held(Direction::Long, 1.09, 1.2));
    assert_eq!(plan(h, want(WantSide::Long, 1.09, 1.2), TICK), vec![]);
    assert_eq!(plan(h, want(WantSide::Long, 1.09 + TICK / 4.0, 1.2), TICK), vec![]);
    assert_eq!(plan(h, want(WantSide::Long, 1.095, 1.2), TICK), vec![Action::Modify { sl: 1.095, tp: 1.2 }]);
}

fn target(signal: &[f64], volume: &[f64], sl: &[f64], tp: &[f64]) -> ScriptTarget {
    ScriptTarget { signal: opt(signal), volume: opt(volume), sl: opt(sl), tp: opt(tp), sized: None }
}

const N: f64 = f64::NAN;

#[test]
fn keeps_the_side_on_a_null_signal_and_the_entry_volume_while_held() {
    let t = target(&[1.0, N, N, 0.0], &[0.1, 0.5, 0.5, 0.5], &[1.0, 2.0, 3.0, 4.0], &[0.0; 4]);
    let w0 = want_at(&t, 0, None);
    let w1 = want_at(&t, 1, Some(w0));
    assert_eq!(w1, Want { side: WantSide::Long, volume: 0.1, sl: 2.0, tp: 0.0, since: Some(0) });
    assert_eq!(want_at(&t, 3, Some(w1)).side, WantSide::Flat);
    let gaps = target(&[1.0, N], &[0.1, 0.1], &[1.0, N], &[N, N]);
    let w = want_at(&gaps, 1, Some(want_at(&gaps, 0, None)));
    assert_eq!((w.sl, w.tp), (1.0, 0.0));
}

fn hourly(i: i64, open: f64, high: f64, low: f64, close: f64) -> Ohlcv {
    bar(i * H, open, high, low, close)
}

fn opts() -> BacktestOptions {
    BacktestOptions::new(eurusd())
}

#[test]
fn trades_a_decision_at_the_next_bar_open() {
    let bars = [hourly(0, 1.1, 1.101, 1.099, 1.1), hourly(1, 1.102, 1.103, 1.101, 1.102), hourly(2, 1.105, 1.106, 1.104, 1.105)];
    let r = run_backtest(&bars, &target(&[1.0, N, 0.0], &[0.1; 3], &[0.0; 3], &[0.0; 3]), &opts());
    assert_eq!(r.trades.len(), 1);
    assert_eq!((r.trades[0].entry.time, r.trades[0].entry.price), (H, 1.102));
    assert!(r.trades[0].exit.is_none());
}

#[test]
fn only_warms_up_before_the_start() {
    let bars: Vec<Ohlcv> = (0..6).map(|i| flat(i * H, 1.1)).collect();
    let t = target(&[1.0, N, N, N, -1.0, N], &[0.1; 6], &[0.0; 6], &[0.0; 6]);
    let r = run_backtest(&bars, &t, &BacktestOptions { start: Some(3 * H), ..opts() });
    assert_eq!(r.trades.len(), 1);
    assert_eq!((r.trades[0].side, r.trades[0].entry.time), (Direction::Short, 5 * H));
    assert_eq!(r.equity.len(), 3);
    assert_eq!(r.equity_time, vec![3 * H, 4 * H, 5 * H]);
}

#[test]
fn takes_the_stop_when_both_levels_are_hit() {
    let bars = [hourly(0, 1.1, 1.1, 1.1, 1.1), hourly(1, 1.1, 1.1, 1.1, 1.1), hourly(2, 1.1, 1.12, 1.08, 1.1)];
    let r = run_backtest(&bars, &target(&[1.0, N, N], &[0.1; 3], &[1.09; 3], &[1.11; 3]), &opts());
    assert_eq!(r.trades[0].exit.map(|e| e.price), Some(1.09));
    assert_eq!(r.trades[0].comment, "sl");
    assert_eq!(r.stats.losses, 1);
    assert_eq!(r.executions.iter().map(|e| e.entry).collect::<Vec<_>>(), vec![true, false]);
}

#[test]
fn stays_flat_after_a_stop_until_the_next_signal() {
    let mut bars: Vec<Ohlcv> = (0..7).map(|i| flat(i * H, 1.1)).collect();
    bars[2] = hourly(2, 1.1, 1.1, 1.08, 1.09);
    let t = target(&[1.0, N, N, N, 1.0, N, N], &[0.1; 7], &[1.09; 7], &[N; 7]);
    let r = run_backtest(&bars, &t, &opts());
    let got: Vec<(i64, &str)> = r.trades.iter().map(|t| (t.entry.time, if t.exit.is_some() { t.comment.as_str() } else { "open" })).collect();
    assert_eq!(got, vec![(H, "sl"), (5 * H, "open")]);
}

#[test]
fn runs_a_script_strategy_end_to_end() {
    let closes = [1.0, 1.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0, 1.0, 1.0];
    let bars: Vec<Ohlcv> = closes.iter().enumerate().map(|(i, &c)| flat(i as i64 * H, c)).collect();
    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        let (data, ta) = (cx.data, cx.ta);
        cx.strategy("Cross", None, Some(0.2));
        let up = ta.crossover(&data.close, 1.5);
        let down = ta.crossunder(&data.close, 2.5);
        let signal: Vec<Option<f64>> = (0..data.close.len()).map(|i| if up[i] { Some(1.0) } else if down[i] { Some(-1.0) } else { None }).collect();
        cx.target(&signal, TargetOptions::default())
    };
    let out = run(&script, &bars, &[]).unwrap();
    assert_eq!(out.strategy, Some(0.2));
    let r = run_backtest(&bars, &out.target.unwrap(), &BacktestOptions::new(spec("X", 2, 0.01, 1.0)));
    let got: Vec<(Direction, f64, f64)> = r.trades.iter().map(|t| (t.side, t.entry.price, t.qty)).collect();
    assert_eq!(got, vec![(Direction::Long, 3.0, 0.2), (Direction::Short, 1.0, 0.2)]);
}

fn inputs(v: Value) -> Inputs {
    v.as_object().cloned().unwrap()
}

fn props(f: impl FnOnce(&mut StrategyProps)) -> StrategyProps {
    let mut p = StrategyProps::default();
    f(&mut p);
    p
}

#[test]
fn lists_the_properties() {
    let schema = strategy_prop_schema(0.3);
    let keys: Vec<&str> = schema.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["initial_capital", "order_size", "order_size_type", "pyramiding", "leverage", "spread_type", "spread", "commission", "commission_type", "slippage"]);
    assert_eq!(schema[1].defval, json!(0.3));
    assert_eq!(strategy_props(&Inputs::new(), 0.3), props(|p| p.size = 0.3));
}

#[test]
fn reads_saved_values_and_drops_ones_out_of_range() {
    let p = strategy_props(&inputs(json!({"initial_capital": 5000, "order_size_type": "% risk", "pyramiding": 3, "spread_type": "Fixed", "spread": 12, "commission": -1, "slippage": 2})), 0.1);
    assert_eq!((p.capital, p.sizing, p.pyramiding, p.spread, p.commission, p.slippage), (5000.0, Sizing::Risk, 3, Some(12.0), 0.0, 2.0));
    let p = strategy_props(&inputs(json!({"initial_capital": 0, "pyramiding": 0, "order_size_type": "bogus"})), 0.1);
    assert_eq!((p.capital, p.pyramiding, p.sizing), (10_000.0, 1, Sizing::Lots));
}

#[test]
fn sizes_by_lots_equity_or_risk() {
    let s = eurusd();
    let xau = spec("XAUUSD", 2, 0.01, 1.0);
    let size = |sizing, size, leverage| props(|p| (p.sizing, p.size, p.leverage) = (sizing, size, leverage));
    let v = |p: &StrategyProps, spec: &zentra_trading::paper::PaperSpec, equity, entry, sl| order_volume(p, spec, equity, entry, sl);
    assert_eq!(v(&size(Sizing::Lots, 0.25, 100.0), &s, 10_000.0, 1.1, 0.0), Ok(0.25));
    assert_eq!(v(&size(Sizing::Equity, 10.0, 100.0), &s, 10_000.0, 1.1, 0.0), Ok(0.9));
    assert!(v(&size(Sizing::Equity, 10.0, 1.0), &s, 10_000.0, 1.1, 0.0).unwrap_err().contains("smallest"));
    assert_eq!(v(&size(Sizing::Equity, 100.0, 1.0), &s, 100_000.0, 1.1, 0.0), Ok(0.9));
    assert_eq!(v(&size(Sizing::Equity, 1.0, 100.0), &xau, 10_000.0, 3730.0, 0.0), Ok(0.02));
    let risk = size(Sizing::Risk, 1.0, 100.0);
    assert_eq!(v(&risk, &s, 10_000.0, 1.1, 1.0995), Ok(2.0));
    assert_eq!(v(&risk, &xau, 10_000.0, 3730.0, 3720.0), Ok(0.1));
    assert!(v(&risk, &s, 10_000.0, 1.1, 0.0).unwrap_err().contains("stop loss"));
    assert!(v(&risk, &s, 10_000.0, 1.1, 1.1).unwrap_err().contains("away from the entry"));
}

fn spread_spec() -> zentra_trading::paper::PaperSpec {
    let mut s = eurusd();
    s.spread = 0.0001;
    s
}

fn unsized_target(signal: &[f64], sl: &[f64]) -> ScriptTarget {
    let n = signal.len();
    ScriptTarget { signal: opt(signal), volume: some(&vec![0.1; n]), sl: if sl.is_empty() { vec![None; n] } else { opt(sl) }, tp: vec![None; n], sized: Some(false) }
}

fn with(p: StrategyProps) -> BacktestOptions {
    BacktestOptions { props: Some(p), ..BacktestOptions::new(spread_spec()) }
}

fn flats(n: i64) -> Vec<Ohlcv> {
    (0..n).map(|i| flat(i * H, 1.1)).collect()
}

#[test]
fn starts_from_the_capital_and_keeps_a_script_volume() {
    let r = run_backtest(&flats(4), &unsized_target(&[1.0, N, N, N], &[]), &with(props(|p| (p.capital, p.size) = (2000.0, 0.4))));
    assert_eq!(r.state.initial_capital, 2000.0);
    assert_eq!(r.trades[0].qty, 0.4);
    let t = ScriptTarget { volume: some(&[0.7; 3]), sized: Some(true), ..unsized_target(&[1.0, N, N], &[]) };
    assert_eq!(run_backtest(&flats(3), &t, &with(props(|p| p.size = 0.4))).trades[0].qty, 0.7);
}

#[test]
fn fills_at_a_fixed_spread_and_slips_market_fills_and_stops() {
    let bars = [hourly(0, 1.1, 1.1, 1.1, 1.1), hourly(1, 1.1, 1.1, 1.1, 1.1), hourly(2, 1.1, 1.1, 1.09, 1.095)];
    let r = run_backtest(&bars, &unsized_target(&[1.0, N, N], &[1.095; 3]), &with(props(|p| (p.spread, p.slippage) = (Some(20.0), 3.0))));
    close(r.trades[0].entry.price, 1.10023, 5e-6);
    close(r.trades[0].exit.unwrap().price, 1.09497, 5e-6);
}

#[test]
fn charges_commission_on_both_sides() {
    let bars = flats(4);
    let t = unsized_target(&[1.0, N, 0.0, N], &[]);
    let fee = |commission, kind| with(props(|p| (p.size, p.commission, p.commission_type) = (1.0, commission, kind)));
    let base = run_backtest(&bars, &t, &fee(0.0, CommissionType::Lot)).trades[0].pnl;
    close(run_backtest(&bars, &t, &fee(3.5, CommissionType::Lot)).trades[0].pnl, base - 7.0, 1e-6);
    close(run_backtest(&bars, &t, &fee(2.0, CommissionType::Order)).trades[0].pnl, base - 4.0, 1e-6);
    let mut percent = fee(0.01, CommissionType::Percent);
    percent.spec.spread = 0.0;
    close(run_backtest(&bars, &t, &percent).trades[0].pnl, -22.0, 1e-6);
    close(run_backtest(&bars, &t, &fee(3.5, CommissionType::Lot)).costs, 7.0, 1e-6);
}

#[test]
fn pyramids_up_to_the_limit_and_a_reverse_closes_all() {
    let t = unsized_target(&[1.0, 1.0, 1.0, N, -1.0, N, N], &[]);
    let r = run_backtest(&flats(7), &t, &with(props(|p| p.pyramiding = 2)));
    let longs: Vec<_> = r.trades.iter().filter(|t| t.side == Direction::Long).collect();
    assert_eq!(longs.iter().map(|t| t.entry.time).collect::<Vec<_>>(), vec![H, 2 * H]);
    assert!(longs.iter().all(|t| t.exit.map(|e| e.time) == Some(5 * H)));
    assert_eq!(r.trades.iter().filter(|t| t.side == Direction::Short).count(), 1);
    let one = run_backtest(&flats(7), &t, &BacktestOptions::new(spread_spec()));
    assert_eq!(one.trades.iter().filter(|t| t.side == Direction::Long).count(), 1);
}

#[test]
fn refuses_a_risk_sized_entry_without_a_stop() {
    let r = run_backtest(&flats(3), &unsized_target(&[1.0, N, N], &[]), &with(props(|p| (p.sizing, p.size) = (Sizing::Risk, 1.0))));
    assert!(r.trades.is_empty());
    assert!(r.refused[0].reason.contains("stop loss"));
}

#[test]
fn marks_a_target_sized_only_when_it_got_a_volume() {
    let script = |volume: Option<f64>| {
        move |cx: &mut ScriptRun| -> Result<(), ScriptError> {
            cx.strategy("S", None, None);
            let volume = volume.map(|v| vec![Some(v); cx.data.bars.len()]);
            cx.target(&[Some(1.0), None, None], TargetOptions { volume, ..TargetOptions::default() })
        }
    };
    assert_eq!(run(&script(None), &flats(3), &[]).unwrap().target.unwrap().sized, Some(false));
    assert_eq!(run(&script(Some(0.5)), &flats(3), &[]).unwrap().target.unwrap().sized, Some(true));
}

#[test]
fn shared_properties_come_from_the_save_or_the_first_picked_strategy() {
    assert_eq!(Value::Object(shared_props(Some(&json!({"capital": 5000})), &json!({"a": {"props": {"capital": 1}}}), &["a"])), json!({"capital": 5000}));
    let legacy = json!({"a": {}, "b": {"props": {}}, "c": {"props": {"capital": 2000, "leverage": 50}}, "d": {"props": {"capital": 9}}});
    assert_eq!(Value::Object(shared_props(None, &legacy, &["x", "a", "b", "c", "d"])), json!({"capital": 2000, "leverage": 50}));
    assert!(shared_props(Some(&Value::Null), &json!({}), &["a"]).is_empty());
    assert!(shared_props(Some(&json!([1])), &json!({"a": {"props": []}}), &["a"]).is_empty());
}
