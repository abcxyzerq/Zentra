//! Checks for the Phase 6A/6B review (gemini-review-phase6ab.md). Section numbers match the
//! report. Every test states the behaviour that is expected; each one failed when the report
//! was written.
//!
//! `zentra-app` has no library target, so the modules are included by path.
#![allow(dead_code)]

#[path = "../src/demo_data.rs"]
mod demo_data;
#[path = "../src/icons.rs"]
mod icons;
#[path = "../src/feed.rs"]
mod feed;
#[path = "../src/mt5_sub.rs"]
mod mt5_sub;
#[path = "../src/state.rs"]
mod state;
#[path = "../src/theme.rs"]
mod theme;

use feed::{FeedCommand, FeedEvent};
use state::{App, Message, TIMEFRAMES};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use zentra_backend::mt5_client::{FeedBar, Mt5Status, FeedSymbol};
use zentra_chart::ChartInteraction;

/// 2026-01-05 00:00 UTC
const T0: i64 = 1_767_571_200_000;

fn send(app: &mut App, ev: FeedEvent) {
    let _ = app.update(Message::Feed(ev));
}

fn status(connected: bool) -> FeedEvent {
    FeedEvent::Status(Mt5Status { terminal_connected: connected, hello: None, ops: vec![] })
}

fn bar(i: i64) -> FeedBar {
    let p = 1.0 + i as f64 * 0.001;
    FeedBar { time_ms: T0 + i * 3_600_000, open: p, high: p + 0.0005, low: p - 0.0005, close: p, volume: 1.0 }
}

fn bars(symbol: &str, n: i64) -> FeedEvent {
    FeedEvent::Bars { symbol: symbol.into(), tf: "60".into(), bars: (0..n).map(bar).collect() }
}

fn connected() -> (App, UnboundedReceiver<FeedCommand>) {
    let mut app = App::new_for_test();
    let (tx, rx) = unbounded_channel();
    send(&mut app, FeedEvent::Connected(tx));
    send(&mut app, status(true));
    (app, rx)
}

#[test]
fn s1_2_a_symbol_is_requested_with_its_exact_name() {
    let (mut app, mut rx) = connected();
    send(
        &mut app,
        FeedEvent::Symbols(vec![FeedSymbol {
            name: "EURUSDm".into(),
            description: None,
            kind: None,
            digits: 5,
            point: 0.00001,
            contract_size: None,
            volume_min: None,
            volume_max: None,
            volume_step: None,
        }]),
    );
    while rx.try_recv().is_ok() {}
    let _ = app.update(Message::SelectSymbol("EURUSDm".into()));
    match rx.try_recv() {
        Ok(FeedCommand::LoadBars { symbol, .. }) => assert_eq!(symbol, "EURUSDm"),
        other => panic!("expected LoadBars, got {other:?}"),
    }
}

#[test]
fn s2_1_a_real_price_is_never_added_to_invented_bars() {
    let (mut app, _rx) = connected();
    send(&mut app, FeedEvent::LiveBar { symbol: "EURUSD".into(), tf: "60".into(), bar: bar(1) });
    let invented = app.engine.visible_bars().iter().filter(|b| b.time_ms < T0).count();
    let real = app.engine.visible_bars().iter().filter(|b| b.time_ms >= T0).count();
    assert!(invented == 0 || real == 0, "{invented} invented bars and {real} real bar in one chart");
}

#[test]
fn s2_2_bars_are_never_shown_under_the_name_of_another_symbol() {
    let (mut app, _rx) = connected();
    send(&mut app, bars("EURUSD", 100));
    let _ = app.update(Message::SelectSymbol("XAUUSD".into()));
    send(&mut app, FeedEvent::BarsFailed { symbol: "XAUUSD".into(), tf: "60".into(), error: "unknown-symbol".into() });
    let mislabelled = app.engine.symbol.ticker == "XAUUSD" && !app.engine.visible_bars().is_empty();
    assert!(!mislabelled, "XAUUSD is shown with the {} bars of EURUSD", app.engine.visible_bars().len());
}

#[test]
fn s2_4_real_bars_are_not_called_demo_after_a_disconnect() {
    let (mut app, _rx) = connected();
    send(&mut app, bars("EURUSD", 100));
    send(&mut app, status(false));
    assert!(!app.using_demo);
}

#[test]
fn s5_1_a_live_price_keeps_all_bars_on_screen_in_range() {
    let (mut app, _rx) = connected();
    send(&mut app, bars("EURUSD", 400));
    let _ = app.update(Message::Chart(ChartInteraction::FitContent { plot_width: 1800.0 }));
    send(&mut app, FeedEvent::LiveBar { symbol: "EURUSD".into(), tf: "60".into(), bar: bar(399) });
    let (from, _) = app.engine.time_scale.visible_range(400, 1800.0);
    let low = app.engine.visible_bars()[from].low;
    let min = app.engine.price_scales["main"].min;
    assert!(min <= low, "the axis starts at {min}, but a bar on screen reaches {low}");
}

#[test]
fn s5_8_the_button_of_the_active_timeframe_can_be_highlighted() {
    let mut app = App::new_for_test();
    for (value, _) in TIMEFRAMES {
        let _ = app.update(Message::SelectTimeframe((*value).into()));
        assert_eq!(app.engine.timeframe, *value);
    }
}
