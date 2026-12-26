//! The Strategies canvas: its saved state, what its buttons do, and the live runner. A strategy
//! runs live only after the user confirms it, and each wish goes out through the trading gate.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use iced::Point;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use zentra_algo::live_runner::{self, LiveError, LiveRunner, LiveSizing, LiveStrategy, Ticket};
use zentra_algo::properties::{Sizing, StrategyProps, order_volume};
use zentra_algo::reconcile::{Want, WantSide};
use zentra_algo::script::{ComparisonBars, InputSpec, InputType, Inputs, ScriptResult};
use zentra_algo::strategy_links::{Canvas, Link, STORE_KEY, read_canvas};
use zentra_chart::ChartInteraction;
use zentra_core::Ohlcv;
use zentra_trading::paper::{PaperSpec, Side};
use zentra_trading::route::{Failure, Outcome, StrategyTarget};

use super::persist::TextFile;
use super::script_run::{Done, Job, Runner};
use super::{App, RightPanel};
use super::i18n::msg;
use crate::mt5_sub::{AlgoCommand, AlgoEvent};

#[path = "strategy_canvas.rs"]
pub mod canvas;
#[path = "strategy_chart.rs"]
pub mod chart;

/// The first half of the chart key of a canvas chart's history, and of a live run's script job.
pub const CANVAS: &str = "\u{1}canvas";
const LIVE: &str = "\u{1}live";
const SCHEMA: &str = "\u{1}schema";

pub use zentra_journal::format::money;

/// `Dec 19`, UTC.
pub fn date_label(time_ms: i64) -> String {
    let (_, month, day) = zentra_trading::paper::civil_from_days(time_ms.div_euclid(86_400_000));
    format!("{} {day}", zentra_journal::time::MONTHS[(month as usize).clamp(1, 12) - 1].get(..3).unwrap_or_default())
}

pub const TIMEFRAMES: [&str; 7] = ["1", "5", "15", "30", "60", "240", "D"];

/// What floats over the canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    Symbols { query: String, tf: String, tf_open: bool },
    Strategies,
    Shared,
    Timeframes(String, Point),
    Presets(String, Point),
    ChartMenu(String, Point),
    LinkMenu(String, Point),
    Gear(String, Point),
    Link(Box<LinkForm>),
    /// The run exactly as it would start.
    StartLive(Box<LiveStrategy>),
    Unlink(String),
    Remove { chart: bool, id: String, live: usize },
}

/// The dialog of a new link, or of an existing one's inputs and size.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkForm {
    pub strategy: String,
    pub chart: String,
    /// `None` while the link is being made.
    pub link: Option<String>,
    /// What the fields show, by input key.
    pub typed: BTreeMap<String, String>,
    pub values: Inputs,
    /// The script's inputs, or why they cannot be read; `None` while they are read.
    pub schema: Option<Result<Vec<InputSpec>, String>>,
    pub sizing: Option<LiveSizing>,
    pub size_typed: (String, String),
    /// Ask to start it live once it is made.
    pub live: bool,
    /// The list that is open: an input's key, or `""` for "Start from" and `"size"`.
    pub open: Option<String>,
    pub from: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StrategyMsg {
    Press(Point),
    Move(Point),
    Release(Point),
    Right(Point),
    Wheel(Point, f32),
    Zoom(f32),
    Fit,
    Cover,
    Orders,
    PauseAll,
    Open(Box<Overlay>),
    Close,
    Query(String),
    TfList,
    PickTf(String),
    AddSymbol(String),
    AddStrategy(String),
    Timeframe(String, String),
    Preset(String, Option<String>),
    ResetChart(String),
    Settings(String),
    Pause(String),
    AskLive(String),
    ConfirmLive,
    Inputs(String),
    Backtest(String),
    Unlink(String),
    ConfirmUnlink(String),
    ConfirmRemove,
    Shared(LiveSizing),
    SharedTyped(String, String),
    Field(String, String),
    Toggle(String, bool),
    OpenList(Option<String>),
    From(String),
    SizeSource(bool),
    Size(LiveSizing),
    SizeTyped(String, String),
    StartHow(bool),
    Apply,
    Chart(String, ChartInteraction),
    /// A script run finished.
    Ready,
}

/// A part of the canvas held by the pointer.
#[derive(Debug, Clone)]
pub struct Drag {
    pub what: canvas::Hit,
    pub from: Point,
    pub at: Point,
    /// The view or node position, or the size, when the drag began.
    pub start: (f64, f64),
}

/// An order of a strategy on the wire.
pub struct Sending {
    pub ticket: Ticket,
    want: Want,
    entry: i64,
}

