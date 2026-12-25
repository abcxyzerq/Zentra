//! The agent tools, ported from today's `desktop-agent-*` tests. No port is opened and nothing
//! talks to a terminal: calls go straight to the app, and commands are read off a channel.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::mpsc;
use zentra_backend::mt5_client::FeedBar;

use crate::feed::{FeedCommand, FeedEvent};
use crate::state::agent_app::{AgentMsg, Request, crop, tools, work};
use crate::state::{App, Message, RightPanel};

const NAMES: &str = "add_drawing add_indicator backtest backtest_sweep delete_preset delete_script get_bars get_logs get_state inspect_chart list_drawings list_indicator_types list_scripts maximize_cell perf_sample read_script remove_drawing remove_indicator run_script save_preset save_script screenshot set_active_cell set_active_tab set_layout set_symbol set_timeframe toggle_panel update_indicator";

const STRATEGY: &str = "strategy('MA cross', { overlay: true, volume: 0.1 });
const fast = ta.ema(close, input('fast', 5, { min: 1 }));
const slow = ta.ema(close, input('slow', 12, { min: 1 }));
target(close.map((_, i) => (fast[i] > slow[i] ? 1 : -1)));";
const INDICATOR: &str = "plot(ta.ema(close, input('len', 9, { min: 1 })), 'EMA');";

struct Agent {
    app: App,
    next: u64,
    commands: Option<mpsc::UnboundedReceiver<FeedCommand>>,
    /// Every command the app sent, by name.
    sent: Vec<&'static str>,
}

fn name_of(c: &FeedCommand) -> &'static str {
    match c {
        FeedCommand::LoadBars { .. } => "LoadBars",
        FeedCommand::LoadOlderBars { .. } => "LoadOlderBars",
        FeedCommand::ListSymbols { .. } => "ListSymbols",
        FeedCommand::LoadInfo { .. } => "LoadInfo",
        FeedCommand::Subscribe { .. } => "Subscribe",
        FeedCommand::Unsubscribe { .. } => "Unsubscribe",
        FeedCommand::Watch(_) => "Watch",
        FeedCommand::Trade(_) => "Trade",
        FeedCommand::Snapshot(_) => "Snapshot",
        FeedCommand::Deals { .. } => "Deals",
        FeedCommand::JournalDeals { .. } => "JournalDeals",
        FeedCommand::BacktestBars { .. } => "BacktestBars",
        FeedCommand::Fetch { .. } => "Fetch",
    }
}

/// Hour bars ending now, as a terminal would answer.
fn bars(to_ms: i64, count: i64) -> Vec<FeedBar> {
    (0..count)
        .map(|i| {
            let time_ms = to_ms - to_ms % 3_600_000 - (count - 1 - i) * 3_600_000;
            let price = 1.1 + ((time_ms / 3_600_000) as f64 / 6.0).sin() * 0.01;
            FeedBar { time_ms, open: price, high: price + 0.002, low: price - 0.002, close: price, volume: 1.0 }
        })
        .collect()
}

impl Agent {
    fn new() -> Self {
        let mut app = App::new_for_test();
        let _ = app.update(Message::Agent(AgentMsg::Allow(true)));
        Agent { app, next: 0, commands: None, sent: Vec::new() }
    }

    fn connected() -> Self {
        let mut a = Self::new();
        let (tx, rx) = mpsc::unbounded_channel();
        a.app.feed_tx = Some(tx);
        a.app.feed_connected = true;
        a.commands = Some(rx);
        a
    }

    /// Answers what was asked of the terminal.
    fn serve(&mut self) {
        let Some(rx) = &mut self.commands else { return };
        let mut events = Vec::new();
        while let Ok(command) = rx.try_recv() {
            self.sent.push(name_of(&command));
            let now = self.app.trading.now();
            match command {
                FeedCommand::Fetch { key, instance, id, requests } => {
                    let pages = requests.iter().map(|r| bars(r.to.unwrap_or(now), r.limit as i64)).collect();
                    events.push(FeedEvent::Fetched { key, instance, id, bars: pages });
                }
                FeedCommand::BacktestBars { number, from_ms, to_ms, .. } => {
                    let count = ((to_ms - from_ms) / 3_600_000).clamp(1, 3000);
                    events.push(FeedEvent::BacktestBars { number, reply: Ok((bars(to_ms, count), None)) });
                }
                _ => {}
            }
        }
        for e in events {
            let _ = self.app.update(Message::Feed(e));
        }
    }

