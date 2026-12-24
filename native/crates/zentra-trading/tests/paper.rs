//! Numbers from reference/desktop-tests: desktop-paper, desktop-paper-round and the excursion
//! case of desktop-backtest-redesign.

use zentra_core::Ohlcv;
use zentra_trading::paper::*;

const H: i64 = 3_600_000;
// 2026-01-06 10:00 UTC, a Tuesday.
const T0: i64 = 1_767_693_600_000;

fn spec() -> PaperSpec {
    PaperSpec {
        symbol: "EURUSD".into(),
        digits: 5,
        tick_size: 0.00001,
        tick_value_profit: 1.0,
        tick_value_loss: 1.0,
        volume_min: 0.01,
        volume_max: 100.0,
        volume_step: 0.01,
        currency_profit: "USD".into(),
        spread: 0.0001,
    }
}

fn bar(i: f64, open: f64, high: f64, low: f64, close: f64) -> Ohlcv {
    Ohlcv { time_ms: T0 + (i * H as f64) as i64, open, high, low, close, volume: 1.0 }
}

fn account(balance: f64, prop: bool) -> PaperAccount {
    let mut a = PaperAccount::new(PaperOptions { balance, prop, ..Default::default() });
    a.set_spec(spec());
    a.bar("EURUSD", &bar(0.0, 1.1, 1.1, 1.1, 1.1));
    a
}

fn order(kind: OrderType, volume: f64, price: f64, sl: f64, tp: f64) -> OrderRequest {
    OrderRequest { price: (price > 0.0).then_some(price), sl, tp, ..OrderRequest::new("EURUSD", kind, volume) }
}

fn close(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() < eps, "{a} != {b}");
}

#[test]
fn buys_at_the_ask_and_closes_at_the_target() {
    let mut a = account(10_000.0, false);
    let r = a.place(&order(OrderType::Buy, 1.0, 0.0, 1.09, 1.102)).unwrap();
    close(r.price, 1.1001, 1e-6);
    a.bar("EURUSD", &bar(1.0, 1.1, 1.103, 1.0995, 1.1025));
    assert!(a.positions.is_empty());
    let t = &a.history[0];
    assert_eq!((t.reason, t.exit, t.profit, a.balance), (ExitReason::Tp, 1.102, 190.0, 10_190.0));
}

#[test]
fn quotes_the_ask_with_the_spread_even_when_the_price_came_first() {
    let mut a = PaperAccount::new(PaperOptions { balance: 1000.0, ..Default::default() });
    a.bar("EURUSD", &bar(0.0, 1.1, 1.1, 1.1, 1.1));
    a.set_spec(spec());
    close(a.quote("eurusd").unwrap().ask, 1.1001, 1e-9);
}

#[test]
fn takes_the_stop_when_one_bar_reaches_both() {
    let mut a = account(10_000.0, false);
    a.place(&order(OrderType::Buy, 1.0, 0.0, 1.099, 1.101)).unwrap();
    a.bar("EURUSD", &bar(1.0, 1.1, 1.102, 1.098, 1.1));
    assert_eq!((a.history[0].reason, a.history[0].profit), (ExitReason::Sl, -110.0));
}

#[test]
fn an_order_filled_inside_a_bar_exits_at_its_target() {
    let mut a = account(10_000.0, false);
    a.place(&order(OrderType::BuyLimit, 1.0, 1.09, 0.0, 1.095)).unwrap();
    a.bar("EURUSD", &bar(1.0, 1.1, 1.11, 1.085, 1.1));
    let t = &a.history[0];
    assert_eq!((t.reason, t.entry, t.exit, t.profit), (ExitReason::Tp, 1.09, 1.095, 500.0));
}

#[test]
fn a_sell_stop_fills_on_the_bid_and_a_short_exits_on_the_ask() {
    let mut a = account(10_000.0, false);
    a.place(&order(OrderType::SellStop, 0.5, 1.099, 0.0, 1.098)).unwrap();
    assert_eq!(a.orders.len(), 1);
    a.bar("EURUSD", &bar(1.0, 1.1, 1.1, 1.0989, 1.099));
    assert_eq!(a.positions.len(), 1);
    a.bar("EURUSD", &bar(2.0, 1.099, 1.099, 1.0979, 1.0985));
    assert_eq!((a.history[0].reason, a.history[0].profit), (ExitReason::Tp, 50.0));
}