pub struct StrategyUi {
    pub canvas: Canvas,
    file: TextFile,
    runs_file: TextFile,
    pub runner: LiveRunner,
    /// Saved runs that have not been started again: kept for their sizes.
    dormant: Vec<LiveStrategy>,
    /// The ZentraAlgo connection.
    pub algo: Option<UnboundedSender<AlgoCommand>>,
    /// `login@server` of the account ZentraAlgo's terminal is logged in to.
    pub algo_account: Option<String>,
    markets: BTreeSet<(String, String)>,
    /// Run key to the account the user confirmed it for.
    accounts: BTreeMap<String, String>,
    /// Run key to the signal ZentraAlgo last accepted.
    entered: BTreeMap<String, i64>,
    loading: BTreeMap<u64, Ticket>,
    running: BTreeMap<u64, (Ticket, Vec<Ohlcv>)>,
    pub sending: BTreeMap<u64, Sending>,
    scripts: Option<Runner>,
    next: u64,
    pub maximized: bool,
    pub orders_shown: bool,
    pub overlay: Option<Overlay>,
    pub drag: Option<Drag>,
    pub charts: chart::Charts,
    /// The view was never placed: fit what is there when the panel opens.
    fitted: bool,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn bare(symbol: &str) -> &str {
    symbol.split_once(':').map_or(symbol, |(_, s)| s)
}

fn number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

impl StrategyUi {
    pub fn new(dir: Option<std::path::PathBuf>) -> (StrategyUi, Option<String>) {
        let mut file = TextFile::new(dir.clone(), STORE_KEY);
        let mut runs_file = TextFile::new(dir, live_runner::STORE_KEY);
        let mut error = None;
        let mut read = |f: &mut TextFile| -> Value {
            match f.read() {
                Ok(None) => Value::Null,
                Ok(Some(text)) => serde_json::from_str(&text).unwrap_or_else(|_| {
                    let kept = f.keep_bad(&text);
                    error = Some(kept.err().unwrap_or_else(|| msg("strategy.damaged", "The saved strategies could not be read; a .bad copy was kept.").into()));
                    Value::Null
                }),
                Err(e) => {
                    error = Some(e);
                    Value::Null
                }
            }
        };
        let mut canvas = read_canvas(&read(&mut file));
        // Loaded, never started: the user starts each again.
        let dormant = live_runner::load_saved(&read(&mut runs_file), now_ms());
        let migrated = canvas.migrate(&dormant, &[], now_ms());
        let fitted = canvas.view.x != 0.0 || canvas.view.y != 0.0 || canvas.view.zoom != 1.0;
        let mut ui = StrategyUi {
            canvas,
            file,
            runs_file,
            runner: LiveRunner::default(),
            dormant,
            algo: None,
            algo_account: None,
            markets: BTreeSet::new(),
            accounts: BTreeMap::new(),
            entered: BTreeMap::new(),
            loading: BTreeMap::new(),
            running: BTreeMap::new(),
            sending: BTreeMap::new(),
            scripts: None,
            next: 0,
            maximized: true,
            orders_shown: false,
            overlay: None,
            drag: None,
            charts: Default::default(),
            fitted,
        };
        if migrated && let Err(e) = ui.save() {
            error = Some(e);
        }
        (ui, error)
    }

    pub fn save(&mut self) -> Result<(), String> {
        let text = serde_json::to_string(&self.canvas).map_err(|e| e.to_string())?;
        self.file.write(&text)
    }

    fn save_runs(&self) -> Result<(), String> {
        let mut runs = match self.runner.saved() {
            Value::Array(list) => list,
            _ => Vec::new(),
        };
        let live: BTreeSet<&str> = self.runner.list().iter().map(|r| r.strategy.key.as_str()).collect();
        let kept = self.dormant.iter().filter(|d| !live.contains(d.key.as_str()) && self.canvas.links.iter().any(|l| l.id == d.key));
        runs.extend(kept.filter_map(|d| serde_json::to_value(d).ok()));
        self.runs_file.write(&Value::Array(runs).to_string())
    }

    pub fn running(&self, key: &str) -> Option<&live_runner::LiveState> {
        self.runner.list().into_iter().find(|r| r.strategy.key == key)
    }

    pub fn link(&self, id: &str) -> Option<&Link> {
        self.canvas.links.iter().find(|l| l.id == id)
    }

    /// The symbols whose details a live run needs for its size and its guards.
    pub fn symbols(&self) -> impl Iterator<Item = String> {
        self.runner.list().into_iter().map(|r| r.strategy.symbol.clone())
    }

    pub fn busy(&self) -> bool {
        !self.running.is_empty() || self.charts.busy() || matches!(&self.overlay, Some(Overlay::Link(f)) if f.schema.is_none())
    }

    fn script(&mut self, job: Job) -> bool {
        let sent = self.scripts.get_or_insert_with(Runner::start).submit(job);
        if !sent {
            self.scripts = None;
        }
        sent
    }
}

/// Whether a link trades, was stopped by the runner, or waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    Live,
    Paused,
    Stopped,
}

impl App {
    pub fn link_state(&self, link: &Link) -> LinkState {
        if self.strategies.running(&link.id).is_some() {
            LinkState::Live
        } else if link.stopped.is_some() {
            LinkState::Stopped
        } else {
            LinkState::Paused
        }
    }

    pub fn strategies_cover(&self) -> bool {
        self.right_panel == RightPanel::Strategies && self.strategies.maximized && !self.home()
    }

    pub fn script_name(&self, id: &str) -> String {
        match self.scripts.get(id) {
            Some(s) if !s.name.is_empty() => s.name.clone(),
            Some(_) => msg("script.untitled", "Untitled script").into(),
            None => msg("strategy.deleted", "Deleted script").into(),
        }
    }

    pub(super) fn save_strategies(&mut self) {
        if let Err(e) = self.strategies.save().and_then(|()| self.strategies.save_runs()) {
            self.last_error = Some(format!("{}: {e}", msg("strategy.save_failed", "Could not save the strategies")));
        }
    }