    fn post(&mut self, name: &str, args: Value, session: Option<&str>) -> u64 {
        self.next += 1;
        let params = json!({"name": name, "arguments": args});
        let request = Request { id: self.next, method: "tools/call".into(), params, session: session.map(str::to_owned) };
        let _ = self.app.update(Message::Agent(AgentMsg::Request(Box::new(request))));
        self.next
    }

    fn take(&mut self, id: u64) -> Result<Value, String> {
        let since = Instant::now();
        loop {
            if let Some(at) = self.app.agent.outbox.iter().position(|o| o.0 == id) {
                return self.app.agent.outbox.remove(at).1;
            }
            assert!(since.elapsed() < Duration::from_secs(60), "no answer for call {id}");
            std::thread::sleep(Duration::from_millis(5));
            self.serve();
            let _ = self.app.update(Message::Agent(AgentMsg::Poll));
        }
    }

    fn raw(&mut self, name: &str, args: Value, session: Option<&str>) -> Value {
        let id = self.post(name, args, session);
        let out = self.take(id).expect("a tool result");
        self.serve();
        out
    }

    /// The parsed answer of a call that must succeed.
    fn ok(&mut self, name: &str, args: Value) -> Value {
        self.ok_as(None, name, args)
    }

    fn ok_as(&mut self, session: Option<&str>, name: &str, args: Value) -> Value {
        let out = self.raw(name, args, session);
        let text = out["content"][0]["text"].as_str().unwrap();
        assert!(out.get("isError").is_none(), "{name}: {text}");
        serde_json::from_str(text).unwrap()
    }

    /// The message of a call that must fail.
    fn err(&mut self, name: &str, args: Value) -> String {
        self.err_as(None, name, args)
    }

    fn err_as(&mut self, session: Option<&str>, name: &str, args: Value) -> String {
        let out = self.raw(name, args, session);
        assert_eq!(out["isError"], true, "{name}: {out}");
        out["content"][0]["text"].as_str().unwrap().into()
    }

    fn save(&mut self, name: &str, source: &str) -> String {
        self.ok("save_script", json!({"name": name, "source": source}))["id"].as_str().unwrap().into()
    }

    fn user_script(&mut self, name: &str, source: &str) -> String {
        let s = crate::state::script_store::SavedScript::new(name, source);
        let id = s.id.clone();
        self.app.scripts.save(s, 1);
        id
    }
}

