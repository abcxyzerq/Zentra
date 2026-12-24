//! Ported from desktop-algo-runner.test.ts, desktop-strategy-links.test.ts and
//! desktop-wire-route.test.ts. No terminal is involved: replies are fed to the pure runner.

mod common;

use common::*;
use serde_json::{Value, json};
use zentra_algo::live_runner::*;
use zentra_algo::properties::Sizing;
use zentra_algo::reconcile::WantSide;
use zentra_algo::script::{Inputs, ScriptTarget};
use zentra_algo::strategy_links::*;
use zentra_algo::wire_route::*;

#[test]
fn stops_waits_or_retries_by_error_code() {
    assert_eq!(live_error_action(None, 0), LiveErrorAction::Stop);
    for code in ["bad-magic", "too-large", "trading-off", "symbol-busy", "unknown-symbol", "bad-side", "bad-volume", "unknown-op", "unsupported-timeframe"] {
        assert_eq!(live_error_action(Some(code), 1), LiveErrorAction::Stop, "{code}");
    }
    for code in ["timeout", "bridge-offline", "terminal-offline", "disposed", "history-loading"] {
        assert_eq!(live_error_action(Some(code), 0), LiveErrorAction::Wait, "{code}");
    }
    for code in ["trade-failed", "error", "something-new"] {
        assert_eq!(live_error_action(Some(code), MAX_TRADE_FAILURES - 1), LiveErrorAction::Retry);
        assert_eq!(live_error_action(Some(code), MAX_TRADE_FAILURES), LiveErrorAction::Stop);
    }
}

fn strategy() -> LiveStrategy {
    LiveStrategy {
        key: "s1".into(),
        id: "s1".into(),
        name: "MA cross".into(),
        source: "strategy".into(),
        symbol: "EURUSD".into(),
        timeframe: "60".into(),
        magic: 770_000,
        inputs: Inputs::new(),
        since: 0,
        sizing: None,
        sized: None,
        extra: Default::default(),
    }
}

fn online() -> LiveRunner {
    let mut r = LiveRunner::default();
    assert!(r.on_status(true).is_empty());
    r.start(strategy());
    r
}

fn error(code: &str, message: &str) -> LiveError {
    LiveError { code: Some(code.into()), message: message.into() }
}

#[test]
fn keeps_a_run_through_connection_errors_and_stops_after_repeated_refusals() {
    let mut runner = online();
    let script = [("timeout", "slow"), ("trade-failed", "Market is closed"), ("trade-failed", "Market is closed"), ("terminal-offline", "gone")];
    for (i, (code, message)) in script.into_iter().enumerate() {
        let ticket = runner.on_bar("s1", i as i64 + 1).unwrap();
        assert!(runner.finish(&ticket, Err(error(code, message)), 0).stopped.is_none());
    }
    assert_eq!(runner.list().len(), 1);
    assert_eq!(runner.list()[0].error.as_deref(), Some("gone"));
    let ticket = runner.on_bar("s1", 5).unwrap();
    let (state, why) = runner.finish(&ticket, Err(error("trade-failed", "Market is closed")), 0).stopped.unwrap();
    assert_eq!((state.strategy, why.as_str()), (strategy(), "Market is closed"));
    assert!(runner.list().is_empty());
}

#[test]
fn stops_at_once_on_a_refusal_the_user_must_fix_and_on_a_script_error() {
    for code in [Some("bad-magic"), None] {
        let mut runner = online();
        let ticket = runner.on_bar("s1", 1).unwrap();
        let out = runner.finish(&ticket, Err(LiveError { code: code.map(Into::into), message: "no".into() }), 0);
        assert!(out.stopped.is_some() && runner.list().is_empty());
    }
}

