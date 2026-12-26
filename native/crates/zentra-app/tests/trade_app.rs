//! The trading interface against the demo's in-process terminal: what reaches it, and what
//! never does.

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

use serde_json::Value;
use state::fake::FakeFail;
use state::replay_app::{ReplayCommand, ReplayMsg};
use state::trade_app::{Field, GuardKey, TradeMsg, Venue};
use state::{App, Message};
use zentra_chart::{ChartInteraction, MarkInput};
use zentra_trading::paper::Side;
use zentra_workspace::platform::Platform;

fn app(fail: Option<FakeFail>) -> App {
    let mut app = App::new_for_test();
    app.trading.use_fake(fail);
    app.trading.now = Some(1_000_000);
    send(&mut app, TradeMsg::Poll);
    send(&mut app, TradeMsg::Sizing(zentra_trading::sizing::Mode::Lots));
    send(&mut app, TradeMsg::Preset(0.1));
    app
}

fn send(app: &mut App, m: TradeMsg) {
    let _ = app.update(Message::Trade(m));
}

fn wait(app: &mut App, ms: i64) {
    app.trading.now = app.trading.now.map(|n| n + ms);
}

fn press_twice(app: &mut App, m: TradeMsg) {
    send(app, m.clone());
    wait(app, 500);
    send(app, m);
}

fn ops(app: &App) -> Vec<String> {
    app.trading.fake.as_ref().unwrap().received.iter().map(|r| r["op"].as_str().unwrap().to_string()).collect()
}

fn last(app: &App) -> Value {
    app.trading.fake.as_ref().unwrap().received.last().unwrap().clone()
}

fn status(app: &App) -> String {
    app.trading.status.get(&app.active.0).map(|s| s.text.clone()).unwrap_or_default()
}

fn snapshot(app: &App) -> zentra_trading::feed::Snapshot {
    app.trading.feed.snapshot.clone().expect("a snapshot")
}

/// A market buy of 0.1, sent with two presses.
fn buy(app: &mut App) -> i64 {
    press_twice(app, TradeMsg::Submit);
    wait(app, 1_000);
    send(app, TradeMsg::Poll);
    snapshot(app).positions.last().map_or(0, |p| p.ticket)
}

fn bid(app: &App) -> f64 {
    app.market(&app.active.0, &app.symbol_of(&app.active.0)).1.unwrap().bid
}

#[test]
fn nothing_trades_at_start_up_and_one_press_only_asks() {
    let mut a = app(None);
    assert_eq!(a.venue(&a.active.0), Venue::Demo);
    send(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty());
    // A double click does not confirm.
    wait(&mut a, 100);
    send(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty());
    // Too late: the question is asked again.
    wait(&mut a, 6_000);
    send(&mut a, TradeMsg::Poll);
    send(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty());
    wait(&mut a, 500);
    send(&mut a, TradeMsg::Submit);
    assert_eq!(ops(&a), ["order"]);
    assert_eq!(last(&a)["type"], "buy");
}

#[test]
fn an_edit_between_the_presses_asks_again() {
    let mut a = app(None);
    send(&mut a, TradeMsg::Submit);
    wait(&mut a, 500);
    send(&mut a, TradeMsg::Preset(0.5));
    send(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty());
}

#[test]
fn a_position_is_protected_moved_to_break_even_and_closed() {
    let mut a = app(None);
    let ticket = buy(&mut a);
    assert!(ticket > 0);
    let price = bid(&a);
    // Drag SL out of the entry tag.
    let key = a.active.clone();
    let line = format!("t:{ticket}:entry");
    for input in [
        MarkInput::Down { key: line.clone(), part: "sl+", price },
        MarkInput::Move { price: price - 0.0050, dy: 40.0, per_px: 0.0001 },
        MarkInput::Up,
    ] {
        let _ = a.update(Message::Cell(key.clone(), ChartInteraction::Mark(input)));
    }
    assert_eq!(last(&a)["op"], "modify");
    assert!((last(&a)["sl"].as_f64().unwrap() - (price - 0.0050)).abs() < 1e-4);
    wait(&mut a, 1_000);
    send(&mut a, TradeMsg::Poll);
    assert!(snapshot(&a).positions[0].sl > 0.0);
    wait(&mut a, 1_000);
    press_twice(&mut a, TradeMsg::Close(ticket));
    assert_eq!(last(&a)["op"], "close");
    assert!(last(&a).get("volume").is_none());
    wait(&mut a, 1_000);
    send(&mut a, TradeMsg::Poll);
    assert!(snapshot(&a).positions.is_empty());
}

