//! Ports of reference/desktop-tests (trade-*, order-bar, one-click-ticket, price-alerts,
//! fill-sound, live-spread, tag-stack, telegram-bot, replay-account, relay) and the money rules.
//! No test reaches a terminal: requests are answered by `answer_ok` / `Failure` in this process.

use serde_json::{Value, json};
use zentra_core::Ohlcv;
use zentra_journal::time::utc;
use zentra_trading::alerts::{Alerts, round_price};
use zentra_trading::events::{FillKind, Watcher, audible_range, fill_kind, fill_notices};
use zentra_trading::feed::{self, Account, DealPages, Feed, Order, Position, Snapshot, Spec};
use zentra_trading::guard::{DayTracker, GuardOrder, GuardSettings, GuardState, GuardStore, guard_check, server_day_start, trading_result};
use zentra_trading::lines::{self, Change, InitialStops, Overrides, Role, Row, entry_value, exit_value, move_level, stack_tags, trade_levels};
use zentra_trading::news::{Calendar, NewsEvent, news_near, parse_calendar, symbol_currencies};
use zentra_trading::paper::{OrderType, Side, server_day};
use zentra_trading::replay::{ReplayChart, ReplaySettings, Replays};
use zentra_trading::route::*;
use zentra_trading::settings::{LineValues, TradeDisplay};
use zentra_trading::sizing::{Mode, Problem, Sizing, position_size};
use zentra_trading::telegram::*;
use zentra_trading::ticket::*;

const HOUR: i64 = 3_600_000;
/// Wednesday 2026-12-02 13:30 UTC, 08:30 in New York.
const NOW: i64 = 1_796_218_200_000;

fn gold() -> Spec {
    Spec { symbol: "XAUUSD".into(), digits: 2, tick_size: 0.01, tick_value_loss: 0.01, tick_value_profit: 0.01, volume_min: 0.01, volume_max: 100.0, volume_step: 0.01, stops_level: 0.0, bid: 4116.07, ask: 4116.37, currency_profit: "USD".into() }
}

fn eurusd() -> Spec {
    Spec { symbol: "EURUSD".into(), digits: 5, tick_size: 0.00001, tick_value_loss: 1.0, tick_value_profit: 1.0, bid: 1.1, ask: 1.1002, ..gold() }
}

fn snap() -> Snapshot {
    Snapshot {
        account: Account { login: 7, server: "Firm-Demo".into(), currency: "USD".into(), mode: "demo".into(), balance: 10_000.0, equity: 10_000.0, free_margin: 10_000.0, leverage: 100.0, trade_allowed: true, ..Default::default() },
        positions: vec![],
        orders: vec![],
    }
}

fn position(ticket: i64, symbol: &str, side: &str) -> Position {
    Position { ticket, symbol: symbol.into(), digits: 5, side: side.into(), volume: 1.0, price: 1.1, current: 1.1, ..Default::default() }
}

struct World {
    router: Router,
    snapshot: Snapshot,
    spec: Spec,
    guards: GuardSettings,
    day_ref: Option<f64>,
    news: Option<Vec<NewsEvent>>,
    replaying: bool,
}

impl World {
    fn new() -> World {
        World { router: Router::default(), snapshot: snap(), spec: eurusd(), guards: GuardSettings::default(), day_ref: Some(10_000.0), news: Some(vec![]), replaying: false }
    }

    fn ctx(&self) -> Context<'_> {
        Context { router: &self.router, chart_replaying: self.replaying, snapshot: Some(&self.snapshot), spec: Some(&self.spec), guards: Some(&self.guards), day_ref: self.day_ref, news: self.news.as_deref(), zone: utc }
    }
}

fn buy(volume: f64) -> Op {
    Op::Place { symbol: "EURUSD".into(), kind: OrderType::Buy, volume, price: None, sl: None, tp: None }
}

fn send(g: &mut Gate, w: &World, op: Op, t: i64) -> LiveOrder {
    assert!(matches!(g.press(&w.ctx(), 1, op.clone(), t, false), Press::Armed));
    match g.press(&w.ctx(), 1, op, t + 500, false) {
        Press::Send(Dispatch::Live(o)) => o,
        other => panic!("expected a live order, got {other:?}"),
    }
}

fn stop_at(ticket: i64, sl: f64) -> Change {
    Change { ticket, pending: false, price: 1.1, sl, tp: 0.0 }
}

fn answer_ok() -> Value {
    json!({"retcode": 10009, "order": 5, "deal": 5, "price": 1.1002, "volume": 0.1})
}

fn fail(code: &str, message: &str) -> Failure {
    Failure { code: code.into(), message: message.into() }
}

// ── the gate: two presses ──

#[test]
fn one_press_never_sends_and_a_double_click_or_held_key_never_confirms() {
    let w = World::new();
    let mut g = Gate::new();
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW, false), Press::Armed));
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 100, false), Press::Ignored));
    for t in [200, 300, 400, 500] {
        assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + t, false), Press::Ignored), "run of fast clicks at {t}");
    }
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 2_000, true), Press::Ignored));
    assert!(g.sent().is_empty());
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 2_000, false), Press::Send(Dispatch::Live(_))));
    assert_eq!(g.sent(), [NOW + 2_000]);
}

#[test]
fn a_confirmation_runs_out_is_taken_back_by_edits_and_follows_the_order() {
    let w = World::new();
    let mut g = Gate::new();
    g.press(&w.ctx(), 1, buy(0.1), NOW, false);
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + CONFIRM_MS, false), Press::Armed));
    g.disarm(1);
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 7_000, false), Press::Armed));
    // Another side switches instead of sending.
    let sell = Op::Place { symbol: "EURUSD".into(), kind: OrderType::Sell, volume: 0.1, price: None, sl: None, tp: None };
    assert!(matches!(g.press(&w.ctx(), 1, sell, NOW + 8_000, false), Press::Armed));
}

#[test]
fn a_confirming_press_lands_only_on_the_account_the_first_armed() {
    let mut w = World::new();
    let mut g = Gate::new();
    w.router.set_replay(1, Some(3));
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW, false), Press::Armed));
    w.router.set_replay(1, None);
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 500, false), Press::Armed), "the replay ended: ask again");
    w.snapshot.account.login = 8;
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 1_000, false), Press::Armed), "another login: ask again");
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 1_500, false), Press::Send(Dispatch::Live(o)) if o.account() == "8@Firm-Demo"));
}

#[test]
fn a_replay_tab_or_chart_can_only_reach_the_demo_account() {
    let mut w = World::new();
    let mut g = Gate::new();
    w.router.set_replay(1, Some(3));
    let close = Op::Close { ticket: 1 };
    w.snapshot.positions = vec![position(1, "EURUSD", "buy")];
    for (i, op) in [buy(0.1), close].into_iter().enumerate() {
        let t = NOW + i as i64 * 10_000;
        g.press(&w.ctx(), 1, op.clone(), t, false);
        assert!(matches!(g.press(&w.ctx(), 1, op, t + 500, false), Press::Send(Dispatch::Paper(p)) if p.session() == 3));
    }
    assert!(matches!(g.drag(&w.ctx(), 1, &stop_at(1, 1.0), NOW + 30_000), Press::Send(Dispatch::Paper(_))));
    assert!(g.sent().is_empty());
    // A chart still showing a replay on a tab the router does not know refuses; it never goes live.
    w.router.set_replay(1, None);
    w.replaying = true;
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 40_000, false), Press::Refused(_)));
    assert!(matches!(g.drag(&w.ctx(), 1, &stop_at(1, 1.0), NOW + 40_000), Press::Refused(_)));
}