    /// The run a link would start: its strategy's saved code on its chart's market.
    pub fn run_of(&self, link_id: &str) -> Option<LiveStrategy> {
        let s = &self.strategies;
        let link = s.link(link_id)?;
        let script = self.scripts.get(&link.strategy_id)?;
        let chart = s.canvas.charts.iter().find(|n| n.id == link.chart_id)?;
        let symbol = bare(&chart.symbol).to_string();
        // The size a signal was given stays with it, so a restart never resizes its position.
        let sized = s.dormant.iter().find(|d| d.key == link.id && d.symbol == symbol).and_then(|d| d.sized);
        Some(LiveStrategy {
            key: link.id.clone(),
            id: script.id.clone(),
            name: script.name.clone(),
            source: script.source.clone(),
            symbol,
            timeframe: chart.timeframe.clone(),
            magic: link.magic,
            inputs: link.inputs.clone(),
            since: now_ms(),
            sizing: Some(s.canvas.effective_sizing(link).clone()),
            sized,
            extra: Default::default(),
        })
    }

    fn account_key(&self) -> Option<String> {
        self.trading.feed.snapshot.as_ref().map(|s| s.account.key())
    }

    /// Starts a run the user has confirmed. The only other way a run starts is a live one
    /// moving to its chart's new timeframe.
    fn start_run(&mut self, run: LiveStrategy) {
        // The user confirms an account too: one that connects later may be another.
        let Some(account) = self.account_key() else {
            self.last_error = Some(msg("strategy.no_account", "MetaTrader 5 has not reported its account yet, so nothing was started.").into());
            return;
        };
        if let Some(link) = self.strategies.canvas.links.iter_mut().find(|l| l.id == run.key) {
            link.stopped = None;
        }
        self.strategies.entered.remove(&run.key);
        self.strategies.accounts.insert(run.key.clone(), account);
        self.strategies.runner.start(run);
        self.save_strategies();
    }

    pub fn stop_run(&mut self, key: &str) {
        self.strategies.runner.stop(key);
        self.save_strategies();
    }

    /// Keeps the subscriptions on the live runs' markets and turns script requests into cards.
    pub(super) fn follow_strategies(&mut self) {
        for id in std::mem::take(&mut self.strategy_requests) {
            if self.strategies.canvas.strategies.iter().all(|s| s.id != id) {
                let (x, y) = canvas::free_spot(self, true);
                self.strategies.canvas.add_strategy(&id, Some((x, y)));
                self.save_strategies();
            }
        }
        let wanted: BTreeSet<(String, String)> = self.strategies.runner.list().iter().map(|r| (r.strategy.symbol.clone(), r.strategy.timeframe.clone())).collect();
        if let Some(tx) = &self.strategies.algo
            && wanted != self.strategies.markets
        {
            for (symbol, tf) in wanted.difference(&self.strategies.markets) {
                let _ = tx.send(AlgoCommand::Subscribe { symbol: symbol.clone(), tf: tf.clone() });
            }
            for (symbol, tf) in self.strategies.markets.difference(&wanted) {
                let _ = tx.send(AlgoCommand::Unsubscribe { symbol: symbol.clone(), tf: tf.clone() });
            }
            self.strategies.markets = wanted;
        }
        if self.right_panel != RightPanel::Strategies {
            self.strategies.charts.drop_all();
            self.strategies.overlay = None;
            self.strategies.drag = None;
            return;
        }
        if !self.strategies.fitted && !self.strategies.canvas.charts.is_empty() {
            self.strategies.fitted = true;
            canvas::fit(self);
        }
        self.read_library();
        chart::sync(self);
    }

    pub(super) fn algo_event(&mut self, event: AlgoEvent) {
        match event {
            AlgoEvent::Connected(tx) => {
                self.strategies.algo = Some(tx);
                self.strategies.markets.clear();
            }
            AlgoEvent::Status { terminal, account } => {
                self.strategies.algo_account = account;
                for ticket in self.strategies.runner.on_status(terminal) {
                    self.begin(ticket);
                }
                if !terminal {
                    self.algo_lost();
                }
            }
            AlgoEvent::Bar { symbol, tf, time } => {
                let keys: Vec<String> = self
                    .strategies
                    .runner
                    .list()
                    .iter()
                    .filter(|r| r.strategy.symbol == symbol && r.strategy.timeframe == tf)
                    .map(|r| r.strategy.key.clone())
                    .collect();
                for key in keys {
                    if let Some(ticket) = self.strategies.runner.on_bar(&key, time) {
                        self.begin(ticket);
                    }
                }
            }
            AlgoEvent::Bars { id, bars } => self.live_bars(id, bars),
            AlgoEvent::Traded { id, result } => self.strategy_result(id, result),
        }
    }

    /// The connection is gone: nothing on the wire will be answered.
    fn algo_lost(&mut self) {
        let lost = || Failure { code: "bridge-offline".into(), message: msg("trade.lost", "The connection to MetaTrader 5 was lost.").into() };
        let ids: Vec<u64> = self.strategies.sending.keys().copied().collect();
        for id in ids {
            self.strategy_result(id, Err(lost()));
        }
        let waiting = std::mem::take(&mut self.strategies.loading).into_values();
        let waiting: Vec<Ticket> = waiting.chain(std::mem::take(&mut self.strategies.running).into_values().map(|r| r.0)).collect();
        for ticket in waiting {
            self.finish(ticket, Ok(None));
        }
    }

    /// Asks for the closed bars of a ticket's market.
    fn begin(&mut self, ticket: Ticket) {
        self.strategies.next += 1;
        let id = self.strategies.next;
        let (symbol, tf) = (ticket.strategy.symbol.clone(), ticket.strategy.timeframe.clone());
        let asked = self.strategies.algo.as_ref().is_some_and(|tx| tx.send(AlgoCommand::Bars { id, symbol, tf, limit: live_runner::LIVE_BARS + 1 }).is_ok());
        if asked {
            self.strategies.loading.insert(id, ticket);
        } else {
            self.fail(ticket, "bridge-offline", msg("strategy.offline", "ZentraAlgo is not connected.").into());
        }
    }