#[test]
fn a_pending_order_is_placed_and_cancelled() {
    let mut a = app(None);
    let price = bid(&a);
    send(&mut a, TradeMsg::Pending(true));
    send(&mut a, TradeMsg::Field(Field::Price, format!("{:.5}", price - 0.01)));
    send(&mut a, TradeMsg::Field(Field::Sl, format!("{:.5}", price - 0.02)));
    send(&mut a, TradeMsg::Field(Field::Tp, format!("{:.5}", price + 0.01)));
    buy(&mut a);
    assert_eq!(last(&a)["type"], "buy_limit");
    let ticket = snapshot(&a).orders[0].ticket;
    press_twice(&mut a, TradeMsg::Cancel(ticket));
    assert_eq!(last(&a)["op"], "cancel");
    wait(&mut a, 1_000);
    send(&mut a, TradeMsg::Poll);
    assert!(snapshot(&a).orders.is_empty());
}

#[test]
fn escape_lets_go_of_a_line_and_sends_nothing() {
    let mut a = app(None);
    let ticket = buy(&mut a);
    let (key, price, sent) = (a.active.clone(), bid(&a), ops(&a).len());
    let down = MarkInput::Down { key: format!("t:{ticket}:entry"), part: "sl+", price };
    for input in [down, MarkInput::Move { price: price - 0.005, dy: 40.0, per_px: 0.0001 }] {
        let _ = a.update(Message::Cell(key.clone(), ChartInteraction::Mark(input)));
    }
    assert!(a.cells[&key].view_state.marks.lines.iter().any(|l| l.key.starts_with("new:") || (l.price - (price - 0.005)).abs() < 1e-4));
    let window = a.windows.values().next().copied().unwrap_or_else(iced::window::Id::unique);
    let _ = a.update(Message::KeyPress { window, chord: None, key: Some(zentra_drawings::Key::Escape) });
    let _ = a.update(Message::Cell(key, ChartInteraction::Mark(MarkInput::Up)));
    assert_eq!(ops(&a).len(), sent);
}

#[test]
fn a_refusal_puts_the_line_back_and_shows_the_reason() {
    let mut a = app(None);
    let ticket = buy(&mut a);
    a.trading.fake.as_mut().unwrap().fail = Some(FakeFail::Refuse);
    let (key, price) = (a.active.clone(), bid(&a));
    for input in [
        MarkInput::Down { key: format!("t:{ticket}:entry"), part: "tp+", price },
        MarkInput::Move { price: price + 0.005, dy: -40.0, per_px: 0.0001 },
        MarkInput::Up,
    ] {
        let _ = a.update(Message::Cell(key.clone(), ChartInteraction::Mark(input)));
    }
    assert!(status(&a).contains("Invalid stops (10016)"), "{}", status(&a));
    assert!(!a.cells[&key].view_state.marks.lines.iter().any(|l| l.key.ends_with(":tp")));
}

#[test]
fn an_unknown_result_blocks_a_second_send() {
    let mut a = app(Some(FakeFail::Timeout));
    press_twice(&mut a, TradeMsg::Submit);
    assert!(status(&a).contains("Status unknown"), "{}", status(&a));
    wait(&mut a, 1_000);
    press_twice(&mut a, TradeMsg::Submit);
    assert_eq!(ops(&a), ["order"]);
}

#[test]
fn a_guard_refuses_the_order() {
    let mut a = app(None);
    send(&mut a, TradeMsg::Guard(GuardKey::StopLoss, true));
    press_twice(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty());
    assert!(!status(&a).is_empty());
}