#[test]
fn an_order_is_refused_without_a_fresh_spec_tick_value_or_valid_levels() {
    let mut w = World::new();
    let g = Gate::new();
    let why = |g: &Gate, w: &World, op: &Op| g.refusal(&w.ctx(), 1, op, NOW);
    assert_eq!(why(&g, &w, &buy(0.1)), None);
    assert!(why(&g, &w, &buy(0.015)).unwrap().contains("steps"));
    assert!(why(&g, &w, &buy(101.0)).is_some());
    assert!(why(&g, &w, &buy(f64::NAN)).is_some());
    let level = |sl, tp| Op::Place { symbol: "EURUSD".into(), kind: OrderType::Buy, volume: 0.1, price: None, sl, tp };
    assert_eq!(why(&g, &w, &level(Some(1.11), None)).unwrap(), "SL must be below the entry.");
    assert_eq!(why(&g, &w, &level(None, Some(1.09))).unwrap(), "TP must be above the entry.");
    w.spec.tick_value_loss = 0.0;
    assert!(why(&g, &w, &buy(0.1)).unwrap().contains("tick value"));
    let ctx = Context { spec: None, ..w.ctx() };
    assert_eq!(g.refusal(&ctx, 1, &buy(0.1), NOW).unwrap(), "No fresh quote for EURUSD.");
    w.spec = eurusd();
    w.snapshot.account.trade_allowed = false;
    w.snapshot.account.trade_blocked = "Algo Trading is off in the terminal".into();
    assert_eq!(why(&g, &w, &buy(0.1)).unwrap(), "Algo Trading is off in the terminal.");
}

#[test]
fn guards_block_new_orders_but_never_closing_cancelling_or_moving_a_stop() {
    let mut w = World::new();
    let mut g = Gate::new();
    w.guards = GuardSettings { news: true, daily_loss: true, stop_loss: true, no_hedge: true, max_open: true, max_open_count: 1.0, rate: true, ..Default::default() };
    (w.day_ref, w.news) = (None, None);
    w.snapshot.positions = vec![position(1, "EURUSD", "sell")];
    w.snapshot.orders = vec![Order { ticket: 2, symbol: "EURUSD".into(), kind: "buy_limit".into(), volume: 0.1, price: 1.09, ..Default::default() }];
    assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW, false), Press::Refused(_)));
    let ctx = Context { guards: None, ..w.ctx() };
    for op in [Op::Close { ticket: 1 }, Op::Cancel { ticket: 2 }, Op::Modify { ticket: 1, price: None, sl: Some(1.2), tp: None }] {
        assert_eq!(g.refusal(&ctx, 1, &op, NOW), None, "{op:?}");
    }
    assert_eq!(g.refusal(&ctx, 1, &Op::Close { ticket: 9 }, NOW).unwrap(), "Position #9 is not open.");
}

#[test]
fn a_guard_that_cannot_be_evaluated_blocks() {
    let mut w = World::new();
    let g = Gate::new();
    let why = |w: &World| g.refusal(&w.ctx(), 1, &buy(0.1), NOW).unwrap_or_default();
    w.guards.news = true;
    w.news = None;
    assert!(why(&w).contains("could not load"));
    w.guards = GuardSettings { daily_loss: true, ..Default::default() };
    w.day_ref = None;
    assert!(why(&w).contains("reading"));
    let ctx = Context { guards: None, ..w.ctx() };
    assert_eq!(g.refusal(&ctx, 1, &buy(0.1), NOW).unwrap(), "The account guards could not be read.");
    let mut calendar = Calendar::default();
    assert!(calendar.usable(NOW).is_none());
    calendar.loaded(Ok("[]"), NOW).unwrap();
    assert!(calendar.usable(NOW + HOUR).is_some());
    assert!(calendar.usable(NOW + 25 * HOUR).is_none());
    assert!(calendar.loaded(Ok("{\"error\":1}"), NOW).is_err());
    assert_eq!(calendar.next_fetch_ms(NOW), zentra_trading::news::RETRY_MS);
}

// ── results ──

#[test]
fn each_request_carries_the_expert_advisors_fields() {
    let mut w = World::new();
    let mut g = Gate::new();
    w.snapshot.positions = vec![position(1, "EURUSD", "buy")];
    w.snapshot.orders = vec![Order { ticket: 2, symbol: "EURUSD".into(), kind: "buy_limit".into(), volume: 0.1, price: 1.09, ..Default::default() }];
    let op = Op::Place { symbol: "EURUSD".into(), kind: OrderType::BuyLimit, volume: 0.1, price: Some(1.09), sl: Some(1.08), tp: None };
    assert_eq!(send(&mut g, &w, op, NOW).into_request(), json!({"op":"order","id":1,"symbol":"EURUSD","type":"buy_limit","volume":0.1,"price":1.09,"sl":1.08,"comment":"Zentra"}));
    assert_eq!(send(&mut g, &w, Op::Close { ticket: 1 }, NOW + 10_000).into_request(), json!({"op":"close","id":2,"ticket":1}));
    assert_eq!(send(&mut g, &w, Op::Cancel { ticket: 2 }, NOW + 20_000).into_request(), json!({"op":"cancel","id":3,"ticket":2}));
    // A missing stop is written as 0, which the advisor reads as "remove"; a price moves an order.
    let Press::Send(Dispatch::Live(dragged)) = g.drag(&w.ctx(), 1, &Change { pending: true, price: 1.085, ..stop_at(2, 1.07) }, NOW + 30_000) else { panic!("drag") };
    assert_eq!(dragged.into_request(), json!({"op":"modify","id":4,"ticket":2,"price":1.085,"sl":1.07,"tp":0.0}));
}

#[test]
fn a_lost_result_is_unknown_blocks_the_same_order_and_is_never_resent() {
    let w = World::new();
    for f in [fail("timeout", "Timed out"), fail("bridge-offline", "Offline"), fail("terminal-offline", "Offline"), fail("trade-rejected", "No connection (10031)"), fail("trade-rejected", "Request processing error (10011)"), fail("something-new", "?")] {
        let mut g = Gate::new();
        let id = send(&mut g, &w, buy(0.1), NOW).id();
        // In flight: the same order is already blocked.
        assert!(matches!(g.press(&w.ctx(), 1, buy(0.2), NOW + 1_000, false), Press::Refused(_)));
        assert!(matches!(g.result(id, Err(&f), NOW + 2_000), Some(Outcome::Unknown(_))), "{}", f.code);
        assert!(matches!(g.press(&w.ctx(), 1, buy(0.1), NOW + 60_000, false), Press::Refused(_)));
        assert!(g.result(id, Ok(&answer_ok()), NOW + 3_000).is_none(), "a late answer is not taken twice");
        // A snapshot without it, asked for too soon, frees nothing.
        assert!(g.snapshot_seen(&w.snapshot, NOW + 2_500).is_empty());
        assert!(g.blocked("7@Firm-Demo", &buy(0.1)));
        // Another account's feed says nothing about it.
        let mut other = w.snapshot.clone();
        other.account.login = 8;
        assert!(g.snapshot_seen(&other, NOW + 60_000).is_empty());
        let resolved = g.snapshot_seen(&w.snapshot, NOW + 2_000 + UNKNOWN_SETTLE_MS);
        assert_eq!(resolved, [Resolved { op: buy(0.1), happened: false }]);
        assert!(!g.blocked("7@Firm-Demo", &buy(0.1)));
    }
}

