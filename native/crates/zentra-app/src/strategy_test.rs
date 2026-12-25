//! The live runner against a fake sender: what reaches ZentraAlgo, and what never does.

use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use zentra_trading::route::Op;

use super::*;
use crate::state::script_store::SavedScript;

const LONG: &str = "strategy('T', { volume: 0.1 });
const s = new Array(close.length).fill(null);
s[0] = 1;
target(s);";
const HOUR: i64 = 3_600_000;

struct Rig {
    app: App,
    wire: UnboundedReceiver<AlgoCommand>,
    link: String,
}

fn bars(n: i64) -> Vec<Ohlcv> {
    (0..n).map(|i| Ohlcv { time_ms: i * HOUR, open: 1.1, high: 1.101, low: 1.099, close: 1.1, volume: 1.0 }).collect()
}

fn connect(app: &mut App) -> UnboundedReceiver<AlgoCommand> {
    let (tx, wire) = unbounded_channel();
    app.algo_event(AlgoEvent::Connected(tx));
    let account = app.account_key();
    app.algo_event(AlgoEvent::Status { terminal: true, account });
    wire
}

/// A terminal that answers from fixtures: nothing is connected.
fn account(app: &mut App) {
    app.trading.use_reference();
    app.poll_trading();
    assert!(app.account_key().is_some());
}

fn add_link(app: &mut App, source: &str) -> String {
    let script = SavedScript::new("T", source);
    let id = script.id.clone();
    app.scripts.save(script, 0);
    let c = &mut app.strategies.canvas;
    let chart = c.add_chart("mt5:EURUSD", "60", Some((0.0, 0.0)), 1);
    c.add_strategy(&id, Some((500.0, 0.0)));
    let link = format!("link-{id}");
    c.links.push(Link { id: link.clone(), strategy_id: id, chart_id: chart, magic: 880_001, inputs: Inputs::new(), sizing: None, stopped: None, extra: Default::default() });
    link
}

fn rig(source: &str) -> Rig {
    let mut app = App::new_for_test();
    account(&mut app);
    let wire = connect(&mut app);
    let link = add_link(&mut app, source);
    app.update_strategy(StrategyMsg::AskLive(link.clone()));
    app.update_strategy(StrategyMsg::ConfirmLive);
    assert!(app.strategies.running(&link).is_some());
    // The symbol's details are asked for once a run watches it.
    app.poll_trading();
    app.poll_trading();
    Rig { app, wire, link }
}

impl Rig {
    fn commands(&mut self) -> Vec<AlgoCommand> {
        std::iter::from_fn(|| self.wire.try_recv().ok()).collect()
    }

    fn sent(&mut self) -> Vec<(u64, StrategyTarget)> {
        self.commands()
            .into_iter()
            .filter_map(|c| match c {
                AlgoCommand::Trade(order) => match order.op() {
                    Op::Target(t) => Some((order.id(), t.clone())),
                    other => panic!("not a target: {other:?}"),
                },
                _ => None,
            })
            .collect()
    }

    /// A bar closes; returns the id of the history it asks for.
    fn bar(&mut self, n: i64) -> u64 {
        self.app.algo_event(AlgoEvent::Bar { symbol: "EURUSD".into(), tf: "60".into(), time: n * HOUR });
        let ids: Vec<u64> = self.commands().into_iter().filter_map(|c| if let AlgoCommand::Bars { id, .. } = c { Some(id) } else { None }).collect();
        *ids.last().expect("history asked")
    }

    fn history(&mut self, id: u64, n: i64) {
        self.app.algo_event(AlgoEvent::Bars { id, bars: Ok(bars(n + 1)) });
    }