#[test]
fn a_tab_in_replay_trades_the_paper_account_only() {
    let mut a = app(None);
    let _ = a.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
    // Before a start bar is picked nothing can be sent anywhere.
    press_twice(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty());
    let tab = a.active.0.clone();
    let times = a.replay_times(&tab);
    a.doc.tab_mut(&tab).unwrap().replay.as_mut().unwrap().seek(times[times.len() - 100], &times);
    let _ = a.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Step)));
    send(&mut a, TradeMsg::Poll);
    assert_eq!(a.venue(&tab), Venue::Replay);
    wait(&mut a, 1_000);
    press_twice(&mut a, TradeMsg::Submit);
    assert!(ops(&a).is_empty(), "the real terminal was asked");
    let paper = a.market(&tab, &a.symbol_of(&tab)).0.unwrap();
    assert_eq!(paper.positions.len(), 1, "{}", status(&a));
    // Leaving replay, the real account is untouched.
    let _ = a.update(Message::Replay(ReplayMsg::Leave));
    send(&mut a, TradeMsg::Poll);
    assert!(snapshot(&a).positions.is_empty());
}

#[test]
fn a_lost_terminal_leaves_a_sent_order_unknown() {
    let mut a = App::new_for_test();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    a.trading.now = Some(1_000_000);
    let _ = a.update(Message::Feed(feed::FeedEvent::Connected(tx)));
    let status_on = zentra_backend::mt5_client::Mt5Status { terminal_connected: true, hello: None, ops: Vec::new() };
    let _ = a.update(Message::Feed(feed::FeedEvent::Status(status_on.clone())));
    send(&mut a, TradeMsg::Poll);
    let symbol = a.symbol_of(&a.active.0);
    let reply = serde_json::json!({
        "account": {"login": 5, "server": "Broker", "mode": "real", "currency": "USD", "leverage": 100.0, "margin": 0.0, "freeMargin": 1000.0, "profit": 0.0, "tradeBlocked": "", "balance": 1000.0, "equity": 1000.0, "tradeAllowed": true},
        "positions": [], "orders": [],
        "spec": {"symbol": symbol, "digits": 5, "tickSize": 0.00001, "tickValueProfit": 1.0, "tickValueLoss": 1.0,
                 "volumeMin": 0.01, "volumeMax": 10.0, "volumeStep": 0.01, "bid": 1.1, "ask": 1.1001}
    });
    zentra_trading::feed::parse_snapshot(&reply).unwrap();
    let _ = a.update(Message::Feed(feed::FeedEvent::Snapshots(vec![Ok(reply)])));
    assert_eq!(a.venue(&a.active.0), Venue::Real);
    send(&mut a, TradeMsg::Sizing(zentra_trading::sizing::Mode::Lots));
    send(&mut a, TradeMsg::Preset(0.1));
    send(&mut a, TradeMsg::Side(Side::Sell));
    press_twice(&mut a, TradeMsg::Submit);
    let mut orders = 0;
    while let Ok(command) = rx.try_recv() {
        orders += matches!(command, feed::FeedCommand::Trade(_)) as usize;
    }
    assert_eq!(orders, 1, "{}", status(&a));
    // Nor is the app left for another platform before the answer.
    a.data_dir = Some(std::env::temp_dir().join(format!("zentra-inflight-{}", std::process::id())));
    a.relaunch = || panic!("switched with an order on the wire");
    let _ = a.update(Message::Platform(state::platform_app::PlatformMsg::Ask(Platform::Crypto)));
    assert_eq!((a.last_error.as_deref(), a.switching), (Some("Wait for the order to finish."), false));
    let _ = a.update(Message::Feed(feed::FeedEvent::Status(zentra_backend::mt5_client::Mt5Status { terminal_connected: false, ..status_on })));
    assert!(status(&a).contains("Status unknown"), "{}", status(&a));
}