    fn fail(&mut self, ticket: Ticket, code: &str, message: String) {
        self.finish(ticket, Err(LiveError { code: Some(code.into()), message }));
    }

    fn live_bars(&mut self, id: u64, bars: Result<Vec<Ohlcv>, String>) {
        let Some(ticket) = self.strategies.loading.remove(&id) else { return };
        let bars = match bars {
            Ok(bars) => live_runner::closed_bars(&bars, ticket.forming_bar),
            // Data that did not load is no error of the script, and never a wish.
            Err(e) => return self.fail(ticket, "history-loading", e),
        };
        if bars.is_empty() {
            let text = msg("strategy.no_bars", "No closed bars yet.").into();
            return self.fail(ticket, "history-loading", text);
        }
        let s = &ticket.strategy;
        let job = Job {
            key: (LIVE.into(), s.key.clone()),
            instance: id.to_string(),
            run: id,
            source: Arc::from(s.source.as_str()),
            bars: bars.clone(),
            inputs: s.inputs.clone(),
            comparisons: ComparisonBars::new(),
            // Never tolerant: a run that failed must not read as an empty wish.
            prepare: false,
        };
        if self.strategies.script(job) {
            self.strategies.running.insert(id, (ticket, bars));
        } else {
            self.fail(ticket, "disposed", msg("strategy.no_thread", "The script could not be run.").into());
        }
    }

    /// Takes the finished runs of the live strategies, the dialog's inputs and the canvas charts.
    pub(super) fn strategy_scripts(&mut self) {
        let done = self.strategies.scripts.as_ref().map(Runner::take_done).unwrap_or_default();
        for done in done {
            if done.key.0 == SCHEMA {
                self.schema_read(done);
            } else {
                self.live_run(done);
            }
        }
        chart::results(self);
    }

    fn live_run(&mut self, done: Done) {
        let Some((ticket, bars)) = self.strategies.running.remove(&done.run) else { return };
        match done.result {
            Err(e) => self.finish(ticket, Err(LiveError { code: None, message: e.to_string() })),
            Ok(out) => self.decide(ticket, bars, out),
        }
    }

    fn decide(&mut self, ticket: Ticket, bars: Vec<Ohlcv>, out: ScriptResult) {
        let Some(target) = out.target else {
            let message = msg("strategy.no_target", "The script has no target(): it is not a strategy.").into();
            return self.finish(ticket, Err(LiveError { code: None, message }));
        };
        let Some((want, entry)) = live_runner::wish(&target, &bars) else { return self.finish(ticket, Ok(None)) };
        let volume = match live_runner::send_volume(&ticket.strategy, &want, entry) {
            Some(v) => v,
            None => match self.size(&ticket.strategy, &want) {
                Ok(v) => {
                    if self.strategies.runner.may_send(&ticket) {
                        self.strategies.runner.sized(&ticket, live_runner::Sized { entry, volume: v });
                        self.save_strategies();
                    }
                    v
                }
                // The account or the symbol's price is not here yet.
                Err((code, message)) => return self.finish(ticket, Err(LiveError { code, message })),
            },
        };
        self.send_wish(ticket, want, volume, entry);
    }

    /// Sizes a new position from the account's equity and the symbol's price now.
    fn size(&mut self, s: &LiveStrategy, want: &Want) -> Result<f64, (Option<String>, String)> {
        let spec = self.trading.feed.spec_of(&s.symbol, self.trading.now());
        let account = self.trading.feed.snapshot.as_ref().map(|s| &s.account);
        let (Some(spec), Some(account), Some(sizing)) = (spec, account, &s.sizing) else {
            let text = msg("strategy.no_size", "No price or account to size the order on {symbol}.").replace("{symbol}", &s.symbol);
            return Err((Some("history-loading".into()), text));
        };
        let props = StrategyProps { size: sizing.size, sizing: sizing.sizing, leverage: account.leverage, ..StrategyProps::default() };
        let paper = PaperSpec {
            symbol: spec.symbol.clone(),
            digits: spec.digits,
            tick_size: spec.tick_size,
            tick_value_profit: spec.tick_value_profit,
            tick_value_loss: spec.tick_value_loss,
            volume_min: spec.volume_min,
            volume_max: spec.volume_max,
            volume_step: spec.volume_step,
            currency_profit: spec.currency_profit.clone(),
            spread: spec.ask - spec.bid,
        };
        let price = if want.side == WantSide::Long { spec.ask } else { spec.bid };
        order_volume(&props, &paper, account.equity, price, want.sl).map_err(|e| (None, e))
    }