#[test]
fn a_tick_update_only_adds_the_prices_traded_since() {
    let mut a = account(10_000.0, false);
    a.bar("EURUSD", &bar(1.0, 1.1, 1.1, 1.095, 1.1));
    a.place(&order(OrderType::Buy, 1.0, 0.0, 1.096, 0.0)).unwrap();
    a.bar("EURUSD", &bar(1.0, 1.1, 1.1005, 1.095, 1.1003));
    assert_eq!(a.positions.len(), 1);
    a.bar("EURUSD", &bar(1.0, 1.1, 1.1005, 1.0955, 1.0957));
    assert_eq!(a.history[0].reason, ExitReason::Sl);
}

#[test]
fn rejects_wrong_stops_and_orders_beyond_the_margin() {
    let mut a = account(1_000.0, false);
    assert!(a.place(&order(OrderType::Buy, 0.01, 0.0, 1.2, 0.0)).unwrap_err().contains("below the entry"));
    assert!(a.place(&order(OrderType::Buy, 1.0, 0.0, 0.0, 0.0)).unwrap_err().contains("free margin"));
    assert!(a.place(&order(OrderType::Buy, 0.5, 0.0, 0.0, 0.0)).is_ok());
}

#[test]
fn reports_win_rate_profit_factor_expectancy_and_drawdown() {
    let mut a = account(10_000.0, false);
    for (tp, sl, high, low, i) in [(1.1021, 1.09, 1.1021, 1.1, 1.0), (1.12, 1.0991, 1.1001, 1.0991, 2.0), (1.1011, 1.09, 1.1011, 1.1, 3.0)] {
        a.place(&order(OrderType::Buy, 1.0, 0.0, sl, tp)).unwrap();
        a.bar("EURUSD", &bar(i, 1.1001, high, low, 1.1));
        a.bar("EURUSD", &bar(i + 0.5, 1.1, 1.1, 1.1, 1.1));
    }
    let s = a.stats();
    assert_eq!(s.trades, 3);
    close(s.win_rate.unwrap(), 66.67, 0.01);
    close(s.profit_factor.unwrap(), 3.0, 1e-6);
    close(s.expectancy.unwrap(), 66.67, 0.01);
    close(s.max_drawdown, 100.0, 1e-6);
}

#[test]
fn the_daily_floor_closes_the_account() {
    let mut a = account(10_000.0, true);
    a.place(&order(OrderType::Buy, 2.0, 0.0, 0.0, 0.0)).unwrap();
    a.bar("EURUSD", &bar(1.0, 1.1, 1.1, 1.0971, 1.0995));
    assert!(a.trade_blocked().contains("daily loss"));
    assert!(a.positions.is_empty());
    assert!(a.place(&order(OrderType::Buy, 0.01, 0.0, 0.0, 0.0)).unwrap_err().contains("closed"));
}

#[test]
fn a_hedge_is_valued_at_one_price_at_a_time() {
    let mut a = account(10_000.0, true);
    a.place(&order(OrderType::Sell, 2.0, 0.0, 0.0, 0.0)).unwrap();
    a.place(&order(OrderType::Buy, 2.0, 0.0, 0.0, 0.0)).unwrap();
    a.bar("EURUSD", &bar(1.0, 1.1, 1.12, 1.08, 1.1));
    assert_eq!(a.trade_blocked(), "");
    close(a.equity(), 9_960.0, 1e-6);
}

#[test]
fn the_next_days_floor_rises_with_the_profit() {
    let mut a = account(10_000.0, true);
    a.place(&order(OrderType::Buy, 1.0, 0.0, 0.0, 1.1101)).unwrap();
    a.bar("EURUSD", &bar(1.0, 1.1, 1.111, 1.1, 1.11));
    assert_eq!(a.prop_status().daily_floor, 9_500.0);
    a.bar("EURUSD", &bar(30.0, 1.11, 1.11, 1.11, 1.11));
    close(a.prop_status().daily_floor, 11_000.0 * 0.95, 1e-6);
    assert_eq!(a.prop_status().overall_floor, 9_000.0);
}