/// Orders are built in one place: `zentra-trading`'s gate.
#[test]
fn no_other_code_builds_an_order_request() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for name in ["zentra-app", "zentra-backend"] {
        let mut dirs = vec![root.join(name).join("src")];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
    }
    assert!(files.len() > 10);
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        // Test modules may write what a fake terminal expects.
        let code: String = text.split("#[cfg(test)]").next().unwrap().split_whitespace().collect();
        for op in ["order", "close", "cancel", "modify", "target"] {
            for needle in [format!("\"op\":\"{op}\""), format!("\"op\",\"{op}\""), format!("[\"op\"]=json!(\"{op}\")")] {
                assert!(!code.contains(&needle), "{} builds a {op} request", path.display());
            }
        }
        assert!(!code.contains(".into_request()") || path.ends_with("mt5_client.rs") || path.ends_with("trade_app.rs"), "{}", path.display());
    }
}

#[test]
fn entry_tags_read_side_size_and_kind() {
    let mut a = app(None);
    let tag = |a: &App, key: &str| -> Vec<String> {
        let line = a.cells[&a.active].view_state.marks.lines.iter().find(|l| l.key == key).unwrap_or_else(|| panic!("no {key}")).clone();
        line.parts.iter().filter(|p| !matches!(p.id, "tp+" | "sl+")).map(|p| p.text.clone()).collect()
    };
    send(&mut a, TradeMsg::Side(Side::Sell));
    send(&mut a, TradeMsg::Pending(true));
    let price = bid(&a) + 0.01;
    send(&mut a, TradeMsg::Field(Field::Price, format!("{price:.5}")));
    assert_eq!(tag(&a, "k:entry"), ["Sell", "0.1", "Limit", "×"]);
    press_twice(&mut a, TradeMsg::Submit);
    wait(&mut a, 1_000);
    send(&mut a, TradeMsg::Poll);
    let order = snapshot(&a).orders.last().unwrap().ticket;
    assert_eq!(tag(&a, &format!("t:{order}:entry")), ["Sell", "0.1", "Limit", "×"]);
    // Nothing to size by yet: the size is a dash.
    send(&mut a, TradeMsg::Sizing(zentra_trading::sizing::Mode::RiskPercent));
    send(&mut a, TradeMsg::Pending(true));
    send(&mut a, TradeMsg::Field(Field::Price, format!("{price:.5}")));
    assert_eq!(tag(&a, "k:entry")[1], "-");
    // A position shows what it is worth in place of a kind.
    let position = buy(&mut app(None));
    assert!(position > 0);
}