    fn send_wish(&mut self, ticket: Ticket, want: Want, volume: f64, entry: i64) {
        // Stopped, changed or disconnected while the script ran: nothing is sent.
        if !self.strategies.runner.may_send(&ticket) {
            return self.finish(ticket, Ok(None));
        }
        let s = &ticket.strategy;
        let key = s.key.clone();
        let chart_account = self.account_key();
        if let Some(now) = &chart_account
            && self.strategies.accounts.get(&key) != Some(now)
        {
            let message = msg("strategy.account_changed", "The account changed since it was started.").into();
            return self.finish(ticket, Err(LiveError { code: None, message }));
        }
        if chart_account.is_some() && self.strategies.algo_account != chart_account {
            let text = msg("strategy.other_account", "ZentraAlgo and ZentraBridge are on different accounts.").into();
            return self.fail(ticket, "blocked", text);
        }
        let mut target = StrategyTarget {
            magic: s.magic,
            symbol: s.symbol.clone(),
            side: match want.side {
                WantSide::Long => Some(Side::Buy),
                WantSide::Short => Some(Side::Sell),
                WantSide::Flat => None,
            },
            volume,
            pyramiding: s.sizing.as_ref().map_or(1, |z| z.pyramiding),
            sl: want.sl,
            tp: want.tp,
            entry,
            comment: s.name.chars().take(24).collect(),
        };
        let new_signal = self.strategies.entered.get(&key) != Some(&entry);
        let mut order = self.strategy_order(target.clone(), new_signal);
        let mut refused = None;
        if let Err(why) = &order {
            // The guards only stop new risk: a position the strategy wants out of still closes.
            let against = self.trading.feed.snapshot.as_ref().is_some_and(|snap| {
                let wanted = match target.side {
                    Some(Side::Buy) => "buy",
                    Some(Side::Sell) => "sell",
                    None => return false,
                };
                snap.positions.iter().any(|p| p.magic == target.magic && p.symbol.eq_ignore_ascii_case(&target.symbol) && p.side != wanted)
            });
            if against {
                refused = Some(why.clone());
                (target.side, target.volume, target.sl, target.tp) = (None, 0.0, 0.0, 0.0);
                order = self.strategy_order(target, new_signal);
            }
        }
        let order = match order {
            Ok(order) => order,
            Err(why) => return self.fail(ticket, "blocked", why),
        };
        let id = order.id();
        let want = match refused {
            Some(why) => {
                self.notice = Some(format!("{}: {why}", ticket.strategy.name));
                Want { side: WantSide::Flat, ..want }
            }
            None => want,
        };
        self.strategies.sending.insert(id, Sending { ticket, want, entry });
        if !self.may_trade() {
            return self.strategy_result(id, Err(self.no_trading()));
        }
        if !self.strategies.algo.as_ref().is_some_and(|tx| tx.send(AlgoCommand::Trade(order)).is_ok()) {
            let message = msg("trade.not_connected", "MetaTrader 5 is not connected. Nothing was sent.").into();
            self.strategy_result(id, Err(Failure { code: "trading-disabled".into(), message }));
        }
    }

    pub(super) fn strategy_result(&mut self, id: u64, result: Result<Value, Failure>) {
        let now = self.trading.now();
        let outcome = self.trading.gate.result(id, result.as_ref(), now);
        let Some(sent) = self.strategies.sending.remove(&id) else { return };
        if let Some(Outcome::Done { .. }) = outcome {
            self.strategies.entered.insert(sent.ticket.strategy.key.clone(), sent.entry);
        }
        let outcome = match result {
            Ok(data) => Ok(Some((sent.want, data["spent"] == json!(true)))),
            Err(f) => Err(LiveError { code: Some(f.code), message: f.message }),
        };
        self.finish(sent.ticket, outcome);
    }

    fn finish(&mut self, ticket: Ticket, outcome: Result<Option<(Want, bool)>, LiveError>) {
        let out = self.strategies.runner.finish(&ticket, outcome, now_ms());
        if let Some((state, reason)) = out.stopped {
            let s = &state.strategy;
            let text = msg("strategy.stopped_notice", "{name} on {symbol} stopped: {reason}. Its position stays open.")
                .replace("{name}", &s.name)
                .replace("{symbol}", &s.symbol)
                .replace("{reason}", &reason);
            self.notice = Some(text);
            if let Some(link) = self.strategies.canvas.links.iter_mut().find(|l| l.id == s.key) {
                link.stopped = Some(reason);
            }
            self.save_strategies();
        }
        if let Some(again) = out.again {
            self.begin(again);
        }
    }

    /// New code, inputs or size for a live run: it reruns at once.
    fn update_run(&mut self, key: &str, change: impl FnOnce(&mut LiveStrategy)) {
        if let Some(ticket) = self.strategies.runner.update(key, change) {
            self.begin(ticket);
        }
    }

    fn schema_read(&mut self, done: Done) {
        let Some(Overlay::Link(form)) = &mut self.strategies.overlay else { return };
        if form.strategy != done.key.1 {
            return;
        }
        let schema = done.result.map(|r| r.inputs).map_err(|e| e.to_string());
        if let Ok(list) = &schema {
            form.typed = typed(list, &form.values);
        }
        form.schema = Some(schema);
    }

    pub fn open_link(&mut self, strategy: &str, chart: &str, link: Option<String>) {
        let Some(script) = self.scripts.get(strategy) else {
            self.notice = Some(msg("strategy.no_script", "The strategy script was deleted: there are no inputs to edit.").into());
            return;
        };
        let source: Arc<str> = Arc::from(script.source.as_str());
        let existing = link.as_deref().and_then(|id| self.strategies.link(id));
        let sizing = existing.and_then(|l| l.sizing.clone());
        let form = LinkForm {
            strategy: strategy.into(),
            chart: chart.into(),
            link,
            typed: BTreeMap::new(),
            values: existing.map(|l| l.inputs.clone()).unwrap_or_default(),
            schema: None,
            size_typed: size_typed(sizing.as_ref()),
            sizing,
            live: false,
            open: None,
            from: String::new(),
        };
        self.strategies.overlay = Some(Overlay::Link(Box::new(form)));
        self.strategies.next += 1;
        let job = Job {
            key: (SCHEMA.into(), strategy.into()),
            instance: String::new(),
            run: self.strategies.next,
            source,
            bars: Vec::new(),
            inputs: Inputs::new(),
            comparisons: ComparisonBars::new(),
            prepare: true,
        };
        self.strategies.script(job);
    }