#[test]
fn warns_about_conduct() {
    let mut a = account(100_000.0, true);
    a.place(&order(OrderType::BuyStop, 0.1, 1.101, 0.0, 0.0)).unwrap();
    a.place(&order(OrderType::SellStop, 0.1, 1.099, 0.0, 0.0)).unwrap();
    for _ in 0..4 {
        let t = a.place(&order(OrderType::Buy, 0.1, 0.0, 0.0, 0.0)).unwrap().order;
        a.close_position(t).unwrap();
    }
    a.place(&order(OrderType::Buy, 1.0, 0.0, 0.0, 0.0)).unwrap();
    let text: String = a.prop_status().warnings.into_iter().map(|w| w.text).collect();
    for part in ["News bracketing", "Tick scalping", "Unusual lot size", "Request spam"] {
        assert!(text.contains(part), "{part} missing in {text}");
    }
}

#[test]
fn the_day_turns_at_17_00_new_york() {
    let at = |m, d, h: i64, min: i64| (days_from_civil(2026, m, d) * 24 + h) * H + min * 60_000;
    assert_eq!(server_day(at(7, 1, 20, 59)), "2026-07-01");
    assert_eq!(server_day(at(7, 1, 21, 0)), "2026-07-02");
    assert_eq!(server_day(at(1, 6, 22, 0)), "2026-01-07");
    // Daylight saving starts on 8 March 2026 and ends on 1 November 2026.
    assert_eq!(server_day(at(3, 8, 21, 0)), "2026-03-09");
    assert_eq!(server_day(at(11, 1, 21, 0)), "2026-11-01");
}

#[test]
fn tracks_excursions_and_holding_bars() {
    let mut a = PaperAccount::new(PaperOptions::default());
    a.set_spec(PaperSpec { symbol: "BTCUSD".into(), digits: 2, tick_size: 1.0, spread: 0.0, ..spec() });
    a.bar("BTCUSD", &bar(0.0, 100.0, 100.0, 100.0, 100.0));
    a.place(&OrderRequest { sl: 85.0, tp: 130.0, ..OrderRequest::new("BTCUSD", OrderType::Buy, 2.0) }).unwrap();
    a.bar("BTCUSD", &bar(1.0, 100.0, 112.0, 92.0, 105.0));
    a.bar("BTCUSD", &bar(2.0, 105.0, 120.0, 104.0, 110.0));
    let ticket = a.positions[0].ticket;
    a.close_position(ticket).unwrap();
    let t = &a.history[0];
    assert_eq!((t.profit, t.mfe, t.mae, t.bars), (20.0, 40.0, -16.0, 2));
}

/// Decimal rounding, halves away from zero, worked on the exact digits of the binary value.
fn oracle(v: f64, digits: usize) -> f64 {
    if !v.is_finite() {
        return v;
    }
    let exact = format!("{:.80}", v.abs());
    let (int, frac) = exact.split_once('.').unwrap();
    let mut kept: Vec<u8> = int.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes()[digits] >= b'5' {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let point = kept.len() - digits;
    let mut s = String::from_utf8(kept).unwrap();
    s.insert(point, '.');
    let r: f64 = s.parse().unwrap();
    if v < 0.0 { -r } else { r }
}

#[test]
fn rounding_matches_decimal_rounding() {
    let mut values = vec![0.0, -0.0, 1.005, 1.255, 0.285, -0.025, 2.675, 1e14 + 0.125, 123456.785, -987.645, f64::NAN, f64::INFINITY, 0.125, -0.375];
    let mut seed: u64 = 7;
    let mut rnd = || {
        seed = seed * 16807 % 2_147_483_647;
        seed as f64 / 2_147_483_647.0
    };
    for _ in 0..50_000 {
        let k = ((rnd() - 0.5) * 2_000_000.0).floor();
        values.push(k / 1000.0);
        values.push((k + 0.5) / 100.0);
        values.push(k / 1000.0 + (rnd() - 0.5) * 1e-9);
        values.push((rnd() - 0.5) * 10f64.powi((rnd() * 12.0).floor() as i32));
    }
    for digits in [0u32, 2, 5] {
        for &v in &values {
            let (got, want) = (round(v, digits), oracle(v, digits as usize));
            assert!(got.to_bits() == want.to_bits() || (got.is_nan() && want.is_nan()), "{v} to {digits}: {got} != {want}");
        }
    }
}