    fn settle(&mut self) {
        for _ in 0..1000 {
            self.app.strategy_scripts();
            if self.app.strategies.running.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the script did not finish");
    }

    fn close_bar(&mut self, n: i64) -> Vec<(u64, StrategyTarget)> {
        let id = self.bar(n);
        self.history(id, n);
        self.settle();
        self.sent()
    }
}

#[test]
fn a_confirmed_run_sends_its_target_through_the_gate() {
    let mut r = rig(LONG);
    let sent = r.close_bar(5);
    assert_eq!(sent.len(), 1, "{:?} {:?}", r.app.notice, r.app.strategies.running(&r.link).map(|s| s.error.clone()));
    let target = &sent[0].1;
    assert_eq!((target.magic, target.side, target.volume), (880_001, Some(Side::Buy), 0.1));
}

#[test]
fn the_script_runs_off_the_ui_thread() {
    let mut r = rig(LONG);
    let id = r.bar(5);
    r.history(id, 5);
    // The message is over and the script's answer has not been taken: nothing waited for it.
    assert_eq!(r.app.strategies.running.len(), 1);
    assert!(r.sent().is_empty());
    r.settle();
    assert_eq!(r.sent().len(), 1);
}

#[test]
fn a_run_stopped_or_disconnected_while_its_script_runs_sends_nothing() {
    let mut r = rig(LONG);
    let id = r.bar(5);
    r.history(id, 5);
    r.app.update_strategy(StrategyMsg::Pause(r.link.clone()));
    r.settle();
    assert!(r.sent().is_empty());

    let mut r = rig(LONG);
    let id = r.bar(5);
    r.history(id, 5);
    r.app.algo_event(AlgoEvent::Status { terminal: false, account: None });
    r.settle();
    assert!(r.sent().is_empty());
}

#[test]
fn a_wish_of_changed_code_is_dropped_right_before_the_send() {
    let mut r = rig(LONG);
    let link = r.link.clone();
    let old = r.app.strategies.runner.on_bar(&link, HOUR).expect("a ticket");
    r.app.strategies.runner.update(&link, |s| drop(s.inputs.insert("n".into(), json!(1))));
    r.app.send_wish(old, Want { side: WantSide::Long, volume: 0.1, sl: 0.0, tp: 0.0, since: Some(0) }, 0.1, 0);
    assert!(r.sent().is_empty());
}

#[test]
fn saved_strategies_load_stopped_and_nothing_starts_by_itself() {
    let dir = std::env::temp_dir().join(format!("zentra-strategy-{}", std::process::id()));
    let link = {
        let mut app = App::new_in(dir.clone());
        account(&mut app);
        connect(&mut app);
        let link = add_link(&mut app, LONG);
        app.update_strategy(StrategyMsg::AskLive(link.clone()));
        app.update_strategy(StrategyMsg::ConfirmLive);
        assert!(app.strategies.running(&link).is_some());
        link
    };
    let mut app = App::new_in(dir.clone());
    account(&mut app);
    let mut wire = connect(&mut app);
    assert!(app.strategies.link(&link).is_some());
    assert!(app.strategies.runner.list().is_empty());
    app.algo_event(AlgoEvent::Bar { symbol: "EURUSD".into(), tf: "60".into(), time: HOUR });
    assert!(wire.try_recv().is_err());

    // A request from the Script panel adds a card and no more.
    let script = SavedScript::new("U", LONG);
    let id = script.id.clone();
    app.scripts.save(script, 0);
    app.add_to_strategies(&id);
    app.follow_strategies();
    assert!(app.strategies.canvas.strategies.iter().any(|s| s.id == id));
    assert!(app.strategies.runner.list().is_empty());

    // "Live" in the link dialog only asks; dismissing the question starts nothing.
    let chart = app.strategies.canvas.charts[0].id.clone();
    app.open_link(&id, &chart, None);
    app.update_strategy(StrategyMsg::StartHow(true));
    app.update_strategy(StrategyMsg::Apply);
    assert!(matches!(app.strategies.overlay, Some(Overlay::StartLive(_))));
    app.update_strategy(StrategyMsg::Close);
    app.update_strategy(StrategyMsg::ConfirmLive);
    assert!(app.strategies.runner.list().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_order_gets_a_gate_result_and_a_timeout_blocks_the_next() {
    let mut r = rig(LONG);
    let id = r.close_bar(5)[0].0;
    let timeout = Failure { code: "timeout".into(), message: "no answer".into() };
    r.app.algo_event(AlgoEvent::Traded { id, result: Err(timeout) });
    assert!(r.app.strategies.sending.is_empty());
    // Unknown whether it went through: the gate holds the next until a snapshot shows.
    assert!(r.close_bar(6).is_empty());

    let mut r = rig(LONG);
    assert_eq!(r.close_bar(5).len(), 1);
    r.app.algo_event(AlgoEvent::Status { terminal: false, account: None });
    assert!(r.app.strategies.sending.is_empty());

    let mut r = rig(LONG);
    r.wire.close();
    let link = r.link.clone();
    let ticket = r.app.strategies.runner.on_bar(&link, HOUR).expect("a ticket");
    r.app.send_wish(ticket, Want { side: WantSide::Long, volume: 0.1, sl: 0.0, tp: 0.0, since: Some(0) }, 0.1, 0);
    assert!(r.app.strategies.sending.is_empty());
}

#[test]
fn a_failed_run_or_missing_history_is_never_a_wish() {
    // Read tolerantly, this script would leave its target behind.
    let mut r = rig("strategy('T', { volume: 0.1 });\nconst s = new Array(close.length).fill(null);\ns[0] = 1;\ntarget(s);\nthrow new Error('boom');");
    assert!(r.close_bar(5).is_empty());
    assert!(r.app.strategies.running(&r.link).is_none());
    assert!(r.app.strategies.link(&r.link).is_some_and(|l| l.stopped.as_ref().is_some_and(|s| s.contains("boom"))));

    let mut r = rig(LONG);
    let id = r.bar(5);
    r.app.algo_event(AlgoEvent::Bars { id, bars: Err("history loading".into()) });
    assert!(r.sent().is_empty() && r.app.strategies.running(&r.link).is_some());
}

#[test]
fn zentra_algo_on_another_account_gets_no_order() {
    let mut r = rig(LONG);
    r.app.algo_event(AlgoEvent::Status { terminal: true, account: Some("7@Elsewhere".into()) });
    assert!(r.close_bar(5).is_empty());
}

#[test]
fn a_sized_run_takes_its_volume_from_the_account_once() {
    let mut r = rig(LONG);
    let lots = LiveSizing { size: 0.3, sizing: Sizing::Lots, pyramiding: 2, from_script: false };
    r.app.update_strategy(StrategyMsg::Shared(lots));
    let sent = r.close_bar(5);
    assert_eq!((sent[0].1.volume, sent[0].1.pyramiding), (0.3, 2));
    assert_eq!(r.app.strategies.running(&r.link).and_then(|s| s.strategy.sized).map(|s| s.volume), Some(0.3));
}

#[test]
fn a_strategy_goes_on_the_canvas_once() {
    let mut app = App::new_for_test();
    let script = SavedScript::new("T", LONG);
    let id = script.id.clone();
    app.scripts.save(script, 0);
    for _ in 0..2 {
        app.add_to_strategies(&id);
        app.follow_strategies();
    }
    assert_eq!(app.strategies.canvas.strategies.len(), 1);
    assert_eq!(app.right_panel, RightPanel::Strategies);
    assert!(app.strategies_cover());
}

#[test]
fn nothing_starts_before_the_account_is_known() {
    let mut app = App::new_for_test();
    let link = add_link(&mut app, LONG);
    app.update_strategy(StrategyMsg::AskLive(link.clone()));
    app.update_strategy(StrategyMsg::ConfirmLive);
    assert!(app.strategies.running(&link).is_none() && app.last_error.is_some());
}

#[test]
fn a_run_confirmed_on_one_account_never_trades_another() {
    let mut r = rig(LONG);
    r.app.strategies.accounts.insert(r.link.clone(), "7@Elsewhere".into());
    assert!(r.close_bar(5).is_empty());
}

#[test]
fn a_live_run_keeps_its_confirmed_code_when_the_script_or_timeframe_changes() {
    let mut r = rig(LONG);
    let run = r.app.strategies.running(&r.link).unwrap().strategy.clone();
    let mut script = r.app.scripts.get(&run.id).unwrap().clone();
    script.source = LONG.replace("= 1", "= -1");
    r.app.scripts.save(script, 1);
    let chart = r.app.strategies.link(&r.link).unwrap().chart_id.clone();
    r.app.update_strategy(StrategyMsg::Timeframe(chart, "15".into()));
    let now = &r.app.strategies.running(&r.link).unwrap().strategy;
    assert_eq!((now.timeframe.as_str(), &now.source), ("15", &run.source));
}

/// The guards want a stop, and the run holds a short under its magic.
fn refuse_new_orders_against_a_short(r: &mut Rig) {
    let key = r.app.trading.feed.snapshot.as_ref().unwrap().account.key();
    let store = r.app.trading.guard_store.as_mut().expect("guard store");
    let settings = zentra_trading::guard::GuardSettings { stop_loss: true, ..Default::default() };
    store.save(&key, &settings);
    let snapshot = r.app.trading.feed.snapshot.as_mut().unwrap();
    snapshot.positions.push(serde_json::from_value(json!({ "ticket": 1, "symbol": "EURUSD", "side": "sell", "volume": 0.1, "price": 1.1, "magic": 880_001 })).unwrap());
}

#[test]
fn a_reversal_the_guards_refuse_sends_flat_only() {
    let mut r = rig(LONG);
    refuse_new_orders_against_a_short(&mut r);
    let sent = r.close_bar(5);
    assert_eq!(sent.len(), 1, "{:?}", r.app.notice);
    let target = &sent[0].1;
    assert_eq!((target.side, target.volume, target.sl, target.tp), (None, 0.0, 0.0, 0.0));
    assert!(r.app.notice.is_some(), "the refusal is told");
}

#[test]
fn the_strategy_tab_is_no_ticket_tabs_number() {
    let mut app = App::new_for_test();
    for tab in ["a", "b", "c"] {
        app.trading.tab(tab);
        assert_ne!(app.trading.num(tab), zentra_trading::route::STRATEGY_TAB);
    }
}

#[test]
fn backtest_this_link_queues_its_script_market_and_inputs() {
    let mut r = rig(LONG);
    let link = r.app.strategies.canvas.links[0].clone();
    r.app.strategies.canvas.links[0].inputs.insert("n".into(), json!(7));
    r.app.update_strategy(StrategyMsg::Backtest(link.id));
    assert!(r.app.right_panel == RightPanel::Backtest);
    let settings = &r.app.backtest.settings;
    assert_eq!(settings.strategy, Some(link.strategy_id));
    assert_eq!((settings.symbols.clone(), settings.timeframes.clone()), (vec!["EURUSD".to_string()], vec!["60".to_string()]));
}

/// The number of the history request the canvas sent.
fn asked(wire: &mut UnboundedReceiver<crate::feed::FeedCommand>) -> u64 {
    std::iter::from_fn(|| wire.try_recv().ok())
        .find_map(|c| if let crate::feed::FeedCommand::Fetch { id, .. } = c { Some(id) } else { None })
        .expect("history asked")
}

#[test]
fn a_canvas_chart_takes_only_real_live_bars_of_its_market_and_draws_none_when_off() {
    let mut app = App::new_for_test();
    add_link(&mut app, LONG);
    let (tx, mut wire) = unbounded_channel();
    app.feed_tx = Some(tx);
    app.right_panel = RightPanel::Strategies;
    app.demo = false;
    app.offline = false;
    app.follow_strategies();
    let id = app.strategies.canvas.charts[0].id.clone();
    // Demo or fetched bars are not the terminal's until it answers: nothing is asked for yet.
    assert!(app.strategies.charts.markets().0.is_empty());
    chart::fetched(&mut app, &id, asked(&mut wire), bars(20));
    let market = ("EURUSD".to_string(), "60".to_string());
    assert!(app.strategies.charts.markets().1.contains(&market));
    let last = Ohlcv { time_ms: 20 * HOUR, open: 1.2, high: 1.2, low: 1.2, close: 1.2, volume: 1.0 };
    app.strategies.charts.live_bar("EURUSD", "60", last);
    assert!(app.strategies.charts.dirty());
    assert!(chart::flush(&mut app));
    assert!(!app.strategies.charts.dirty());
    assert_eq!(app.strategies.charts.nodes[&id].cell.engine.series.bars().last(), Some(&last));
    // Panned far away: still subscribed, not watched, nothing to draw.
    app.strategies.canvas.view.x = 100_000.0;
    app.follow_strategies();
    assert!(app.strategies.charts.markets().0.contains(&market) && app.strategies.charts.markets().1.is_empty());
    app.strategies.charts.live_bar("EURUSD", "60", last);
    assert!(!chart::flush(&mut app));
    // Closed panel: nothing is kept.
    app.right_panel = RightPanel::Backtest;
    app.follow_strategies();
    assert!(app.strategies.charts.markets().0.is_empty());
}

#[test]
fn start_from_takes_the_inputs_of_a_saved_backtest_preset() {
    let mut r = rig(LONG);
    let link = r.app.strategies.canvas.links[0].clone();
    let inputs: Inputs = [("n".to_string(), json!(9))].into_iter().collect();
    crate::state::backtest_settings::save_preset(&mut r.app.backtest.presets, &link.strategy_id, "Fast", &inputs, None, 5);
    let id = r.app.backtest_presets(&link.strategy_id)[0].id.clone();
    r.app.update_strategy(StrategyMsg::Inputs(link.id));
    r.app.update_strategy(StrategyMsg::From(format!("p:{id}")));
    let Some(Overlay::Link(form)) = &r.app.strategies.overlay else { panic!("no dialog") };
    assert_eq!(form.values, inputs);
}

#[test]
fn a_canvas_charts_settings_are_its_own_and_cancel_takes_them_back() {
    use crate::state::dialogs::DialogMsg;
    let mut app = App::new_for_test();
    add_link(&mut app, LONG);
    let chart = app.strategies.canvas.charts[0].id.clone();
    let main = app.chart_config();
    app.update_strategy(StrategyMsg::Settings(chart.clone()));
    app.update_dialog(DialogMsg::Set("upColor".into(), json!("#2962ff")));
    let look = app.strategies.canvas.charts[0].look.clone().expect("a look");
    assert_eq!(look["candles"]["up"], "#2962ff");
    assert_eq!(app.chart_config(), main, "the tab's chart is untouched");
    app.update_dialog(DialogMsg::Cancel);
    assert!(app.strategies.canvas.charts[0].look.is_none());
}

#[test]
fn a_platform_without_trading_sends_no_target() {
    use zentra_workspace::platform::Platform;
    let mut r = rig(LONG);
    r.app.platform = Platform::Crypto;
    assert!(r.close_bar(5).is_empty());
    assert!(r.app.strategies.sending.is_empty(), "nothing is left waiting for an answer");
}

mod switching {
    use super::*;
    use crate::state::Message;
    use crate::state::platform_app::PlatformMsg;
    use zentra_workspace::platform::Platform;

    thread_local!(static STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

    fn live() -> Rig {
        let mut r = rig(LONG);
        let dir = std::env::temp_dir().join(format!("zentra-switch-{}", crate::state::script_store::new_id()));
        r.app.data_dir = Some(dir);
        r.app.relaunch = || {
            STARTED.set(true);
            Ok(())
        };
        r
    }

    fn say(r: &mut Rig, m: PlatformMsg) {
        let _ = r.app.update(Message::Platform(m));
    }

    #[test]
    fn a_live_strategy_is_asked_about() {
        let mut r = live();
        say(&mut r, PlatformMsg::Ask(Platform::Crypto));
        assert_eq!((r.app.platform_ask, STARTED.get()), (Some((Platform::Crypto, 1)), false));
        say(&mut r, PlatformMsg::Cancel);
        assert!(r.app.platform_ask.is_none() && r.app.strategies.running(&r.link).is_some());
        say(&mut r, PlatformMsg::Confirm);
        assert!(!STARTED.get(), "the question is gone");
        say(&mut r, PlatformMsg::Ask(Platform::Crypto));
        let window = *r.app.windows.values().next().expect("a window");
        let _ = r.app.update(Message::KeyPress { window, chord: None, key: Some(zentra_drawings::Key::Escape) });
        assert!(r.app.platform_ask.is_none(), "Escape is a no");
        assert_eq!(r.close_bar(5).len(), 1, "it still trades");
    }

    #[test]
    fn a_confirmed_switch_starts() {
        let mut r = live();
        say(&mut r, PlatformMsg::Ask(Platform::Crypto));
        say(&mut r, PlatformMsg::Confirm);
        assert!(STARTED.get() && r.app.switching && r.app.platform_ask.is_none());
        assert!(r.close_bar(5).is_empty());
    }

    #[test]
    fn a_target_without_an_answer_blocks_the_switch() {
        let mut r = live();
        say(&mut r, PlatformMsg::Ask(Platform::Crypto));
        assert_eq!(r.close_bar(5).len(), 1, "sent while the question is open");
        say(&mut r, PlatformMsg::Confirm);
        assert!(!STARTED.get() && !r.app.switching);
        assert_eq!(r.app.last_error.as_deref(), Some("Wait for the order to finish."));
        say(&mut r, PlatformMsg::Ask(Platform::Crypto));
        assert!(!STARTED.get() && r.app.platform_ask.is_none());
    }
}