    pub(super) fn update_strategy(&mut self, m: StrategyMsg) {
        use StrategyMsg as M;
        match m {
            M::Press(at) => canvas::press(self, at),
            M::Move(at) => canvas::dragged(self, at),
            M::Release(at) => {
                canvas::released(self, at);
                self.save_strategies();
            }
            M::Right(at) => canvas::right(self, at),
            M::Wheel(at, delta) => canvas::zoom_at(self, self.strategies.canvas.view.zoom * f64::from(delta * 0.0015 * 60.0).exp(), at),
            M::Zoom(by) => {
                let size = canvas::stage_size(self);
                canvas::zoom_at(self, self.strategies.canvas.view.zoom * f64::from(by), Point::new(size.width / 2.0, size.height / 2.0));
                self.save_strategies();
            }
            M::Fit => {
                canvas::fit(self);
                self.save_strategies();
            }
            M::Cover => self.strategies.maximized = !self.strategies.maximized,
            M::Orders => self.strategies.orders_shown = !self.strategies.orders_shown,
            M::PauseAll => {
                let keys: Vec<String> = self.strategies.runner.list().iter().map(|r| r.strategy.key.clone()).collect();
                for key in keys {
                    self.stop_run(&key);
                }
            }
            M::Open(overlay) => {
                let again = std::mem::discriminant(overlay.as_ref()) == self.strategies.overlay.as_ref().map_or_else(|| std::mem::discriminant(&Overlay::Unlink(String::new())), std::mem::discriminant);
                self.strategies.overlay = (!again).then_some(*overlay);
            }
            M::Close => self.strategies.overlay = None,
            M::Query(q) => {
                if let Some(Overlay::Symbols { query, .. }) = &mut self.strategies.overlay {
                    *query = q;
                }
            }
            M::TfList => {
                if let Some(Overlay::Symbols { tf_open, .. }) = &mut self.strategies.overlay {
                    *tf_open = !*tf_open;
                }
            }
            M::PickTf(t) => {
                if let Some(Overlay::Symbols { tf, tf_open, .. }) = &mut self.strategies.overlay {
                    (*tf, *tf_open) = (t, false);
                }
            }
            M::AddSymbol(ticker) => {
                let Some(Overlay::Symbols { tf, .. }) = self.strategies.overlay.take() else { return };
                if ticker.trim().is_empty() {
                    return;
                }
                let symbol = if ticker.contains(':') { ticker.trim().to_string() } else { format!("mt5:{}", ticker.trim()) };
                let spot = canvas::free_spot(self, false);
                self.strategies.canvas.add_chart(&symbol, &tf, Some(spot), now_ms());
                self.save_strategies();
            }
            M::AddStrategy(id) => {
                self.strategies.overlay = None;
                let spot = canvas::free_spot(self, true);
                self.strategies.canvas.add_strategy(&id, Some(spot));
                self.save_strategies();
            }
            M::Timeframe(chart, tf) => self.change_chart(&chart, |n| n.timeframe = tf),
            M::Preset(chart, preset) => self.change_chart(&chart, |n| {
                n.preset = preset;
                n.look = None;
            }),
            M::ResetChart(chart) => {
                self.strategies.overlay = None;
                self.strategies.charts.reset(&chart);
            }
            M::Pause(key) => {
                self.strategies.overlay = None;
                self.stop_run(&key);
            }
            M::AskLive(key) => self.strategies.overlay = self.run_of(&key).map(|run| Overlay::StartLive(Box::new(run))),
            M::ConfirmLive => {
                // The one press that starts real orders.
                if let Some(Overlay::StartLive(run)) = self.strategies.overlay.take()
                    && self.strategies.link(&run.key).is_some()
                {
                    self.start_run(*run);
                }
            }
            M::Inputs(id) => {
                if let Some(l) = self.strategies.link(&id).cloned() {
                    self.open_link(&l.strategy_id, &l.chart_id, Some(id));
                }
            }
            M::Backtest(id) => {
                self.strategies.overlay = None;
                let Some(link) = self.strategies.link(&id) else { return };
                let Some(chart) = self.strategies.canvas.charts.iter().find(|n| n.id == link.chart_id) else { return };
                let (strategy, symbol, timeframe, inputs) = (link.strategy_id.clone(), bare(&chart.symbol).to_string(), chart.timeframe.clone(), link.inputs.clone());
                self.queue_backtest(&strategy, &symbol, &timeframe, inputs);
                self.right_panel = RightPanel::Backtest;
            }
            M::Settings(chart) => {
                self.strategies.overlay = None;
                self.open_canvas_settings(&chart);
            }
            M::Unlink(id) => {
                if self.strategies.running(&id).is_some() {
                    self.strategies.overlay = Some(Overlay::Unlink(id));
                } else {
                    self.unlink(&id);
                }
            }
            M::ConfirmUnlink(id) => self.unlink(&id),
            M::ConfirmRemove => {
                if let Some(Overlay::Remove { chart, id, .. }) = self.strategies.overlay.take() {
                    self.remove_node(chart, &id);
                }
            }
            M::Shared(next) => {
                self.strategies.canvas.shared = next.clone();
                let keys: Vec<String> = self.strategies.canvas.links.iter().filter(|l| l.sizing.is_none()).map(|l| l.id.clone()).collect();
                for key in keys {
                    let next = next.clone();
                    self.update_run(&key, |s| s.sizing = Some(next));
                }
                self.save_strategies();
            }
            M::SharedTyped(field, text) => {
                let mut next = self.strategies.canvas.shared.clone();
                self.strategies.charts.shared_typed = Some((field.clone(), text.clone()));
                if apply_size(&mut next, &field, &text) {
                    self.update_strategy(M::Shared(next));
                }
            }
            M::Apply => self.apply_form(),
            other => self.update_form(other),
        }
    }