#[test]
fn reruns_with_new_code_and_never_twice_at_once() {
    let mut runner = online();
    let first = runner.on_bar("s1", 1).unwrap();
    // Busy: the change waits for the reply. The same or an older bar does nothing.
    assert!(runner.update("s1", |s| s.source = "new".into()).is_none());
    assert!(runner.on_bar("s1", 1).is_none());
    let again = runner.finish(&first, Ok(None), 0).again.unwrap();
    assert_eq!((again.strategy.source.as_str(), again.strategy.magic, again.forming_bar), ("new", 770_000, 1));
    runner.finish(&again, Ok(None), 0);
    assert!(runner.update("s1", |_| {}).is_some());
    assert!(runner.update("missing", |_| {}).is_none());
    assert_eq!(runner.list().len(), 1);
}

#[test]
fn waits_while_offline_and_resends_once_back() {
    let mut runner = LiveRunner::default();
    runner.start(strategy());
    assert!(runner.on_bar("s1", 1).is_none());
    let tickets = runner.on_status(true);
    assert_eq!(tickets.len(), 1);
    // A reply for a run that was restarted meanwhile is dropped.
    runner.start(strategy());
    assert!(runner.finish(&tickets[0], Err(error("bad-magic", "old")), 0).stopped.is_none());
    assert_eq!(runner.list().len(), 1);
}

#[test]
fn runs_links_side_by_side_and_hands_out_magic_numbers() {
    let mut runner = LiveRunner::default();
    runner.start(LiveStrategy { key: "a".into(), ..strategy() });
    runner.start(LiveStrategy { key: "b".into(), magic: 770_001, ..strategy() });
    assert_eq!(runner.free_magic(), 770_002);
    assert_eq!(runner.list().iter().map(|l| l.strategy.key.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    runner.stop("a");
    assert_eq!(runner.list().iter().map(|l| l.strategy.key.as_str()).collect::<Vec<_>>(), ["b"]);
    assert_eq!(runner.free_magic(), 770_000);
}

#[test]
fn loads_old_saves_without_starting_them_and_keeps_unknown_fields() {
    let saved = json!([{"id": "s9", "name": "Old", "source": "x", "symbol": "EURUSD", "timeframe": "60", "magic": 770009, "inputs": {}, "later": 1}, {"broken": true}]);
    let runs = load_saved(&saved, 42);
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].key.as_str(), runs[0].since), ("s9", 42));
    assert!(load_saved(&json!("nope"), 0).is_empty());
    assert!(LiveRunner::default().list().is_empty());
    let mut runner = LiveRunner::default();
    runner.start(runs[0].clone());
    assert_eq!(runner.saved()[0]["later"], json!(1));
}

fn target(volume: f64) -> ScriptTarget {
    ScriptTarget { signal: opt(&[1.0, f64::NAN]), volume: some(&[volume; 2]), sl: vec![None; 2], tp: vec![None; 2], sized: Some(false) }
}

fn sizing(size: f64, sizing: Sizing, pyramiding: u32, from_script: bool) -> Option<LiveSizing> {
    Some(LiveSizing { size, sizing, pyramiding, from_script })
}

#[test]
fn sizes_a_new_signal_once_and_sends_the_pyramiding() {
    let bars = [flat(1, 1.0), flat(2, 1.0), flat(3, 1.0)];
    let mut runner = LiveRunner::default();
    runner.on_status(true);
    runner.start(LiveStrategy { sizing: sizing(1.0, Sizing::Risk, 2, false), ..strategy() });
    let mut asked = 0;
    let mut sent = Value::Null;
    for time in [3, 4] {
        let ticket = runner.on_bar("s1", time).unwrap();
        let closed = closed_bars(&bars, ticket.forming_bar);
        let (want, signal) = wish(&target(0.1), &closed[..2]).unwrap();
        let volume = send_volume(&ticket.strategy, &want, signal).unwrap_or_else(|| {
            asked += 1;
            runner.sized(&ticket, zentra_algo::live_runner::Sized { entry: signal, volume: 0.3 });
            0.3
        });
        sent = target_message(&ticket.strategy, &want, volume, signal);
        runner.finish(&ticket, Ok(Some((want, false))), 0);
    }
    assert_eq!(asked, 1);
    assert_eq!(sent, json!({"magic": 770000, "symbol": "EURUSD", "side": "long", "volume": 0.3, "pyramiding": 2, "sl": 0.0, "tp": 0.0, "entry": 1, "comment": "MA cross"}));
    assert_eq!(runner.list()[0].sent.as_ref().unwrap().want.side, WantSide::Long);
}