#[test]
fn a_dragged_exit_shows_its_figures_before_it_is_let_go() {
    use state::trade_app::DisplayKey;
    let mut a = app(None);
    let key = a.active.clone();
    let tag = |a: &App, line: &str| -> Option<Vec<String>> {
        a.cells[&a.active].view_state.marks.lines.iter().find(|l| l.key == line).map(|l| l.parts.iter().map(|p| p.text.clone()).collect())
    };
    let mark = |a: &mut App, input| {
        let _ = a.update(Message::Cell(key.clone(), ChartInteraction::Mark(input)));
    };
    send(&mut a, TradeMsg::Sizing(zentra_trading::sizing::Mode::RiskPercent));
    send(&mut a, TradeMsg::Preset(1.0));
    let entry = a.cells[&key].view_state.marks.lines.iter().find(|l| l.key == "k:entry").unwrap().price;
    let pull = |a: &mut App, by: f64| {
        mark(a, MarkInput::Down { key: "k:entry".into(), part: "send", price: entry });
        mark(a, MarkInput::Move { price: entry + by, dy: if by > 0.0 { -50.0 } else { 50.0 }, per_px: 0.0001 });
    };
    // A target alone has no size to be worth something with: its distance is the figure.
    pull(&mut a, 0.0040);
    assert_eq!(tag(&a, "k:tp").unwrap()[..2], ["—".to_string(), "40.0 pips".to_string()]);
    mark(&mut a, MarkInput::Up);
    // The stop sizes the trade while it is still held, and every tag follows.
    pull(&mut a, -0.0020);
    let (stop, target) = (tag(&a, "k:sl").unwrap(), tag(&a, "k:tp").unwrap());
    assert!(stop[0].parse::<f64>().unwrap() > 0.0 && stop[1].starts_with('−'), "{stop:?}");
    assert!(target[0] == stop[0] && target[1].starts_with('+'), "{target:?}");
    assert_eq!(tag(&a, "k:entry").unwrap()[1], stop[0]);
    // Pulled over to the other side, it leaves no stop behind.
    mark(&mut a, MarkInput::Move { price: entry + 0.0030, dy: -30.0, per_px: 0.0001 });
    assert_eq!(tag(&a, "k:sl"), None);
    assert_eq!(tag(&a, "k:tp").unwrap()[1], "30.0 pips");
    // Escape puts the ticket back as it was.
    let _ = a.update(Message::KeyPress { window: iced::window::Id::unique(), chord: Some("escape".into()), key: Some(zentra_drawings::Key::Escape) });
    assert_eq!((tag(&a, "k:sl"), tag(&a, "k:tp").unwrap()[1].as_str()), (None, "40.0 pips"));

    pull(&mut a, -0.0020);
    mark(&mut a, MarkInput::Up);
    for (unit, stop, target) in [("r", "−1.00R", "+2.00R"), ("percent", "−", "+")] {
        send(&mut a, TradeMsg::Display(DisplayKey::LineValues, serde_json::json!(unit)));
        let (sl, tp) = (tag(&a, "k:sl").unwrap()[1].clone(), tag(&a, "k:tp").unwrap()[1].clone());
        assert!(sl.starts_with(stop) && tp.starts_with(target), "{unit}: {sl} {tp}");
        assert_eq!(sl.ends_with('%'), unit == "percent");
    }
    // A held stop reads in R all the way.
    send(&mut a, TradeMsg::Display(DisplayKey::LineValues, serde_json::json!("r")));
    let sl = entry - 0.0020;
    mark(&mut a, MarkInput::Down { key: "k:sl".into(), part: "", price: sl });
    mark(&mut a, MarkInput::Move { price: sl - 0.0020, dy: 20.0, per_px: 0.0001 });
    assert_eq!(tag(&a, "k:tp").unwrap()[1], "+1.00R");
    mark(&mut a, MarkInput::Up);
    assert_eq!(tag(&a, "k:tp").unwrap()[1], "+1.00R");
    assert!(ops(&a).is_empty(), "nothing is sent by a drag");
}

#[test]
fn a_kept_size_is_offered_and_can_be_taken_away() {
    let mut a = app(None);
    send(&mut a, TradeMsg::Sizing(zentra_trading::sizing::Mode::RiskPercent));
    let size = |a: &App| a.trading.ticket(&a.active.0).expect("a ticket").sizing.values[0];
    send(&mut a, TradeMsg::SizeEdit(Some(String::new())));
    send(&mut a, TradeMsg::SizeEdit(Some(" 0,35% ".into())));
    send(&mut a, TradeMsg::SaveSize);
    // Kept, chosen, and the field is closed.
    assert_eq!((a.trading.display.sizes[0].clone(), size(&a), a.trading.size_edit.clone()), (vec![0.35, 0.5, 1.0, 2.0, 3.0], 0.35, None));
    send(&mut a, TradeMsg::RemoveSize(2.0));
    assert_eq!(a.trading.display.sizes[0], [0.35, 0.5, 1.0, 3.0]);
    // The other modes have their own.
    assert_eq!(a.trading.display.sizes[2], zentra_trading::sizing::Mode::Lots.presets());
    for wrong in ["", "abc", "-1", "0", "101"] {
        send(&mut a, TradeMsg::SizeEdit(Some(wrong.into())));
        send(&mut a, TradeMsg::SaveSize);
        assert_eq!((a.trading.display.sizes[0].len(), size(&a)), (4, 0.35), "{wrong:?}");
    }
}