    fn update_form(&mut self, m: StrategyMsg) {
        use StrategyMsg as M;
        match m {
            M::Chart(chart, i) => return self.strategies.charts.input(&chart, i),
            M::Ready => return self.strategy_scripts(),
            _ => {}
        }
        let presets = match (&m, &self.strategies.overlay) {
            (M::From(_), Some(Overlay::Link(form))) => self.backtest_presets(&form.strategy),
            _ => Vec::new(),
        };
        let shared = self.strategies.canvas.shared.clone();
        let others: BTreeMap<String, Inputs> = self.strategies.canvas.links.iter().map(|l| (l.id.clone(), l.inputs.clone())).collect();
        let Some(Overlay::Link(form)) = &mut self.strategies.overlay else { return };
        match m {
            M::Field(key, text) => {
                let spec = form.schema.as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s.iter().find(|i| i.key == key));
                if let Some(spec) = spec {
                    match spec.kind {
                        InputType::Int | InputType::Float => {
                            if let Some(v) = number(&text) {
                                let v = v.clamp(spec.min.unwrap_or(f64::MIN), spec.max.unwrap_or(f64::MAX).max(spec.min.unwrap_or(f64::MIN)));
                                form.values.insert(key.clone(), if spec.kind == InputType::Int { json!(v.round() as i64) } else { json!(v) });
                            }
                        }
                        _ => {
                            form.values.insert(key.clone(), json!(text));
                        }
                    }
                }
                form.typed.insert(key, text);
                form.open = None;
            }
            M::Toggle(key, on) => {
                form.values.insert(key, json!(on));
            }
            M::OpenList(which) => form.open = which,
            M::From(source) => {
                // A saved backtest preset ("p:" and its id), another link, or the script's defaults.
                form.values = match source.strip_prefix("p:") {
                    Some(id) => {
                        let Some(preset) = presets.iter().find(|p| p.id == id) else { return };
                        preset.inputs.clone()
                    }
                    None => others.get(&source).cloned().unwrap_or_default(),
                };
                if let Some(Ok(schema)) = &form.schema {
                    form.typed = typed(schema, &form.values);
                }
                (form.from, form.open) = (source, None);
            }
            M::SizeSource(custom) => {
                form.sizing = custom.then(|| form.sizing.clone().unwrap_or(shared));
                form.size_typed = size_typed(form.sizing.as_ref());
            }
            M::Size(next) => (form.sizing, form.open) = (Some(next), None),
            M::SizeTyped(field, text) => {
                if let Some(sizing) = &mut form.sizing {
                    apply_size(sizing, &field, &text);
                    if field == "size" {
                        form.size_typed.0 = text;
                    } else {
                        form.size_typed.1 = text;
                    }
                }
            }
            M::StartHow(live) => form.live = live,
            _ => {}
        }
    }

    fn apply_form(&mut self) {
        let Some(Overlay::Link(form)) = self.strategies.overlay.take() else { return };
        match &form.link {
            Some(id) => {
                let Some(link) = self.strategies.canvas.links.iter_mut().find(|l| &l.id == id) else { return };
                (link.inputs, link.sizing) = (form.values.clone(), form.sizing.clone());
                let sizing = form.sizing.clone().unwrap_or_else(|| self.strategies.canvas.shared.clone());
                let inputs = form.values.clone();
                self.update_run(id, |s| (s.inputs, s.sizing) = (inputs, Some(sizing)));
            }
            None => {
                if !self.strategies.canvas.can_link(&form.strategy, &form.chart) {
                    return;
                }
                let taken: Vec<i64> = self.strategies.runner.list().iter().map(|r| r.strategy.magic).collect();
                let magic = self.strategies.canvas.free_magic(&taken);
                let id = new_link_id(&self.strategies.canvas);
                self.strategies.canvas.links.push(Link {
                    id: id.clone(),
                    strategy_id: form.strategy.clone(),
                    chart_id: form.chart.clone(),
                    magic,
                    inputs: form.values.clone(),
                    sizing: form.sizing.clone(),
                    stopped: None,
                    extra: Default::default(),
                });
                // Live is still asked for: only the confirmation starts it.
                if form.live {
                    self.strategies.overlay = self.run_of(&id).map(|run| Overlay::StartLive(Box::new(run)));
                }
            }
        }
        self.save_strategies();
    }

    fn unlink(&mut self, id: &str) {
        self.strategies.overlay = None;
        self.strategies.runner.stop(id);
        self.strategies.canvas.links.retain(|l| l.id != id);
        self.save_strategies();
    }

    pub fn ask_remove(&mut self, chart: bool, id: &str) {
        let live = self.strategies.canvas.links.iter().filter(|l| if chart { l.chart_id == id } else { l.strategy_id == id }).filter(|l| self.strategies.running(&l.id).is_some()).count();
        if live == 0 {
            self.remove_node(chart, id);
        } else {
            self.strategies.overlay = Some(Overlay::Remove { chart, id: id.into(), live });
        }
    }

    fn remove_node(&mut self, chart: bool, id: &str) {
        let gone = if chart { self.strategies.canvas.remove_chart(id) } else { self.strategies.canvas.remove_strategy(id) };
        for link in gone {
            self.strategies.runner.stop(&link.id);
        }
        self.save_strategies();
    }

    /// A chart's new market or look; a live run on it moves with it.
    fn change_chart(&mut self, chart: &str, change: impl FnOnce(&mut zentra_algo::strategy_links::ChartNode)) {
        self.strategies.overlay = None;
        let Some(node) = self.strategies.canvas.charts.iter_mut().find(|n| n.id == chart) else { return };
        let before = node.timeframe.clone();
        change(node);
        if node.timeframe != before {
            let links: Vec<String> = self.strategies.canvas.links.iter().filter(|l| l.chart_id == chart).map(|l| l.id.clone()).collect();
            for id in links {
                let Some(old) = self.strategies.running(&id).map(|r| r.strategy.clone()) else { continue };
                if let Some(run) = self.run_of(&id) {
                    self.strategies.entered.remove(&id);
                    // The code the user confirmed: an agent may have saved other code since.
                    self.strategies.runner.start(LiveStrategy { since: old.since, source: old.source, name: old.name, ..run });
                }
            }
        }
        self.save_strategies();
    }

    /// The cards of runs whose saved script has other code now take it.
    pub fn update_code(&mut self, strategy: &str) {
        let Some(script) = self.scripts.get(strategy) else { return };
        let (source, name) = (script.source.clone(), script.name.clone());
        let stale: Vec<String> = self.strategies.runner.list().iter().filter(|r| r.strategy.id == strategy && r.strategy.source != source).map(|r| r.strategy.key.clone()).collect();
        for key in stale {
            let (source, name) = (source.clone(), name.clone());
            self.update_run(&key, |s| (s.source, s.name) = (source, name));
        }
        self.save_strategies();
    }
}