#[test]
fn keeps_the_script_volume_when_sizing_from_the_script() {
    let (want, signal) = wish(&target(0.2), &[flat(1, 1.0), flat(2, 1.0)]).unwrap();
    let s = LiveStrategy { sizing: sizing(1.0, Sizing::Lots, 1, true), ..strategy() };
    assert_eq!(send_volume(&s, &want, signal), Some(0.2));
    assert_eq!(target_message(&s, &want, 0.2, signal)["pyramiding"], json!(1));
    assert!(wish(&target(0.2), &[]).is_none());
}

#[test]
fn reads_a_broken_save_and_drops_dangling_links() {
    assert_eq!(read_canvas(&json!("nope")), Canvas::default());
    let c = read_canvas(&json!({
        "charts": [{"id": "c1", "symbol": "mt5:EURUSD", "timeframe": "60", "x": 1, "y": 2, "note": "kept"}, {"id": "bad"}],
        "strategies": [{"id": "s1", "x": 3, "y": 4}],
        "links": [
            {"id": "l1", "strategyId": "s1", "chartId": "c1", "magic": 770000, "inputs": {"a": 1}},
            {"id": "l2", "strategyId": "s1", "chartId": "c1", "magic": 770001},
            {"id": "l3", "strategyId": "gone", "chartId": "c1", "magic": 770002}
        ],
        "shared": {"size": 2, "sizing": "risk", "pyramiding": 99},
        "later": true
    }));
    assert_eq!(c.charts.len(), 1);
    assert_eq!(c.links.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["l1"]);
    assert!(c.links[0].sizing.is_none());
    assert_eq!(c.shared, sizing(2.0, Sizing::Risk, 50, true).unwrap());
    let saved = serde_json::to_value(&c).unwrap();
    assert_eq!((&saved["later"], &saved["charts"][0]["note"], &saved["links"][0]["strategyId"], &saved["shared"]["fromScript"]), (&json!(true), &json!("kept"), &json!("s1"), &json!(true)));
    assert_eq!(read_canvas(&saved), c);
}

fn link(c: &Canvas, id: &str, strategy: &str, chart: &str) -> Link {
    Link { id: id.into(), strategy_id: strategy.into(), chart_id: chart.into(), magic: c.free_magic(&[]), inputs: Inputs::new(), sizing: None, stopped: None, extra: Default::default() }
}

#[test]
fn links_many_to_many_each_pair_once() {
    let mut c = Canvas::default();
    c.add_strategy("s1", None);
    c.add_strategy("s2", None);
    let a = c.add_chart("mt5:EURUSD", "60", None, 1);
    let b = c.add_chart("mt5:US30", "15", None, 1);
    assert_ne!(a, b);
    assert!(c.can_link("s1", &a));
    let l = link(&c, "l1", "s1", &a);
    c.links.push(l);
    assert!(c.can_link("s2", &a) && !c.can_link("s1", &a) && c.can_link("s1", &b) && !c.can_link("missing", &b));
    assert_eq!(c.free_magic(&[770_001]), 770_002);
    assert!(c.charts[1].y > c.charts[0].y);
    assert_eq!(c.links_of_chart(&a).len(), 1);
    assert_eq!(c.effective_sizing(&c.links[0]), &c.shared);
    let custom = Link { sizing: sizing(1.0, Sizing::Equity, 3, false), ..c.links[0].clone() };
    assert_eq!(Some(c.effective_sizing(&custom).clone()), custom.sizing);
    assert_eq!(c.remove_strategy("s1").iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["l1"]);
    assert!(c.links.is_empty());
    assert_eq!(c.charts.len(), 2);
}