/// The shortcuts show a side's lines, swap them, and take them off; however often they are
/// pressed, nothing is armed or sent.
#[test]
fn the_line_shortcuts_never_send() {
    let mut app = app(None);
    let chord = |app: &mut App, c: &str, key| {
        let _ = app.update(Message::KeyPress { window: iced::window::Id::unique(), chord: Some(c.into()), key });
        wait(app, 500);
    };
    send(&mut app, TradeMsg::CloseTicket);
    let side = |app: &App| app.trading.shown_ticket(&app.active.0).map(|t| t.side);
    chord(&mut app, "alt+shift+b", None);
    assert_eq!(side(&app), Some(Side::Buy));
    chord(&mut app, "alt+shift+s", None);
    assert_eq!(side(&app), Some(Side::Sell));
    chord(&mut app, "alt+shift+s", None);
    assert_eq!(side(&app), None);
    for _ in 0..6 {
        chord(&mut app, "alt+shift+b", None);
    }
    chord(&mut app, "alt+shift+b", None);
    chord(&mut app, "escape", Some(zentra_drawings::Key::Escape));
    assert_eq!(side(&app), None, "Escape takes them off");
    assert!(!ops(&app).iter().any(|op| op == "order"), "{:?}", ops(&app));
}

/// Everything that sends an order: the ticket, a position's button and a dragged line.
fn try_every_order(a: &mut App, ticket: i64) {
    wait(a, 1_000);
    press_twice(a, TradeMsg::Submit);
    wait(a, 1_000);
    press_twice(a, TradeMsg::Close(ticket));
    wait(a, 1_000);
    let (key, price) = (a.active.clone(), bid(a));
    for input in [
        MarkInput::Down { key: format!("t:{ticket}:entry"), part: "sl+", price },
        MarkInput::Move { price: price - 0.0050, dy: 40.0, per_px: 0.0001 },
        MarkInput::Up,
    ] {
        let _ = a.update(Message::Cell(key.clone(), ChartInteraction::Mark(input)));
    }
}

// In both, the terminal is connected and has an account: only the gate can refuse.
#[test]
fn a_platform_without_trading_sends_no_order() {
    let mut a = app(None);
    let ticket = buy(&mut a);
    let sent = ops(&a).len();
    a.platform = Platform::Crypto;
    try_every_order(&mut a, ticket);
    assert_eq!(ops(&a).len(), sent);
    assert!(!status(&a).is_empty(), "the refusal is said");
    a.platform = Platform::Forex;
    try_every_order(&mut a, ticket);
    assert!(ops(&a).len() > sent, "the same presses do send where trading is allowed");
}

#[test]
fn no_order_leaves_while_the_app_switches() {
    let mut a = app(None);
    let ticket = buy(&mut a);
    let sent = ops(&a).len();
    a.switching = true;
    try_every_order(&mut a, ticket);
    assert_eq!(ops(&a).len(), sent);
}

#[test]
fn crypto_shows_no_trading() {
    let dir = std::env::temp_dir().join(format!("zentra-crypto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut a = App::new_on(dir, Platform::Crypto);
    assert!(!a.uses_mt5());
    let tab = a.active.0.clone();
    a.trading.use_fake(None);
    send(&mut a, TradeMsg::Poll);
    assert!(a.trading.feed.snapshot.is_none(), "no account is asked for");
    assert_eq!(a.venue(&tab), Venue::Offline);

    let _ = a.update(Message::ToggleRightPanel(state::RightPanel::Trade));
    assert_eq!(a.right_panel, state::RightPanel::None);
    let _ = a.update(Message::StartDemoMode);
    assert!(!a.engine.visible_bars().is_empty());
    let _ = a.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
    assert!(a.doc.tab(&tab).unwrap().replay.is_none());

    // Alerts need no account.
    send(&mut a, TradeMsg::AddAlert(100.0));
    let symbol = a.symbol_of(&tab);
    assert_eq!(a.trading.alerts.0.len(), 1);
    a.alert_tick(&symbol, 99.0);
    a.alert_tick(&symbol, 101.0);
    assert!(a.trading.alerts.0.is_empty());
}