fn new_link_id(c: &Canvas) -> String {
    let now = now_ms();
    (1..).map(|n| format!("l{now:x}{n}")).find(|id| c.links.iter().all(|l| &l.id != id)).unwrap_or_default()
}

/// What the fields show for `values` over the script's defaults.
fn typed(schema: &[InputSpec], values: &Inputs) -> BTreeMap<String, String> {
    schema
        .iter()
        .map(|s| {
            let v = values.get(&s.key).unwrap_or(&s.defval);
            (s.key.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string))
        })
        .collect()
}

pub fn size_typed(s: Option<&LiveSizing>) -> (String, String) {
    s.map_or_else(Default::default, |s| (s.size.to_string(), s.pyramiding.to_string()))
}

/// Puts a typed number into the sizing; false when it is not one yet.
fn apply_size(s: &mut LiveSizing, field: &str, text: &str) -> bool {
    let Some(v) = number(text) else { return false };
    if field == "size" {
        s.size = v.max(0.0);
    } else {
        s.pyramiding = v.round().clamp(1.0, 50.0) as u32;
    }
    true
}

pub fn sizing_label(s: Sizing) -> &'static str {
    match s {
        Sizing::Lots => msg("strategy.size.lots", "Lots"),
        Sizing::Equity => msg("strategy.size.equity", "% of equity"),
        Sizing::Risk => msg("strategy.size.risk", "% risk"),
    }
}

/// The reference pictures' canvas. Nothing is started and nothing is connected.
pub fn screen(app: &mut App, name: &str) {
    use super::script_store::SavedScript;
    let docked = name.ends_with("-docked");
    let name = name.trim_end_matches("-docked");
    app.script_screen("61-script-panel");
    let mut ids = Vec::new();
    for wanted in ["EMA cross", "EMA cross slow"] {
        ids.extend(app.scripts.list().iter().find(|s: &&&SavedScript| s.name == wanted).map(|s| s.id.clone()));
    }
    app.right_panel = RightPanel::Strategies;
    app.strategies.maximized = !docked;
    app.strategies.algo_account = app.account_key();
    app.strategies.runner.on_status(true);
    if name == "62-strategies" || ids.len() != 2 {
        return;
    }
    let c = &mut app.strategies.canvas;
    let a = c.add_chart("mt5:EURUSD", "60", Some((0.0, 0.0)), 1);
    let b = c.add_chart("mt5:XAUUSD", "15", Some((0.0, 360.0)), 2);
    c.add_strategy(&ids[0], Some((520.0, 20.0)));
    c.add_strategy(&ids[1], Some((520.0, 380.0)));
    for (chart, magic) in [(&a, 880_001), (&b, 880_002)] {
        c.links.push(Link { id: format!("link-{magic}"), strategy_id: ids[0].clone(), chart_id: chart.clone(), magic, inputs: Inputs::new(), sizing: None, stopped: None, extra: Default::default() });
    }
    canvas::fit(app);
    app.strategies.fitted = true;
    let link = "link-880001".to_string();
    app.strategies.overlay = match name {
        "62-add-symbol" => Some(Overlay::Symbols { query: String::new(), tf: "60".into(), tf_open: false }),
        "62-add-strategy" => Some(Overlay::Strategies),
        "62-shared-settings" => Some(Overlay::Shared),
        "62-link" => Some(Overlay::LinkMenu(link.clone(), Point::new(815.0, 86.0))),
        "62-card-settings" => Some(Overlay::Gear(ids[0].clone(), Point::new(1023.0, 110.0))),
        "62-start-live" => app.run_of(&link).map(|r| Overlay::StartLive(Box::new(r))),
        _ => None,
    };
    app.strategies.orders_shown = name == "62-orders";
    if name == "62-link-inputs" {
        app.open_link(&ids[0], &a, Some(link));
    }
}

#[cfg(test)]
#[path = "strategy_test.rs"]
mod tests;