#[test]
fn the_feed_showing_the_effect_frees_an_unknown_order_at_once() {
    let mut w = World::new();
    let mut g = Gate::new();
    let id = send(&mut g, &w, buy(0.1), NOW).id();
    g.result(id, Err(&fail("timeout", "Timed out")), NOW + 1_000);
    assert!(g.snapshot_seen(&w.snapshot, NOW + 900).is_empty(), "asked for before the failure");
    w.snapshot.positions = vec![position(11, "EURUSD", "buy")];
    assert!(g.snapshot_seen(&w.snapshot, NOW + 1_100)[0].happened);
    let id = send(&mut g, &w, Op::Close { ticket: 11 }, NOW + 10_000).id();
    g.result(id, Err(&fail("timeout", "Timed out")), NOW + 11_000);
    w.snapshot.positions.clear();
    assert!(g.snapshot_seen(&w.snapshot, NOW + 11_100)[0].happened);
}

#[test]
fn a_refusal_or_success_frees_the_order() {
    let w = World::new();
    for f in [fail("trade-rejected", "Not enough money (10019)"), fail("invalid-volume", "bad"), fail("trading-disabled", "off")] {
        let mut g = Gate::new();
        let id = send(&mut g, &w, buy(0.1), NOW).id();
        assert_eq!(g.result(id, Err(&f), NOW + 1_000), Some(Outcome::Refused(f.message.clone())));
        assert!(!g.blocked("7@Firm-Demo", &buy(0.1)));
    }
    let mut g = Gate::new();
    let id = send(&mut g, &w, buy(0.1), NOW).id();
    assert!(matches!(g.result(id, Ok(&answer_ok()), NOW + 1_000), Some(Outcome::Done { order: 5, .. })));
    assert!(!g.blocked("7@Firm-Demo", &buy(0.1)));
}

// ── sizing and ticket ──

#[test]
fn sizes_round_down_to_the_step_and_refuse_without_a_tick_value() {
    let s = eurusd();
    let size = |mode, v, sl| position_size(mode, v, 10_000.0, 1.1002, sl, &s);
    assert_eq!(size(Mode::RiskPercent, 1.0, 1.0952).lots, 0.2);
    assert_eq!(size(Mode::RiskMoney, 99.9, 1.0952).lots, 0.19);
    assert_eq!(size(Mode::RiskPercent, 1.0, 0.0).problem, Some(Problem::NoStop));
    assert_eq!(size(Mode::RiskMoney, 1.0, 1.0952).problem, Some(Problem::BelowMin));
    let big = size(Mode::Lots, 500.0, 0.0);
    assert_eq!((big.lots, big.problem), (100.0, Some(Problem::AboveMax)));
    for broken in [0.0, f64::NAN, -1.0] {
        let s = Spec { tick_value_loss: broken, ..eurusd() };
        assert_eq!(position_size(Mode::Lots, 0.1, 10_000.0, 1.1, 1.0, &s).problem, Some(Problem::NoTickValue));
    }
}

#[test]
fn the_sizing_last_set_is_kept() {
    let mut s = Sizing::default();
    assert_eq!((s.mode, s.value()), (Mode::RiskPercent, 1.0));
    s.set_value(2.0);
    assert_eq!(Sizing::load(Some(&s.save())), s);
    assert_eq!(Sizing::load(Some(r#"{"mode":"lots","values":{"lots":-1}}"#)).value(), 0.1);
}

#[test]
fn the_order_ticket_reads_as_the_panel_did() {
    let (s, account) = (eurusd(), snap());
    let read = |side, kind, price, sl, tp, mode, size| read_ticket(side, kind, price, sl, tp, mode, size, Some(&account), Some(&s));
    let market = read(Side::Buy, Kind::Market, 0.0, 0.0, 0.0, Mode::Lots, 0.1);
    assert_eq!((market.kind, market.entry, market.error.as_str()), (OrderType::Buy, 1.1002, ""));
    assert_eq!(read(Side::Sell, Kind::Market, 0.0, 0.0, 0.0, Mode::Lots, 0.1).entry, 1.1);
    assert_eq!(read(Side::Buy, Kind::Limit, 1.09, 0.0, 0.0, Mode::Lots, 0.1).kind, OrderType::BuyLimit);
    assert!(read(Side::Buy, Kind::Limit, 1.11, 0.0, 0.0, Mode::Lots, 0.1).error.contains("buy limit must be below"));
    assert!(read(Side::Sell, Kind::Stop, 1.11, 0.0, 0.0, Mode::Lots, 0.1).error.contains("sell stop must be below"));
    assert_eq!(read(Side::Sell, Kind::Limit, 0.0, 0.0, 0.0, Mode::Lots, 0.1).error, "Enter the order price.");
    assert!(read(Side::Buy, Kind::Market, 0.0, 1.11, 0.0, Mode::Lots, 0.1).error.contains("SL must be below"));
    assert!(read(Side::Sell, Kind::Market, 0.0, 0.0, 1.11, Mode::Lots, 0.1).error.contains("TP must be below"));
    assert_eq!(read(Side::Buy, Kind::Market, 0.0, 1.09, 1.11, Mode::Lots, 0.1).error, "");
    assert_eq!(read(Side::Buy, Kind::Market, 0.0, 0.0, 0.0, Mode::RiskPercent, 1.0).error, "Set an SL to size by risk.");
    let mut blocked = snap();
    blocked.account.trade_allowed = false;
    blocked.account.trade_blocked = "Algo Trading is off in the terminal".into();
    assert_eq!(read_ticket(Side::Buy, Kind::Market, 0.0, 0.0, 0.0, Mode::Lots, 0.1, Some(&blocked), Some(&s)).error, "Algo Trading is off in the terminal.");
    assert_eq!(read_ticket(Side::Buy, Kind::Market, 0.0, 0.0, 0.0, Mode::Lots, 0.1, None, None).error, "MetaTrader 5 is not connected.");
}

#[test]
fn a_ticket_mirrors_seeds_and_survives_a_symbol_change_once_set_up() {
    let (s, account) = (gold(), snap());
    let mut t = Ticket::new(1, Sizing::default());
    t.on_symbol("XAUUSD");
    assert_eq!((t.sl, t.tp), (0.0, 0.0));
    t.edit(&Edit { sl: Some(Some(4106.37)), tp: Some(Some(4136.37)), ..Default::default() }, Some(&s), Some(&account));
    t.on_symbol("EURUSD");
    assert_eq!(t.symbol, "XAUUSD");
    t.set_side(Side::Sell, Some(&s), Some(&account));
    assert_eq!((t.sl, t.tp), (4126.07, 4096.07));
    t.set_pending(true);
    t.seed(&s);
    assert_eq!(t.price, 4120.19);
    assert_eq!(t.kind(Some(&s)), Kind::Limit);
    t.fill_from_drawing(Side::Buy, 4100.0, 4090.0, 4140.0, &s);
    assert_eq!(t.read(Some(&account), Some(&s)).kind, OrderType::BuyLimit);
    t.fill_from_drawing(Side::Sell, 4130.0, 4150.0, 4100.0, &s);
    assert_eq!(t.read(Some(&account), Some(&s)).kind, OrderType::SellLimit);
    t.fresh("EURUSD");
    assert_eq!((t.symbol.as_str(), t.pending, t.sl, t.tp, t.one_click), ("EURUSD", false, 0.0, 0.0, false));
}

#[test]
fn the_order_bar_takes_two_presses_and_waits_for_the_stop_that_sizes_it() {
    let mut w = World::new();
    w.spec = gold();
    let mut g = Gate::new();
    let mut bar = OrderBar::default();
    let mut t = Ticket::new(1, Sizing::default());
    let first = bar.press(Side::Buy, "XAUUSD", false, &mut t, &mut g, &w.ctx(), NOW, false);
    assert!(first.is_none(), "no complaint about the SL on the first press");
    let again = bar.press(Side::Buy, "XAUUSD", false, &mut t, &mut g, &w.ctx(), NOW + 1_000, false);
    assert!(matches!(again, Some(Press::Refused(e)) if e == "Set an SL to size by risk."));
    t.sl = 4106.37;
    assert!(matches!(bar.press(Side::Buy, "XAUUSD", false, &mut t, &mut g, &w.ctx(), NOW + 2_000, false), Some(Press::Armed)));
    // Switching side asks again.
    assert!(!matches!(bar.press(Side::Sell, "XAUUSD", false, &mut t, &mut g, &w.ctx(), NOW + 3_000, false), Some(Press::Send(_))));
    assert_eq!((t.side, t.sl), (Side::Sell, 0.0));

    let mut lots = Ticket::new(2, Sizing { mode: Mode::Lots, ..Default::default() });
    let mut bar = OrderBar::default();
    assert!(matches!(bar.press(Side::Buy, "XAUUSD", false, &mut lots, &mut g, &w.ctx(), NOW + 5_000, false), Some(Press::Armed)));
    let sent = bar.press(Side::Buy, "XAUUSD", false, &mut lots, &mut g, &w.ctx(), NOW + 6_000, false);
    let Some(Press::Send(Dispatch::Live(order))) = sent else { panic!("{sent:?}") };
    assert_eq!(order.into_request(), json!({"op":"order","id":1,"symbol":"XAUUSD","type":"buy","volume":0.1,"comment":"Zentra"}));
}

#[test]
fn ticket_lines_and_order_bar_figures() {
    let s = gold();
    assert_eq!(exit_text(Side::Buy, 4100.0, 4110.0, 1.0, &s).unwrap(), "+10.00");
    assert_eq!(exit_text(Side::Buy, 4100.0, 4090.0, 1.0, &s).unwrap(), "−10.00");
    assert_eq!(exit_text(Side::Buy, 4100.0, 4100.0, 1.0, &s), None);
    assert!(is_target(Side::Buy, 4100.0, 4110.0) && !is_target(Side::Sell, 4100.0, 4110.0));
    assert_eq!(entry_edit(Side::Buy, 4100.0, &s, false), Edit { price: Some(4100.0), kind: Some(Kind::Limit), ..Default::default() });
    assert_eq!(entry_edit(Side::Buy, 4100.0, &s, true).kind, Some(Kind::Market));
    assert_eq!(bar_distance(4116.37, 4106.37, 2), "10.00");
    assert_eq!(bar_distance(1.1, 1.0979, 5), "21.0");
    assert_eq!(reward_ratio(100.0, 90.0, 120.0), Some(2.0));
    assert_eq!(reward_ratio(100.0, 0.0, 120.0), None);
}

// ── guards, news, the day ──

fn state<'a>(s: &'a Snapshot, news: &'a [NewsEvent], sent: &'a [i64]) -> GuardState<'a> {
    GuardState { snapshot: s, day_ref: Some(10_000.0), news: Some(news), sent, now: NOW, zone: utc }
}

fn order() -> GuardOrder<'static> {
    GuardOrder { symbol: "EURUSD", kind: OrderType::Buy, risk: Some(50.0), currency_profit: "USD" }
}