#[test]
fn brings_old_runs_and_chart_strategies_onto_the_canvas_once() {
    let mut c = Canvas::default();
    let run = |key: &str, symbol: &str, magic| LiveStrategy { key: key.into(), id: key.into(), symbol: symbol.into(), magic, ..strategy() };
    let runs = [run("s1", "EURUSDc", 770_000), run("s2", "US30", 770_003)];
    let on_charts = [
        ChartStrategy { script_id: "s1".into(), symbol: "mt5:EURUSDc".into(), timeframe: "60".into(), inputs: Inputs::new() },
        ChartStrategy { script_id: "s3".into(), symbol: "mt5:GBPUSD".into(), timeframe: "15".into(), inputs: Inputs::new() },
    ];
    assert!(c.migrate(&runs, &on_charts, 1));
    assert_eq!(c.links.iter().map(|l| (l.strategy_id.as_str(), l.magic)).collect::<Vec<_>>(), [("s1", 770_000), ("s2", 770_003), ("s3", 770_001)]);
    assert_eq!(c.links[0].id, "s1");
    assert_eq!(c.charts.iter().map(|n| n.symbol.as_str()).collect::<Vec<_>>(), ["mt5:EURUSDc", "mt5:US30", "mt5:GBPUSD"]);
    assert!(!c.migrate(&runs, &on_charts, 2));
}

#[test]
fn finds_a_free_spot() {
    let r = |x, y| Rect { x, y, w: 200.0, h: 100.0 };
    let boxes = [r(0.0, 0.0), r(0.0, 116.0), r(400.0, 0.0)];
    assert_eq!(clear_spot(&boxes, 50.0, 20.0, 200.0, 100.0), (50.0, 232.0));
    assert_eq!(clear_spot(&boxes, 220.0, 0.0, 100.0, 100.0), (220.0, 0.0));
}

fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

fn crosses(p: Pt, q: Pt, r: Rect) -> bool {
    p.x.max(q.x) > r.x && p.x.min(q.x) < r.x + r.w && p.y.max(q.y) > r.y && p.y.min(q.y) < r.y + r.h
}

#[test]
fn routes_wires_around_cards() {
    assert_eq!(route_wire(pt(0.0, 50.0), Port::Right, pt(400.0, 50.0), Port::Left, &[]).unwrap(), [pt(0.0, 50.0), pt(400.0, 50.0)]);
    let card = Rect { x: 150.0, y: 0.0, w: 120.0, h: 120.0 };
    let path = route_wire(pt(0.0, 60.0), Port::Right, pt(420.0, 60.0), Port::Left, &[card]).unwrap();
    assert_eq!((path[0], path[path.len() - 1]), (pt(0.0, 60.0), pt(420.0, 60.0)));
    for w in path.windows(2) {
        assert!(w[0].x == w[1].x || w[0].y == w[1].y);
        assert!(!crosses(w[0], w[1], card));
    }
    let chart = Rect { x: 0.0, y: 0.0, w: 300.0, h: 200.0 };
    let strat = Rect { x: -400.0, y: 0.0, w: 200.0, h: 100.0 };
    let path = route_wire(pt(300.0, 20.0), Port::Right, pt(-200.0, 40.0), Port::Right, &[chart, strat]).unwrap();
    assert!(path[1].x > 300.0 && path[path.len() - 2].x > -200.0);
    for w in path.windows(2) {
        assert!(!crosses(w[0], w[1], chart) && !crosses(w[0], w[1], strat));
    }
    assert!(route_wire(pt(0.0, 0.0), Port::Right, pt(100_000.0, 100_000.0), Port::Left, &[]).is_none());
}

#[test]
fn keeps_only_the_turns_and_finds_the_middle() {
    let pts = [pt(0.0, 0.0), pt(10.0, 0.0), pt(20.0, 0.0), pt(20.0, 10.0), pt(20.0, 10.0), pt(20.0, 30.0)];
    assert_eq!(corners(&pts), [pt(0.0, 0.0), pt(20.0, 0.0), pt(20.0, 30.0)]);
    assert_eq!(midpoint(&[pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)]), pt(10.0, 0.0));
}