#[test]
fn the_tool_list_is_exactly_the_reviewed_set() {
    let listed = tools::list();
    let mut names: Vec<&str> = listed["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names.join(" "), NAMES);
    for name in names {
        let bad = ["order", "trade", "close", "cancel", "modify", "live", "flatten", "eval", "click", "agent", "token"];
        assert!(!bad.iter().any(|w| name.contains(w)), "{name}");
    }
}

#[test]
fn no_tool_trades_or_opens_the_trade_panel() {
    let mut a = Agent::connected();
    let script = a.save("I", INDICATOR);
    let strategy = a.save("S", STRATEGY);
    let tab = a.app.tab_id();
    let drawing = a.ok("add_drawing", json!({"type": "hline", "points": [{"time": 1_700_000_000_000_i64, "price": 1.0}]}))["id"].clone();
    let ema = a.ok("add_indicator", json!({"type": "ema"}))["id"].clone();
    let guard = a.app.trading.display.save();
    let sample = |name: &str| match name {
        "get_bars" => json!({"limit": 10}),
        "set_symbol" => json!({"symbol": "XAUUSD"}),
        "set_timeframe" => json!({"timeframe": "15"}),
        "set_layout" => json!({"layout": "2h"}),
        "set_active_tab" => json!({"id": tab}),
        "add_indicator" => json!({"type": format!("script:{script}")}),
        "update_indicator" => json!({"id": ema, "inputs": {"length": 5}}),
        "remove_indicator" => json!({"id": ema}),
        "add_drawing" => json!({"type": "hline", "points": [{"time": 1, "price": 1.0}]}),
        "remove_drawing" => json!({"id": drawing}),
        "toggle_panel" => json!({"id": "desktop.script"}),
        "read_script" | "run_script" => json!({"id": strategy}),
        "delete_script" => json!({"id": script}),
        "save_script" => json!({"source": STRATEGY}),
        "save_preset" => json!({"id": strategy, "name": "p", "inputs": {"fast": 3}, "properties": {"order_size": 2}}),
        "delete_preset" => json!({"id": strategy, "name": "p"}),
        "backtest" => json!({"id": strategy}),
        "backtest_sweep" => json!({"id": strategy, "axes": [{"key": "fast", "values": [3, 4]}]}),
        "perf_sample" => json!({"durationMs": 1000}),
        _ => json!({}),
    };
    // No window: a picture would wait for a frame that a test never draws.
    a.app.windows.clear();
    for name in NAMES.split(' ') {
        if name == "perf_sample" {
            let id = a.post(name, sample(name), None);
            let _ = a.app.update(Message::Agent(AgentMsg::PerfDone(id)));
            assert!(a.take(id).is_ok());
            continue;
        }
        a.raw(name, sample(name), None);
        assert_ne!(a.app.right_panel, RightPanel::Trade, "{name}");
    }
    for id in ["trade", "desktop.trade"] {
        assert_eq!(a.err("toggle_panel", json!({"id": id, "open": true})), "the Trade panel is not available to agents");
    }
    let allowed = ["LoadBars", "LoadOlderBars", "ListSymbols", "LoadInfo", "Subscribe", "Unsubscribe", "Watch", "Deals", "JournalDeals", "BacktestBars", "Fetch"];
    assert!(a.sent.contains(&"Fetch") && a.sent.contains(&"BacktestBars"), "{:?}", a.sent);
    assert!(a.sent.iter().all(|c| allowed.contains(c)), "{:?}", a.sent);
    assert_eq!(a.app.trading.display.save(), guard, "trade settings are the user's");
}

#[test]
fn the_switch_is_off_at_first_and_a_demo_run_never_listens() {
    let mut app = App::new_for_test();
    assert!(!app.agent.enabled);
    let request = Request { id: 1, method: "tools/call".into(), params: json!({"name": "get_state"}), session: None };
    let _ = app.update(Message::Agent(AgentMsg::Request(Box::new(request))));
    assert_eq!(app.agent.outbox.pop().unwrap().1, Err("agent bridge turned off".into()));
    let _ = app.update(Message::Agent(AgentMsg::Allow(true)));
    assert!(app.agent.port.is_none());

    let dir = std::env::temp_dir().join(format!("zentra-agent-{}", std::process::id()));
    let mut app = App::new_in(dir.clone());
    let _ = app.update(Message::Agent(AgentMsg::Allow(true)));
    assert!(app.agent.port.is_none() && !dir.join("agent-token").exists());
    let file = std::fs::read_to_string(dir.join("presets/zentra.agents.enabled.json")).unwrap();
    assert_eq!(file, "true");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_bad_call_is_an_error_answer() {
    let mut a = Agent::new();
    assert_eq!(a.err("set_symbol", json!({})), "missing required parameter: symbol");
    assert_eq!(a.err("set_symbol", json!({"symbol": 5})), "parameter symbol must be string");
    assert_eq!(a.err("get_state", json!([])), "arguments must be an object");
    assert_eq!(a.err("get_logs", json!({"level": "info"})), "parameter level must be one of error, warn");
    let id = a.post("nope", json!({}), None);
    assert_eq!(a.take(id), Err("unknown tool: nope".into()));
    assert_eq!(a.err("set_timeframe", json!({"timeframe": "x"})), "unknown timeframe x");
    assert!(a.err("add_drawing", json!({"type": "hline", "points": [{"time": "a"}]})).contains("price"));
    assert!(a.err("get_bars", json!({"from": -1})).contains("epoch ms"));
    // Every tool answers hostile values without a panic.
    for name in NAMES.split(' ').filter(|n| *n != "perf_sample") {
        for v in [json!(null), json!(-1e300), json!(""), json!("x".repeat(5000)), json!([[]]), json!({"a": {}})] {
            let args = ["tab", "cell", "id", "type", "symbol", "source", "name", "inputs", "points", "axes", "layout", "timeframe", "limit", "style", "properties", "score", "from", "to", "top"];
            let args: serde_json::Map<String, Value> = args.iter().map(|k| (k.to_string(), v.clone())).collect();
            a.raw(name, args.into(), None);
        }
    }
}

#[test]
fn state_targets_and_bars() {
    let mut a = Agent::new();
    a.ok("add_indicator", json!({"type": "ema"}));
    let tab = a.app.tab_id();
    let state = a.ok("get_state", json!({}));
    assert_eq!(state["tabs"][0]["id"], tab.as_str());
    assert_eq!(state["tabs"][0]["front"], true);
    assert_eq!(state["mt5"]["connected"], false);
    assert!(state["tabs"][0]["cells"][0]["indicators"][0]["inputs"].is_object());
    assert_eq!(a.err("inspect_chart", json!({"tab": "zz"})), "no tab zz");
    assert_eq!(a.err("inspect_chart", json!({"cell": "zz"})), format!("no cell zz in tab {tab}"));
    assert!(a.ok("inspect_chart", json!({}))["scene"]["bars"].as_u64().unwrap() > 0);
    let chart = a.app.engine.symbol.ticker.clone();
    let other = a.ok("get_bars", json!({"symbol": "XAUUSD", "timeframe": "15", "limit": 400}));
    assert_eq!((other["symbol"].as_str(), other["bars"].as_array().unwrap().len()), (Some("XAUUSD"), 400));
    assert_eq!(a.app.engine.symbol.ticker, chart);
    assert_eq!(a.err("get_bars", json!({"symbol": "NOPE"})), "No data provider serves NOPE.");

    let mut a = Agent::connected();
    // Older pages are asked for until the limit is reached.
    assert_eq!(a.ok("get_bars", json!({"limit": 12000}))["bars"].as_array().unwrap().len(), 12000);
    assert_eq!(a.sent.iter().filter(|c| **c == "Fetch").count(), 3);
    assert_eq!(a.ok("get_bars", json!({"limit": 99999}))["bars"].as_array().unwrap().len(), 20000);
}

#[test]
fn logs_keep_errors_without_secrets() {
    let mut a = Agent::new();
    a.app.trading.display.telegram_token = "12345:secret".into();
    a.app.last_error = Some("bot 12345:secret failed".into());
    let _ = a.app.update(Message::Agent(AgentMsg::Poll));
    let out = a.ok("get_logs", json!({}));
    assert_eq!(out["entries"][0]["message"], "bot *** failed");
    assert_eq!(a.ok("get_logs", json!({"since": 9e13}))["entries"], json!([]));
}

#[test]
fn chart_changes() {
    let mut a = Agent::new();
    assert_eq!(a.ok("set_symbol", json!({"symbol": "XAUUSD"}))["symbol"], "XAUUSD");
    assert_eq!(a.ok("set_timeframe", json!({"timeframe": "H4"}))["timeframe"], "240");
    assert_eq!(a.app.engine.symbol.ticker, "XAUUSD");
    assert_eq!(a.ok("set_layout", json!({"layout": "2h"}))["layout"], "2h");
    let cells = a.ok("get_state", json!({}))["tabs"][0]["cells"].clone();
    let second = cells[1]["id"].clone();
    assert_eq!(a.ok("maximize_cell", json!({"cell": second}))["maximized"], second);
    assert_eq!(a.ok("maximize_cell", json!({"restore": true}))["maximized"], Value::Null);
    a.ok("set_active_cell", json!({"cell": second}));
    assert_eq!(a.ok("get_state", json!({}))["tabs"][0]["active"], second);
    assert!(a.err("set_active_tab", json!({"id": "zz"})).contains("zz"));
    let tab = a.app.tab_id();
    assert_eq!(a.ok("set_active_tab", json!({"id": tab}))["tab"], tab.as_str());
    a.ok("toggle_panel", json!({"id": "desktop.script", "open": true}));
    assert_eq!(a.app.right_panel, RightPanel::Script);
    a.ok("toggle_panel", json!({"id": "script"}));
    assert_eq!(a.app.right_panel, RightPanel::None);
}

#[test]
fn indicators() {
    let mut a = Agent::new();
    let count = |a: &Agent| a.app.shown_indicators().len();
    let before = count(&a);
    assert!(a.err("add_indicator", json!({"type": "nope"})).contains("nope"));
    for (inputs, message) in [(json!({"nope": 1}), "unknown input nope"), (json!({"length": "x"}), "input length must be an integer")] {
        assert_eq!(a.err("add_indicator", json!({"type": "ema", "inputs": inputs})), message);
    }
    assert_eq!(count(&a), before);
    let added = a.ok("add_indicator", json!({"type": "ema", "inputs": {"length": 50}}));
    let id = added["id"].clone();
    assert!(added["inputs"].as_array().unwrap().iter().any(|i| i["key"] == "length" && i["type"] == "int"));
    assert!(a.err("update_indicator", json!({"id": id, "inputs": {"length": 1.5}})).contains("integer"));
    assert_eq!(a.ok("update_indicator", json!({"id": id, "inputs": {"length": 20}}))["inputs"]["length"], 20);
    assert_eq!(a.err("update_indicator", json!({"id": "zz", "inputs": {}})), "no indicator zz");
    a.ok("remove_indicator", json!({"id": id}));
    assert_eq!(count(&a), before);
    assert!(a.err("remove_indicator", json!({"id": "zz"})).contains("zz"));

    let script = a.save("Mine", INDICATOR);
    let listed = a.ok("list_indicator_types", json!({}));
    assert!(listed["scripts"].as_array().unwrap().iter().any(|s| s["type"] == format!("script:{script}")));
    let kind = format!("script:{script}");
    assert_eq!(a.err("add_indicator", json!({"type": kind, "inputs": {"len": "x"}})), "input len must be an integer");
    assert_eq!(count(&a), before);
    a.ok("add_indicator", json!({"type": kind, "inputs": {"len": 5}}));
    assert!(a.err("add_indicator", json!({"type": kind})).contains("already on the chart"));
    assert_eq!(count(&a), before + 1);
}

#[test]
fn drawings() {
    let mut a = Agent::new();
    let id = a.ok("add_drawing", json!({"type": "hline", "points": [{"time": 1_700_000_000_000_i64, "price": 2.0}], "style": {"color": "#ff0000"}}))["id"].clone();
    let listed = a.ok("list_drawings", json!({}));
    assert_eq!(listed["drawings"].as_array().unwrap().len(), 1);
    assert_eq!(listed["drawings"][0]["style"]["color"], "#ff0000");
    a.ok("remove_drawing", json!({"id": id}));
    assert_eq!(a.ok("list_drawings", json!({}))["drawings"], json!([]));
    assert!(a.err("remove_drawing", json!({"id": id})).contains("no drawing"));
    assert!(a.err("add_drawing", json!({"type": "nope", "points": []})).contains("nope"));
}

#[test]
fn scripts_and_their_owners() {
    let mut a = Agent::new();
    let out = a.ok("save_script", json!({"name": "A", "source": INDICATOR}));
    assert_eq!((out["kind"].as_str(), &out["syntax"]["ok"]), (Some("indicator"), &json!(true)));
    let id = out["id"].as_str().unwrap().to_string();
    assert!(a.app.scripts.get(&id).unwrap().by_agent);
    assert_eq!(a.ok("save_script", json!({"id": id, "source": "plot(close);"}))["id"], id.as_str());
    let bad = a.ok("save_script", json!({"name": "Bad", "source": "return (;"}));
    assert_eq!(bad["syntax"]["ok"], false);
    assert!(a.app.scripts.get(bad["id"].as_str().unwrap()).is_some());

    let user = a.user_script("Mine", "plot(close);");
    let copy = a.ok("save_script", json!({"id": user, "source": "plot(open);"}))["id"].as_str().unwrap().to_string();
    assert_ne!(copy, user);
    assert_eq!(a.app.scripts.get(&user).unwrap().source, "plot(close);");
    assert_eq!(a.app.scripts.get(&copy).unwrap().name, "Mine (agent)");
    assert_eq!(a.err("delete_script", json!({"id": user})), "only scripts an agent wrote can be deleted");
    assert_eq!(a.ok("read_script", json!({"id": copy}))["source"], "plot(open);");

    a.app.scripts.set_draft(&id, Some("typing"));
    assert_ne!(a.ok("save_script", json!({"id": id, "source": "plot(1);"}))["id"], id.as_str());
    assert_eq!(a.err("delete_script", json!({"id": id})), "the user is editing this script; it cannot be deleted");
    assert_eq!(a.app.scripts.draft(&id), Some("typing"));

    let s = a.ok_as(Some("A"), "save_script", json!({"name": "S", "source": "plot(close);"}))["id"].as_str().unwrap().to_string();
    let mine = |a: &mut Agent, session: &str| a.ok_as(Some(session), "list_scripts", json!({})).as_array().unwrap().iter().find(|x| x["id"] == s.as_str()).unwrap()["mine"].clone();
    assert_eq!((mine(&mut a, "A"), mine(&mut a, "B")), (json!(true), json!(false)));
    let other = a.ok_as(Some("B"), "save_script", json!({"id": s, "source": "plot(2);"}))["id"].clone();
    assert_ne!(other, s.as_str());
    assert_eq!(a.err_as(Some("B"), "delete_script", json!({"id": s})), "another agent wrote this script; it cannot be deleted");
    a.ok_as(Some("A"), "delete_script", json!({"id": s}));
    assert!(a.app.scripts.get(&s).is_none());
}

#[test]
fn run_script_and_presets() {
    let mut a = Agent::new();
    let id = a.save("A", INDICATOR);
    let out = a.ok("run_script", json!({"id": id}));
    assert_eq!(out["error"], Value::Null);
    assert_eq!(out["indicator"]["plots"][0]["title"], "EMA");
    let broken = a.save("B", "plot(nothing.here);");
    assert!(a.ok("run_script", json!({"id": broken}))["error"]["message"].is_string());

    let charted = a.app.shown_indicators().len();
    let s = a.save("S", STRATEGY);
    assert_eq!(a.ok("run_script", json!({"id": s}))["strategies"], true);
    assert_eq!(a.app.shown_indicators().len(), charted);
    let cards: Vec<&str> = a.app.strategies.canvas.strategies.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(cards, [s.as_str()]);
    assert!(a.app.strategies.canvas.links.is_empty() && a.app.strategies.symbols().next().is_none(), "nothing runs");
    assert!(a.err("add_indicator", json!({"type": format!("script:{s}")})).contains("strategy"));

    let out = a.ok("save_preset", json!({"id": s, "name": " XAU 1h ", "inputs": {"fast": 3}, "properties": {"order_size": 1}}));
    assert_eq!(out["name"], "XAU 1h");
    let entry = &a.app.backtest.presets[s.as_str()][0];
    assert_eq!((&entry["inputs"]["fast"], &entry["props"]["order_size"]), (&json!(3), &json!(1)));
    assert!(a.err("save_preset", json!({"id": id, "name": "x", "inputs": {}})).contains("not a strategy"));
    assert!(a.err("save_preset", json!({"id": s, "name": "x", "inputs": {"a": [1]}})).contains("inputs.a"));
    assert_eq!(a.ok("delete_preset", json!({"id": s, "name": "XAU 1h"})), json!({"removed": "XAU 1h", "left": []}));
    assert!(a.err("delete_preset", json!({"id": s, "name": "XAU 1h"})).contains("has no preset"));
}

#[test]
fn backtests() {
    for mut a in [Agent::new(), Agent::connected()] {
        let id = a.save("S", STRATEGY);
        let now = a.app.trading.now();
        let range = json!({"from": now - 800 * 3_600_000, "to": now});
        let with = |extra: Value| {
            let mut out = range.clone();
            out.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            out
        };
        let out = a.ok("backtest", with(json!({"id": id, "timeframe": "60", "properties": {"initial_capital": 1234}})));
        assert_eq!(out["props"]["capital"], 1234.0);
        assert!(out["stats"]["trades"].as_u64().unwrap() > 0 && out.get("trades").is_none());
        let out = a.ok("backtest", with(json!({"source": STRATEGY, "timeframe": "60", "trades": true})));
        assert!(!out["trades"].as_array().unwrap().is_empty());
        assert_eq!(a.err("backtest", json!({})), "give exactly one of id and source");
        assert_eq!(a.err("backtest", json!({"id": id, "source": "x"})), "give exactly one of id and source");
        assert!(a.err("backtest", json!({"id": id, "properties": {"nope": 1}})).contains("unknown properties nope"));

        let out = a.ok("backtest_sweep", with(json!({"id": id, "timeframe": "60", "top": 4, "axes": [{"key": "fast", "from": 3, "to": 7, "step": 1}, {"key": "slow", "values": [12, 20]}]})));
        assert_eq!((&out["combinations"], &out["tested"]), (&json!(10), &json!(10)));
        let nets: Vec<f64> = out["runs"].as_array().unwrap().iter().map(|r| r["net"].as_f64().unwrap()).collect();
        assert_eq!(nets.len(), 4);
        assert!(nets.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(out["best"]["inputs"], out["runs"][0]["inputs"]);
        assert!(a.err("backtest_sweep", json!({"id": id, "axes": [{"key": "nope", "values": [1]}]})).contains("fast, slow"));
        assert!(a.err("backtest_sweep", json!({"id": id, "axes": [{"key": "fast", "from": 1, "to": 5, "step": 0}]})).contains("step"));
        assert_eq!(a.err("backtest_sweep", json!({"id": id, "axes": []})), "axes must be a non-empty array");
        let huge = json!([{"key": "fast", "from": 0, "to": 1000, "step": 0.01}, {"key": "slow", "from": 0, "to": 1000, "step": 0.01}]);
        assert!(a.err("backtest_sweep", json!({"id": id, "axes": huge})).contains("at most"));
    }
}

#[test]
fn changing_calls_wait_their_turn_and_stop_with_the_bridge() {
    let mut a = Agent::new();
    let first = a.post("save_script", json!({"name": "one", "source": INDICATOR}), None);
    let second = a.post("set_symbol", json!({"symbol": "XAUUSD"}), None);
    // A reader is not held up, and the queued change has not happened yet.
    let read = a.post("get_state", json!({}), None);
    assert!(a.app.agent.outbox.iter().any(|o| o.0 == read));
    assert_ne!(a.app.engine.symbol.ticker, "XAUUSD");
    assert!(a.take(first).is_ok() && a.take(second).is_ok());
    assert_eq!(a.app.engine.symbol.ticker, "XAUUSD");

    let running = a.post("save_script", json!({"name": "two", "source": INDICATOR}), None);
    let queued = a.post("set_symbol", json!({"symbol": "EURUSD"}), None);
    let _ = a.app.update(Message::Agent(AgentMsg::Allow(false)));
    for id in [running, queued] {
        assert_eq!(a.take(id).unwrap()["content"][0]["text"], "agent bridge turned off");
    }
    assert_eq!(a.app.engine.symbol.ticker, "XAUUSD");
}

#[test]
fn one_performance_sample_at_a_time() {
    let mut a = Agent::new();
    assert!(a.err("perf_sample", json!({"durationMs": 10})).contains("1000 to 60000"));
    let id = a.post("perf_sample", json!({"durationMs": 1000}), None);
    assert_eq!(a.err("perf_sample", json!({"durationMs": 1000})), "a performance sample is already running");
    let _ = a.app.update(Message::Agent(AgentMsg::PerfDone(id)));
    let out = a.take(id).unwrap();
    let report: Value = serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(report["repaintsPerSecond"]["total"].is_number() && report["durationMs"] == 1000);
}

#[test]
fn a_picture_holds_only_the_chart() {
    let mut a = Agent::new();
    let tab = a.app.tab_id();
    let main = a.app.doc.windows[0].id.clone();
    a.app.windows.insert(main, iced::window::Id::unique());
    assert_eq!(a.err("screenshot", json!({"tab": "zz"})), "no tab zz");
    assert!(a.app.shot_window(&tab).is_ok());
    let _ = a.app.update(Message::Agent(AgentMsg::Popover(true)));
    assert_eq!(a.err("screenshot", json!({})), "something the user opened covers the chart");
    let _ = a.app.update(Message::Agent(AgentMsg::Popover(false)));
    let _ = a.app.update(Message::OpenMenu(crate::state::Menu::Account));
    assert_eq!(a.err("screenshot", json!({})), "something the user opened covers the chart");

    let shot = iced::window::Screenshot::new(vec![7u8; 100 * 80 * 4], iced::Size::new(100, 80), 2.0);
    let part = crop(&shot, iced::Rectangle { x: 10.0, y: 5.0, width: 100.0, height: 10.0 }).unwrap();
    assert_eq!((part.size.width, part.size.height), (80, 20));
    assert_eq!(work::base64(b"zentra!"), "emVudHJhIQ==");
}