#[test]
fn account_guards() {
    let off = GuardSettings::default();
    let s = snap();
    let none = |o: GuardOrder| guard_check(&off, &o, &state(&s, &[], &[]));
    assert_eq!(none(GuardOrder { risk: None, ..order() }), None);

    let daily = GuardSettings { daily_loss: true, ..Default::default() };
    let check = |equity: f64, risk| {
        let mut s = snap();
        s.account.equity = equity;
        guard_check(&daily, &GuardOrder { risk, ..order() }, &state(&s, &[], &[])).unwrap_or_default()
    };
    assert_eq!(check(9_700.0, Some(50.0)), "");
    assert!(check(9_600.0, Some(50.0)).contains("Daily loss guard: −400.00"));
    assert!(check(9_700.0, Some(150.0)).contains("only 100.00 of today's limit is left"));
    assert!(check(10_000.0, None).contains("set a stop loss"));
    assert!(check(f64::NAN, Some(1.0)).contains("unknown"));

    let stop = GuardSettings { stop_loss: true, ..Default::default() };
    let risk = |r| guard_check(&stop, &GuardOrder { risk: r, ..order() }, &state(&s, &[], &[])).unwrap_or_default();
    assert!(risk(None).contains("set a stop loss"));
    assert_eq!(risk(Some(100.0)), "");
    assert!(risk(Some(101.0)).contains("1.01% of the balance"));

    let news_guard = GuardSettings { news: true, ..Default::default() };
    let news = [NewsEvent { time: NOW + 90_000, currency: "USD".into(), title: "Non-Farm Employment Change".into() }];
    assert!(guard_check(&news_guard, &order(), &state(&s, &news, &[])).unwrap().contains("News guard: USD Non-Farm"));
    assert_eq!(guard_check(&news_guard, &GuardOrder { symbol: "EURJPY", currency_profit: "JPY", ..order() }, &state(&s, &news, &[])), None);
    assert_eq!(guard_check(&news_guard, &order(), &GuardState { now: NOW + 211_000, ..state(&s, &news, &[]) }), None);

    let hedge = GuardSettings { no_hedge: true, ..Default::default() };
    let mut held = snap();
    held.positions = vec![position(1, "EURUSD", "sell")];
    let against = |s: &Snapshot, o: GuardOrder| guard_check(&hedge, &o, &state(s, &[], &[]));
    assert!(against(&held, order()).unwrap().contains("Hedge guard: a sell"));
    assert_eq!(against(&held, GuardOrder { kind: OrderType::Sell, ..order() }), None);
    assert_eq!(against(&held, GuardOrder { symbol: "GBPUSD", ..order() }), None);
    let mut bracket = snap();
    bracket.orders = vec![Order { ticket: 2, symbol: "EURUSD".into(), kind: "sell_stop".into(), ..Default::default() }];
    assert!(against(&bracket, GuardOrder { kind: OrderType::BuyStop, ..order() }).is_some());

    let max = GuardSettings { max_open: true, max_open_count: 1.0, ..Default::default() };
    assert!(guard_check(&max, &order(), &state(&held, &[], &[])).unwrap().contains("Open trades guard"));
    let rate = GuardSettings { rate: true, rate_per_minute: 2.0, ..Default::default() };
    assert_eq!(guard_check(&rate, &order(), &state(&s, &[], &[NOW - 70_000, NOW - 10_000])), None);
    assert!(guard_check(&rate, &order(), &state(&s, &[], &[NOW - 30_000, NOW - 10_000])).unwrap().contains("Wait 30 s"));
}

#[test]
fn saved_guards_keep_unknown_fields_and_a_damaged_file_blocks_and_is_not_written() {
    let mut store = GuardStore::load(Some(r#"{"7@Firm-Demo":{"dailyLoss":true,"later":1,"dailyLossPercent":-3}}"#));
    let g = store.settings("7@Firm-Demo").unwrap();
    assert!(g.daily_loss && g.daily_loss_percent == 4.0);
    let text = store.save("7@Firm-Demo", &g).unwrap();
    assert!(text.contains("\"later\":1"));
    let mut bad = GuardStore::load(Some("{oops"));
    assert!(bad.settings("x").is_none());
    assert!(bad.save("x", &g).is_none());
}

#[test]
fn the_news_calendar() {
    let events = parse_calendar(&json!([
        {"title": "CPI m/m", "country": "USD", "date": "2026-12-02T08:30:00-05:00", "impact": "High"},
        {"title": "Retail Sales", "country": "JPY", "date": "2026-12-02T18:50:00-05:00", "impact": "Low"},
        {"title": "broken", "country": "EUR", "date": "soon", "impact": "High"},
    ]));
    assert_eq!(events, [NewsEvent { time: NOW, currency: "USD".into(), title: "CPI m/m".into() }]);
    assert!(parse_calendar(&json!({"error": "rate limited"})).is_empty());
    let mut c = symbol_currencies("EURUSD.r", "USD");
    c.sort();
    assert_eq!(c, ["EUR", "USD"]);
    assert_eq!(symbol_currencies("XAUUSD", "USD"), ["USD"]);
    assert_eq!(symbol_currencies("GER40", "EUR"), ["EUR"]);
    let all = [NewsEvent { time: NOW, currency: "ALL".into(), title: "OPEC".into() }];
    assert!(news_near(&all, &["JPY".to_string()], NOW, 1.0).is_some());
}

fn deal(kind: &str, profit: f64) -> Value {
    json!({"ticket": 1, "position": 1, "time": NOW, "type": kind, "entry": "out", "symbol": "EURUSD", "volume": 1, "price": 1.1, "profit": profit, "swap": 0, "commission": 0, "fee": 0})
}

#[test]
fn the_days_starting_reference() {
    assert_eq!(server_day_start(NOW), NOW - 15 * HOUR - HOUR / 2); // 2026-12-01 22:00 UTC
    let july = 1_782_907_200_000; // 2026-07-01 12:00 UTC
    assert_eq!(server_day_start(july), july - 15 * HOUR); // 06-30 21:00 UTC
    let start = server_day_start(NOW);
    assert_eq!(server_day(start), server_day(NOW));
    assert_ne!(server_day(start - 1), server_day(NOW));

    let mut pages = DealPages::default();
    assert_eq!(pages.add(&json!({"total": 2, "deals": [deal("sell", -129.0)]})).unwrap(), Some(1));
    assert_eq!(pages.add(&json!({"total": 2, "deals": [deal("balance", 5000.0)]})).unwrap(), None);
    assert_eq!(trading_result(&pages.deals), -129.0);
    assert!(pages.add(&json!({})).is_err());

    let mut s = snap();
    (s.account.balance, s.account.equity, s.account.profit) = (9_800.0, 9_750.0, -50.0);
    // The user's day began before the server's.
    let midnight = start - 5 * HOUR;
    let mut days = DayTracker::default();
    let read = days.track(&s, midnight, NOW).unwrap();
    assert_eq!(read.from, midnight);
    assert!(days.track(&s, midnight, NOW).is_none(), "one read at a time");
    days.read(&read, Err("offline"), NOW);
    assert_eq!(days.day("7@Firm-Demo", NOW), None, "unknown stays unknown, so the guard blocks");
    let read = days.track(&s, midnight, NOW).unwrap();
    let mut pages = DealPages::default();
    pages.add(&json!({"total": 1, "deals": [deal("buy", -200.0)]})).unwrap();
    days.read(&read, Ok(&pages.deals), NOW);
    assert_eq!(days.day("7@Firm-Demo", NOW), Some((10_000.0, false)));
    let mut again = DayTracker::load(Some(&days.save()));
    assert!(again.track(&s, midnight, NOW + 1).is_some(), "the start is kept, the closed trades are not");
}

/// The header's result of the day and the Journal's are of the same day and the same trades.
#[test]
fn today_counts_from_the_users_midnight_and_leaves_credit_out() {
    let start = server_day_start(NOW);
    let midnight = start - 5 * HOUR;
    let at = |time: i64, profit: f64| {
        let mut d = deal("buy", profit);
        d["time"] = json!(time);
        d
    };
    let mut credit = deal("credit", 11.97);
    credit["time"] = json!(midnight - HOUR);
    let mut pages = DealPages::default();
    pages.add(&json!({"total": 4, "deals": [credit, at(midnight - 1, 50.0), at(midnight + 1, 0.75), at(start + 1, 11.27)]})).unwrap();
    let mut s = snap();
    (s.account.balance, s.account.equity, s.account.profit) = (2_278.34, 2_290.31, 0.0);
    let mut days = DayTracker::default();
    let read = days.track(&s, midnight, NOW).unwrap();
    assert_eq!(days.today(&s.account, midnight), None);
    days.read(&read, Ok(&pages.deals), NOW);
    let today = |days: &DayTracker, s: &Snapshot| days.today(&s.account, midnight).map(|v| (v * 100.0).round() / 100.0);
    assert_eq!(today(&days, &s), Some(12.02));
    // The guards count the server's day, and what the broker lent is there all along.
    let reference = days.day("7@Firm-Demo", NOW).unwrap().0;
    assert!((reference - 2_279.04).abs() < 1e-9, "{reference}");
    assert!(days.track(&s, midnight, NOW + 1).is_none());

    // An open trade counts at once; a deposit is no result, once its read is back.
    s.account.profit = 5.0;
    assert_eq!(today(&days, &s), Some(17.02));
    s.account.balance += 1_000.0;
    let read = days.track(&s, midnight, NOW + 2).expect("something changed the balance");
    days.read(&read, Ok(&pages.deals), NOW + 2);
    assert_eq!(today(&days, &s), Some(17.02));
    assert_eq!(days.today(&s.account, midnight + 24 * HOUR), None, "a new day is read first");
}

// ── feed ──

#[test]
fn the_feed_drops_stale_quotes_and_reads_the_advisors_snapshot() {
    let mut f = Feed::default();
    f.watch("eurusd");
    assert_eq!(f.poll(true), ["eurusd"]);
    assert!(f.poll(true).is_empty(), "one poll at a time");
    let data = json!({
        "account": {"login": 7, "server": "S", "currency": "USD", "balance": 1.0, "equity": 1.0, "tradeAllowed": true},
        "positions": [], "orders": [],
        "spec": serde_json::to_value(eurusd()).unwrap(),
    });
    assert!(f.replies(&[Ok(data.clone())], NOW));
    assert!(f.spec_of("EURUSD", NOW + 4_999).is_some());
    assert!(f.spec_of("EURUSD", NOW + 5_000).is_none(), "stale");
    assert_eq!(feed::live_spread(f.spec_of("EURUSD", NOW)), Some(0.0002));
    assert_eq!(feed::live_spread(None), None);
    let mut broken = data;
    broken["positions"] = json!([{"symbol": "EURUSD"}]);
    assert!(feed::parse_snapshot(&broken).is_err());
    f.unwatch("EURUSD");
    assert!(f.spec_of("EURUSD", NOW).is_none());
    assert!(f.poll(false).is_empty() && f.snapshot.is_none());
    assert_eq!(feed::relay_url("ws://127.0.0.1:18766", Some("ab12")), "ws://127.0.0.1:18766/?token=ab12");
    assert_eq!(feed::relay_url("ws://127.0.0.1:18766", None), "ws://127.0.0.1:18766");
}

// ── lines ──

#[test]
fn trade_levels_and_moves() {
    let mut s = snap();
    s.positions = vec![Position { price: 75_000.0, sl: 74_500.0, ..position(1, "BTCUSD", "buy") }];
    s.orders = vec![
        Order { ticket: 2, symbol: "BTCUSD".into(), digits: 2, kind: "sell_limit".into(), volume: 0.1, price: 76_000.0, sl: 76_500.0, tp: 75_000.0, time: 0 },
        Order { ticket: 3, symbol: "EURUSD".into(), kind: "buy_stop".into(), price: 1.12, ..Default::default() },
    ];
    let levels = trade_levels(Some(&s), "btcusd", &Overrides::new());
    let keys: Vec<String> = levels.iter().map(|l| format!("{}@{}", l.key(), l.price)).collect();
    assert_eq!(keys, ["1:entry@75000", "1:sl@74500", "2:entry@76000", "2:sl@76500", "2:tp@75000"]);
    let (entry, sl, pending) = (&levels[0], &levels[1], &levels[2]);
    assert_eq!(move_level(sl, Role::Sl, 74_800.0).sl, 74_800.0);
    assert_eq!(move_level(sl, Role::Sl, 0.0).sl, 0.0);
    assert_eq!(move_level(entry, Role::Tp, 76_000.0).tp, 76_000.0);
    assert_eq!(move_level(entry, Role::Entry, 70_000.0).price, 75_000.0);
    let moved = move_level(pending, Role::Entry, 76_100.5);
    assert_eq!((moved.price, moved.sl, moved.tp), (76_100.5, 76_500.0, 75_000.0));
    let mut over = Overrides::new();
    over.insert(2, lines::Change { ticket: 2, pending: true, price: 76_200.0, sl: 76_700.0, tp: 75_200.0 });
    let prices: Vec<f64> = trade_levels(Some(&s), "BTCUSD", &over).iter().filter(|l| l.ticket == 2).map(|l| l.price).collect();
    assert_eq!(prices, [76_200.0, 76_700.0, 75_200.0]);
    assert_eq!(lines::breakeven_price(Side::Buy, 100.0, 90.0, 0.01, 2), 101.0);
    assert_eq!(lines::breakeven_price(Side::Sell, 100.0, 0.0, 0.01, 2), 100.0);
}

#[test]
fn values_on_trade_lines() {
    use LineValues::{Money, Percent, R};
    let exit = |m, side, e, x, sl| exit_value(m, side, e, x, sl);
    assert_eq!(exit(R, Side::Buy, 100.0, 120.0, 90.0).unwrap(), "+2.00R");
    assert_eq!(exit(R, Side::Buy, 100.0, 90.0, 90.0).unwrap(), "−1.00R");
    assert_eq!(exit(R, Side::Sell, 100.0, 85.0, 110.0).unwrap(), "+1.50R");
    assert_eq!(exit(R, Side::Buy, 100.0, 120.0, 0.0), None);
    assert_eq!(exit(R, Side::Buy, 100.0, 120.0, 105.0), None);
    assert_eq!(exit(Percent, Side::Buy, 200.0, 201.0, 0.0).unwrap(), "+0.50%");
    assert_eq!(exit(Percent, Side::Sell, 200.0, 201.0, 0.0).unwrap(), "−0.50%");
    assert_eq!(exit(Money, Side::Buy, 200.0, 201.0, 199.0), None);
    assert_eq!(entry_value(R, Side::Buy, 100.0, 105.0, 90.0, 0.0).unwrap(), "+0.50R");
    assert_eq!(entry_value(R, Side::Sell, 100.0, 104.0, 110.0, 0.0).unwrap(), "−0.40R");
    assert_eq!(entry_value(Percent, Side::Buy, 100.0, 105.0, 0.0, 120.0).unwrap(), "25% to TP");
    assert_eq!(entry_value(Percent, Side::Sell, 100.0, 102.0, 0.0, 90.0).unwrap(), "-20% to TP");
    assert_eq!(entry_value(Percent, Side::Buy, 100.0, 105.0, 0.0, 0.0), None);
    assert_eq!(entry_value(Money, Side::Buy, 100.0, 105.0, 90.0, 120.0), None);
}

#[test]
fn the_stop_a_position_started_with() {
    let mut s = InitialStops::default();
    assert_eq!(s.get(7, Side::Buy, 100.0, 90.0), 90.0);
    assert_eq!(s.get(7, Side::Buy, 100.0, 100.0), 90.0);
    assert_eq!(s.get(8, Side::Sell, 100.0, 0.0), 0.0);
    assert_eq!(s.get(8, Side::Sell, 100.0, 95.0), 95.0);
    assert_eq!(s.get(8, Side::Sell, 100.0, 110.0), 110.0);
    assert_eq!(InitialStops::load(Some(&s.save())).get(8, Side::Sell, 100.0, 100.0), 110.0);
}

#[test]
fn tags_stack_only_when_lines_touch() {
    let row = |y, rank, width| Row { y, rank, width };
    assert_eq!(stack_tags(&[row(100.0, 0, 60.0), row(300.0, 2, 60.0), row(50.0, 1, 60.0)], 12.0), [None, None, None]);
    assert_eq!(stack_tags(&[row(200.0, 0, 90.0), row(201.0, 2, 60.0)], 12.0), [Some(12.0), Some(105.0)]);
    let rows = [row(210.0, 2, 30.0), row(400.0, 0, 70.0), row(205.0, 1, 40.0), row(200.0, 0, 50.0)];
    assert_eq!(stack_tags(&rows, 12.0), [Some(108.0), None, Some(65.0), Some(12.0)]);
}

// ── settings, alerts, fills ──

#[test]
fn display_settings_keep_what_they_do_not_know() {
    let d = TradeDisplay::load(None).unwrap();
    assert!(d.one_click && d.volume == 60.0 && d.sl_sound == "knockout");
    let mut d = TradeDisplay::load(Some(r#"{"oneClick":false,"lineValues":"r","volume":900,"slSound":"level-up","entrySound":"hit","later":[1]}"#)).unwrap();
    assert_eq!((d.one_click, d.line_values, d.volume, d.sl_sound.as_str(), d.entry_sound.as_str()), (false, LineValues::R, 60.0, "level-up", "order-filled"));
    d.telegram_chat = "5".into();
    d.set_token(" 1:ab ");
    assert_eq!((d.telegram_token.as_str(), d.telegram_chat.as_str()), ("1:ab", ""));
    assert!(d.save().contains("\"later\":[1]"));
    assert!(TradeDisplay::load(Some("{")).is_err());
}

#[test]
fn price_alerts_fire_once_and_skip_replayed_bars() {
    let mut a = Alerts::default();
    assert!(a.add("eurusd", 1.085));
    assert!(!a.add("eurusd", f64::NAN));
    assert!(a.tick("EURUSD", 1.09, false).is_empty());
    assert!(a.tick("EURUSD", 1.07, true).is_empty(), "replayed");
    assert!(a.tick("GBPUSD", 1.07, false).is_empty());
    let mut a = Alerts::load(Some(&a.save())).unwrap();
    assert_eq!(a.tick("EURUSD", 1.08, false), [1.085]);
    assert!(a.tick("EURUSD", 1.09, false).is_empty() && a.0.is_empty());
    assert!(Alerts::load(Some("{")).is_err());
    assert_eq!(round_price(1.234567891, Some(5)), 1.23457);
    assert_eq!(round_price(4116.37123, None), 4116.37);
}

#[test]
fn which_sound_a_fill_plays() {
    // Entry 100, TP 120, SL 90.
    let p = |ticket, current: f64, volume, sl, tp, profit| Position { ticket, current, volume, sl, tp, profit, price: 100.0, ..position(ticket, "X", "buy") };
    let base = |ticket, current| p(ticket, current, 0.1, 90.0, 120.0, 0.0);
    let of = |positions: Vec<Position>| Snapshot { positions, ..snap() };
    let kind = |a: Vec<Position>, b: Vec<Position>| fill_kind(Some(&of(a)), Some(&of(b)));
    assert_eq!(kind(vec![base(1, 100.0)], vec![base(1, 100.0), base(2, 100.0)]), Some(FillKind::Entry));
    assert_eq!(kind(vec![base(1, 100.0)], vec![p(1, 100.0, 0.2, 90.0, 120.0, 0.0)]), Some(FillKind::Entry));
    assert_eq!(kind(vec![base(1, 119.8)], vec![]), Some(FillKind::Tp));
    assert_eq!(kind(vec![base(1, 90.3)], vec![]), Some(FillKind::Sl));
    assert_eq!(kind(vec![p(1, 102.0, 0.1, 102.0, 120.0, 2.0)], vec![]), Some(FillKind::Sl));
    assert_eq!(kind(vec![base(1, 119.9)], vec![p(1, 119.9, 0.05, 90.0, 120.0, 0.0)]), Some(FillKind::Tp));
    assert_eq!(kind(vec![p(1, 101.0, 0.1, 0.0, 120.0, 1.0)], vec![]), Some(FillKind::Tp));
    assert_eq!(kind(vec![p(1, 98.0, 0.1, 0.0, 0.0, -2.0)], vec![]), Some(FillKind::Sl));
    assert_eq!(kind(vec![base(1, 119.9), base(2, 90.1)], vec![base(3, 100.0)]), Some(FillKind::Sl));
    assert_eq!(kind(vec![base(1, 119.9)], vec![base(3, 100.0)]), Some(FillKind::Tp));
    assert_eq!(kind(vec![base(1, 100.0)], vec![base(1, 110.0)]), None);
    assert_eq!(fill_kind(None, Some(&of(vec![base(1, 100.0)]))), None);
    let mut other = of(vec![base(7, 100.0)]);
    other.account.login = 2;
    assert_eq!(fill_kind(Some(&of(vec![base(1, 100.0)])), Some(&other)), None);

    let mut w = Watcher::default();
    w.next(Some(&of(vec![p(1, 90.0, 1.0, 90.0, 120.0, -10.0)])));
    assert_eq!(w.next(None).0, None);
    let (sound, notices) = w.next(Some(&of(vec![])));
    assert_eq!(sound, Some(FillKind::Sl));
    assert_eq!((notices[0].title.as_str(), notices[0].body.as_str()), ("Stop loss hit", "X buy 1 at 90.00000: −10.00 USD"));
    assert_eq!(fill_notices(Some(&of(vec![])), Some(&of(vec![base(1, 100.0)])))[0].title, "Order filled");
    let left = [0.0, 0.001, 0.0, 0.0, 0.5, 0.0];
    let right = [0.0, 0.0, 0.0, -0.2, 0.0, -0.9];
    assert_eq!(audible_range(&[&left, &right]), (3, 0.9));
    assert_eq!(audible_range(&[&[0.0; 4]]), (0, 0.0));
}

// ── telegram ──

#[test]
fn telegram_reads_commands_from_the_configured_chat_only() {
    let cmd = |name: &str, args: &[&str]| Command { name: name.into(), args: args.iter().map(|a| a.to_string()).collect() };
    assert_eq!(parse_command("/chart eurusd"), Some(cmd("chart", &["eurusd"])));
    assert_eq!(parse_command("  /chart  eurusd 15m  ICT Scalp "), Some(cmd("chart", &["eurusd", "15m", "ICT", "Scalp"])));
    assert_eq!(parse_command("/Summary@ZentraNoti_bot"), Some(cmd("summary", &[])));
    assert_eq!(parse_command("hello"), None);

    let body = json!({"ok": true, "result": [
        {"update_id": 4, "message": {"chat": {"id": 1}, "date": 1000, "text": "/positions"}},
        {"update_id": 5, "message": {"chat": {"id": 2}, "date": 1000, "text": "/summary"}},
        {"update_id": 6, "message": {"chat": {"id": 1}, "date": 100, "text": "/stats"}},
        {"update_id": 7},
    ]})
    .to_string();
    let updates = parse_updates(&body).unwrap();
    assert_eq!(commands(&updates, "1", 1_000, 0), (vec![cmd("positions", &[])], 8));
    assert!(commands(&updates, "", 1_000, 0).0.is_empty());
    assert_eq!(find_chat(&updates), Some("1".into()));
    assert!(parse_updates(r#"{"ok":false,"description":"Unauthorized"}"#).unwrap_err() == "Unauthorized");
    assert!(token_ok("123:ab-C_d") && !token_ok("123:") && !token_ok("x:y") && !token_ok("1:a/b"));
    assert_eq!(send_message("1", "hi").method, "sendMessage");
}

#[test]
fn telegram_answers() {
    let names = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (s, tf, preset) = parse_chart_args(&names(&["eurusd", "H1", "ICT", "Scalp"]));
    assert_eq!((s.as_str(), tf.as_deref(), preset.as_str()), ("EURUSD", Some("60"), "ICT Scalp"));
    assert_eq!(parse_chart_args(&names(&["eurusd", "Swing"])).1, None);
    assert_eq!(parse_chart_args(&[]), (String::new(), None, String::new()));
    let tf = |t: &str| parse_chart_timeframe(t).unwrap_or_default();
    assert_eq!(["M15", "m5", "H1", "H4", "D1", "W1", "MN1"].map(tf), ["15", "5", "60", "240", "1440", "10080", "43200"]);
    assert_eq!(["15m", "15", "4h", "1D", "D", "1M", "30s"].map(tf), ["15", "15", "240", "1440", "1440", "43200", "30S"]);
    assert_eq!(["abc", "H", "0"].map(tf), ["", "60", ""]);

    let presets = names(&["ICT Scalp", "Swing"]);
    assert_eq!(find_preset(&presets, "ict scalp").unwrap(), "ICT Scalp");
    assert!(find_preset(&presets, "Scalp").is_none());
    assert_eq!(default_preset_command(&names(&["set", "swing"]), &presets, ""), ("/chart now draws with the \"Swing\" preset unless you name another.".into(), Some("Swing".into())));
    assert_eq!(default_preset_command(&names(&["set", "Nope"]), &presets, "Swing"), ("No preset is named \"Nope\". Presets: ICT Scalp, Swing.".into(), None));
    assert_eq!(default_preset_command(&names(&["clear"]), &presets, "Swing").1, Some(String::new()));
    assert!(default_preset_command(&[], &presets, "Swing").0.contains("/chart draws with the \"Swing\" preset"));
    assert!(default_preset_command(&[], &[], "").0.contains("No presets are saved in Zentra yet"));

    let mut snapshot = snap();
    snapshot.positions = vec![Position { volume: 0.5, price: 1.0841, sl: 1.08, profit: -12.5, swap: -0.5, ..position(1, "EURUSD", "buy") }];
    let row = &position_rows(&snapshot)[0];
    assert_eq!((row.main.as_str(), row.sub.as_str(), row.value), ("EURUSD · buy 0.5", "@ 1.08410 · SL 1.08000", Some(-13.0)));
    let month = |a: Option<&str>| calendar_month(a, NOW, utc);
    assert_eq!(month(None).unwrap(), "2026-12");
    assert_eq!(month(Some("2026-3")).unwrap(), "2026-03");
    assert_eq!([month(Some("2026-13")), month(Some("March")), month(Some("26-03"))], [None, None, None]);
    let account = Account { login: 42, server: "Demo-Server".into(), mode: "demo".into(), currency: "USD".into(), balance: 100_000.0, equity: 100_050.5, ..Default::default() };
    assert_eq!(account_text(&account), "Account 42 · Demo-Server (demo)\nBalance 100,000.00 USD · Equity 100,050.50 USD");
    let alerts = |s: &str, p| zentra_trading::alerts::Alert { symbol: s.into(), price: p, ..Default::default() };
    let rows = alert_rows(&[alerts("EURUSD", 1.08), alerts("XAUUSD", 2400.0), alerts("EURUSD", 1.09)]);
    assert_eq!(rows.iter().map(|r| format!("{} {}", r.main, r.sub)).collect::<Vec<_>>(), ["EURUSD 1.08 · 1.09", "XAUUSD 2400"]);

    let src = Sources { snapshot: None, account_name: "", trades: &[], alerts: &[], presets: &presets, default_preset: "Swing", now: NOW, zone: utc };
    let ask = |t: &str, src: &Sources| answer(&parse_command(t).unwrap(), src);
    assert_eq!(ask("/positions", &src), Reply::Message("Zentra is not connected to MetaTrader 5.".into()));
    assert!(matches!(ask("/nothing", &src), Reply::Message(t) if t.starts_with("Zentra answers:")));
    assert!(matches!(ask("/alerts", &src), Reply::Card { caption, .. } if caption == "0 price alerts"));
    assert_eq!(ask("/chart eurusd H1", &src), Reply::Chart { symbol: "EURUSD".into(), timeframe: Some("60".into()), preset: Some("Swing".into()) });
    assert_eq!(ask("/chart eurusd none", &src), Reply::Chart { symbol: "EURUSD".into(), timeframe: None, preset: None });
    let connected = Sources { snapshot: Some(&snapshot), account_name: "Demo", ..src };
    for c in ["/summary", "/stats", "/trades", "/calendar", "/positions"] {
        assert!(matches!(ask(c, &connected), Reply::Card { .. }), "{c}");
    }
}

// ── replay ──

const T0: i64 = 1_704_067_200_000; // 2024-01-01

fn bars() -> Vec<Ohlcv> {
    (0..48).map(|i| Ohlcv { time_ms: T0 + i * HOUR, open: 100.0 + i as f64, high: 101.0 + i as f64, low: 99.0 + i as f64, close: 100.5 + i as f64, volume: 0.0 }).collect()
}

struct Tab {
    replays: Replays,
    router: Router,
    cursor: i64,
}

impl Tab {
    fn chart(&self) -> Vec<ReplayChart> {
        vec![ReplayChart { id: 1, symbol: "EURUSD".into(), timeframe: "60".into(), cursor: Some(self.cursor) }]
    }

    fn start(&mut self, cursor: i64) -> (Vec<zentra_trading::replay::Fetch>, Option<&'static str>) {
        self.cursor = cursor;
        let charts = self.chart();
        self.replays.started(1, &mut self.router, &charts)
    }

    fn fill(&mut self, fetches: &[zentra_trading::replay::Fetch]) {
        for f in fetches {
            let mut got: Vec<Ohlcv> = bars().into_iter().filter(|b| f.from.is_none_or(|from| b.time_ms >= from) && b.time_ms <= f.to).collect();
            if f.from.is_none() {
                got = got.split_off(got.len().saturating_sub(1));
            }
            self.replays.fetched(1, f, &got);
        }
    }

    fn spec(&mut self) -> Spec {
        let live = Spec { symbol: "EURUSD".into(), tick_value_loss: 1.0, tick_value_profit: 1.0, bid: 1.0, ask: 1.0, ..gold() };
        self.replays.spec_of(1, "EURUSD", Some(&live)).unwrap()
    }

    fn trade(&mut self, kind: OrderType, price: Option<f64>, t: i64) {
        let spec = self.spec();
        let snapshot = Snapshot::from(&self.replays.session(1).unwrap().account.snapshot());
        let ctx = Context { router: &self.router, chart_replaying: true, snapshot: Some(&snapshot), spec: Some(&spec), guards: None, day_ref: None, news: None, zone: utc };
        let op = Op::Place { symbol: "EURUSD".into(), kind, volume: 0.01, price, sl: None, tp: None };
        let mut g = Gate::new();
        g.press(&ctx, 1, op.clone(), t, false);
        let Press::Send(Dispatch::Paper(order)) = g.press(&ctx, 1, op, t + 500, false) else { panic!("not a demo order") };
        self.replays.run(1, order).unwrap();
    }
}

fn tab() -> Tab {
    Tab { replays: Replays::default(), router: Router::default(), cursor: 0 }
}

#[test]
fn a_restart_keeps_the_tab_off_the_terminal_until_the_fresh_account_opens() {
    let mut t = tab();
    let (f, _) = t.start(T0 + 30 * HOUR);
    t.fill(&f);
    let first = t.router.session(1).unwrap();
    assert_eq!(t.spec().bid, 130.5);
    t.trade(OrderType::Buy, None, NOW);
    t.replays.restart(1);
    assert_eq!(t.router.session(1), Some(first));
    let (f, notice) = t.start(T0 + 10 * HOUR);
    assert!(notice.is_some(), "the dropped trades are announced");
    t.fill(&f);
    assert_ne!(t.router.session(1), Some(first));
    assert!(t.replays.session(1).unwrap().account.positions.is_empty());
    assert_eq!(t.spec().bid, 110.5);
    t.replays.ended(1, &mut t.router);
    assert_eq!(t.router.session(1), None);
}

#[test]
fn a_seek_forward_keeps_the_account_and_plays_the_skipped_bars_first() {
    let mut t = tab();
    let (f, _) = t.start(T0 + 10 * HOUR);
    t.fill(&f);
    let first = t.router.session(1);
    t.trade(OrderType::SellLimit, Some(115.0), NOW);
    let (f, notice) = t.start(T0 + 20 * HOUR);
    assert!(notice.is_none());
    assert_eq!(t.router.session(1), first);
    // The bar after the seek lands before the skipped ones are fetched.
    t.cursor = T0 + 21 * HOUR;
    let charts = t.chart();
    t.replays.bar(1, 1, &charts, &bars()[21]);
    t.fill(&f);
    let p = &t.replays.session(1).unwrap().account.positions[0];
    assert_eq!((p.price, p.time), (115.0, T0 + 14 * HOUR));
    assert_eq!(t.spec().bid, 121.5);
}

#[test]
fn a_demo_order_of_an_ended_replay_goes_nowhere_and_settings_reset_an_untraded_one() {
    let mut t = tab();
    let (f, _) = t.start(T0 + 10 * HOUR);
    t.fill(&f);
    let settings = ReplaySettings::restore(&json!({"balance": 5000, "prop": true, "spreads": {"eurusd": 30, "x": -1}}));
    assert_eq!((settings.balance, settings.prop, settings.spreads.len()), (5000.0, true, 1));
    assert_eq!(ReplaySettings::restore(&json!({"balance": -1})).balance, 1000.0);
    let mut typed = ReplaySettings::default();
    assert!(!typed.set_balance(99.0) && !typed.set_balance(f64::NAN) && typed.set_balance(100.0));
    let charts = t.chart();
    let f = t.replays.set_settings(1, settings, &mut t.router, &charts);
    t.fill(&f);
    assert_eq!(t.replays.session(1).unwrap().account.balance, 5000.0);
    let spec = t.spec();
    assert!((spec.ask - spec.bid - 0.30).abs() < 1e-9);
    let snapshot = Snapshot::from(&t.replays.session(1).unwrap().account.snapshot());
    let ctx = Context { router: &t.router, chart_replaying: true, snapshot: Some(&snapshot), spec: Some(&spec), guards: None, day_ref: None, news: None, zone: utc };
    let mut g = Gate::new();
    let op = Op::Place { symbol: "EURUSD".into(), kind: OrderType::Buy, volume: 0.01, price: None, sl: None, tp: None };
    g.press(&ctx, 1, op.clone(), NOW, false);
    let Press::Send(Dispatch::Paper(order)) = g.press(&ctx, 1, op, NOW + 500, false) else { panic!() };
    t.replays.ended(1, &mut t.router);
    assert!(t.replays.run(1, order).is_err());
}
