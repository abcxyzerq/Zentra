//! The rules of the live runner: when to send a strategy's wish to ZentraAlgo, when to wait, retry
//! or stop. Pure state: the app feeds it bars, connection changes and replies, and does the sending.
//! Saved runs are only returned by [`load_saved`]; nothing starts by itself.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use zentra_core::Ohlcv;

use crate::properties::Sizing;
use crate::reconcile::{Want, WantSide, want_at};
use crate::script::{Inputs, ScriptTarget};

/// The magic numbers the EA accepts by default start here; each strategy takes one.
pub const MAGIC_FROM: i64 = 770_000;
/// Where the live runs are saved.
pub const STORE_KEY: &str = "zentra.algo.live";
/// Closed bars a live run sees.
pub const LIVE_BARS: usize = 2000;
/// Broker refusals in a row before a strategy is stopped.
pub const MAX_TRADE_FAILURES: u32 = 3;

/// The connection is down or busy: the wish is sent again once it is back.
const TRANSIENT: [&str; 6] = ["timeout", "bridge-offline", "terminal-offline", "disposed", "history-loading", "blocked"];
/// Refusals only the user can fix.
const FATAL: [&str; 9] = ["bad-magic", "too-large", "trading-off", "symbol-busy", "unknown-symbol", "bad-side", "bad-volume", "unknown-op", "unsupported-timeframe"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveErrorAction {
    Stop,
    Wait,
    Retry,
}

/// What a failed live run leads to. `code` is `None` for an error of the script itself;
/// `failures` counts the broker refusals in a row, this one included.
pub fn live_error_action(code: Option<&str>, failures: u32) -> LiveErrorAction {
    match code {
        None => LiveErrorAction::Stop,
        Some(c) if TRANSIENT.contains(&c) => LiveErrorAction::Wait,
        Some(c) if FATAL.contains(&c) => LiveErrorAction::Stop,
        Some(_) if failures >= MAX_TRADE_FAILURES => LiveErrorAction::Stop,
        Some(_) => LiveErrorAction::Retry,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveError {
    pub code: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSizing {
    pub size: f64,
    pub sizing: Sizing,
    pub pyramiding: u32,
    /// Trade the script's own volume.
    pub from_script: bool,
}

/// The size the signal at bar time `entry` was given, kept so a resend never resizes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sized {
    pub entry: i64,
    pub volume: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveStrategy {
    /// The run's own id (a link of the Strategies canvas).
    pub key: String,
    /// The strategy script's id.
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub timeframe: String,
    pub magic: i64,
    #[serde(default)]
    pub inputs: Inputs,
    /// When the run started, ms.
    pub since: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizing: Option<LiveSizing>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sized: Option<Sized>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The runs saved under [`STORE_KEY`]; runs from before links take their id as key.
pub fn load_saved(saved: &Value, now: i64) -> Vec<LiveStrategy> {
    let Some(list) = saved.as_array() else { return Vec::new() };
    list.iter()
        .filter_map(|v| {
            let mut run = v.as_object()?.clone();
            let id = run.get("id")?.as_str()?.to_string();
            if !run.get("key").is_some_and(Value::is_string) {
                run.insert("key".into(), id.into());
            }
            if !run.get("since").is_some_and(Value::is_i64) {
                run.insert("since".into(), now.into());
            }
            serde_json::from_value(Value::Object(run)).ok()
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub want: Want,
    pub at: i64,
    /// Its position has closed: the EA waits for a new signal.
    pub spent: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveState {
    pub strategy: LiveStrategy,
    pub sent: Option<Sent>,
    pub error: Option<String>,
}

/// One evaluation to carry out: run `strategy` over the bars closed before `forming_bar`.
#[derive(Debug, Clone)]
pub struct Ticket {
    pub strategy: LiveStrategy,
    pub forming_bar: i64,
    generation: u64,
    version: u64,
}

/// What a finished evaluation leads to.
#[derive(Debug, Default)]
pub struct Finished {
    /// The runner stopped the strategy on its own; its position stays open.
    pub stopped: Option<(LiveState, String)>,
    /// Run it once more: it was asked again meanwhile.
    pub again: Option<Ticket>,
}

struct Entry {
    state: LiveState,
    last_bar: i64,
    busy: bool,
    again: bool,
    failures: u32,
    generation: u64,
    /// Changes with the strategy and with a lost connection: an older ticket no longer sends.
    version: u64,
}

impl Entry {
    fn evaluate(&mut self) -> Option<Ticket> {
        if self.busy {
            self.again = true;
            return None;
        }
        self.busy = true;
        self.again = false;
        Some(Ticket { strategy: self.state.strategy.clone(), forming_bar: self.last_bar, generation: self.generation, version: self.version })
    }
}

#[derive(Default)]
pub struct LiveRunner {
    entries: Vec<Entry>,
    connected: bool,
    generation: u64,
}

impl LiveRunner {
    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn list(&self) -> Vec<&LiveState> {
        self.entries.iter().map(|e| &e.state).collect()
    }

    /// The value to save under [`STORE_KEY`].
    pub fn saved(&self) -> Value {
        json!(self.entries.iter().map(|e| &e.state.strategy).collect::<Vec<_>>())
    }

    fn entry(&mut self, key: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.state.strategy.key == key)
    }

    pub fn start(&mut self, strategy: LiveStrategy) {
        self.stop(&strategy.key);
        self.generation += 1;
        self.entries.push(Entry { state: LiveState { strategy, sent: None, error: None }, last_bar: 0, busy: false, again: false, failures: 0, generation: self.generation, version: 0 });
    }

    pub fn stop(&mut self, key: &str) {
        self.entries.retain(|e| e.state.strategy.key != key);
    }

    /// New inputs, code, name or sizing: the run reruns at once on the bars already closed. The
    /// open position keeps its size.
    pub fn update(&mut self, key: &str, change: impl FnOnce(&mut LiveStrategy)) -> Option<Ticket> {
        let e = self.entry(key)?;
        change(&mut e.state.strategy);
        e.version += 1;
        e.failures = 0;
        if e.last_bar == 0 { None } else { e.evaluate() }
    }

    /// A live bar of the run's market. A newer open time means the previous bar closed.
    pub fn on_bar(&mut self, key: &str, time: i64) -> Option<Ticket> {
        let connected = self.connected;
        let e = self.entry(key)?;
        if time <= e.last_bar {
            return None;
        }
        let first = e.last_bar == 0;
        e.last_bar = time;
        if first && !connected { None } else { e.evaluate() }
    }

    /// Back online: every wish is sent again; the EA ignores the ones already in place.
    pub fn on_status(&mut self, terminal: bool) -> Vec<Ticket> {
        let was = self.connected;
        self.connected = terminal;
        if !terminal {
            self.entries.iter_mut().for_each(|e| e.version += 1);
        }
        if !terminal || was {
            return Vec::new();
        }
        self.entries.iter_mut().filter(|e| e.last_bar != 0).filter_map(Entry::evaluate).collect()
    }

    /// Whether the ticket's wish may still go out: its strategy runs, unchanged since the ticket
    /// was made, and ZentraAlgo is connected. Asked right before every send.
    pub fn may_send(&self, ticket: &Ticket) -> bool {
        self.connected && self.entries.iter().any(|e| e.generation == ticket.generation && e.version == ticket.version)
    }

    /// Keep the size given to a signal.
    pub fn sized(&mut self, ticket: &Ticket, sized: Sized) {
        let generation = ticket.generation;
        if let Some(e) = self.entries.iter_mut().find(|e| e.generation == generation) {
            e.state.strategy.sized = Some(sized);
        }
    }

    /// The outcome of a ticket: `Ok(Some((want, spent)))` after the EA replied, `Ok(None)` when
    /// there was nothing to send.
    pub fn finish(&mut self, ticket: &Ticket, outcome: Result<Option<(Want, bool)>, LiveError>, now: i64) -> Finished {
        let mut out = Finished::default();
        let Some(i) = self.entries.iter().position(|e| e.generation == ticket.generation) else { return out };
        let e = &mut self.entries[i];
        e.busy = false;
        match outcome {
            Ok(Some((want, spent))) => {
                e.state.sent = Some(Sent { want, at: now, spent });
                e.state.error = None;
                e.failures = 0;
            }
            Ok(None) => {}
            Err(err) => {
                if err.code.as_deref().is_some_and(|c| !TRANSIENT.contains(&c)) {
                    e.failures += 1;
                }
                e.state.error = Some(err.message.clone());
                if live_error_action(err.code.as_deref(), e.failures) == LiveErrorAction::Stop {
                    let e = self.entries.remove(i);
                    out.stopped = Some((e.state, err.message));
                    return out;
                }
            }
        }
        if e.again {
            out.again = e.evaluate();
        }
        out
    }

    /// A magic number no running strategy uses.
    pub fn free_magic(&self) -> i64 {
        (MAGIC_FROM..).find(|m| self.entries.iter().all(|e| e.state.strategy.magic != *m)).unwrap_or(MAGIC_FROM)
    }
}

/// The bars a ticket's script sees: the last [`LIVE_BARS`] closed ones.
pub fn closed_bars(bars: &[Ohlcv], forming_bar: i64) -> Vec<Ohlcv> {
    let mut closed: Vec<Ohlcv> = bars.iter().filter(|b| b.time_ms < forming_bar).copied().collect();
    closed.drain(..closed.len().saturating_sub(LIVE_BARS + 1));
    closed
}

/// The wish at the last closed bar, and the bar time of its signal (0 before any).
pub fn wish(target: &ScriptTarget, bars: &[Ohlcv]) -> Option<(Want, i64)> {
    let want = (0..bars.len()).fold(None, |want, i| Some(want_at(target, i, want)))?;
    let signal = want.since.and_then(|i| bars.get(i)).map_or(0, |b| b.time_ms);
    Some((want, signal))
}

/// The volume to send, or `None` when the app must size this new signal from the account and the
/// symbol, then report it with [`LiveRunner::sized`].
pub fn send_volume(strategy: &LiveStrategy, want: &Want, signal_time: i64) -> Option<f64> {
    match &strategy.sizing {
        Some(s) if !s.from_script && want.side != WantSide::Flat => strategy.sized.filter(|k| k.entry == signal_time).map(|k| k.volume),
        _ => Some(want.volume),
    }
}

/// The `target` request's fields.
pub fn target_message(strategy: &LiveStrategy, want: &Want, volume: f64, signal_time: i64) -> Value {
    json!({
        "magic": strategy.magic,
        "symbol": strategy.symbol,
        "side": want.side,
        "volume": volume,
        "pyramiding": strategy.sizing.as_ref().map_or(1, |s| s.pyramiding),
        "sl": want.sl,
        "tp": want.tp,
        "entry": signal_time,
        "comment": strategy.name.chars().take(24).collect::<String>(),
    })
}

#[cfg(test)]
mod send_tests {
    use super::*;

    fn run() -> LiveStrategy {
        serde_json::from_value(json!({"key": "a", "id": "s", "source": "x", "magic": MAGIC_FROM, "since": 0, "symbol": "EURUSD", "timeframe": "60"})).unwrap()
    }

    fn ticket(r: &mut LiveRunner, time: i64) -> Ticket {
        r.on_bar("a", time).expect("a ticket")
    }

    #[test]
    fn a_stopped_changed_or_disconnected_strategy_may_not_send() {
        let mut r = LiveRunner::default();
        r.on_status(true);
        r.start(run());
        let t = ticket(&mut r, 1);
        assert!(r.may_send(&t));
        r.update("a", |s| s.inputs.insert("fast".into(), 3.into()).map_or((), |_| ()));
        assert!(!r.may_send(&t), "changed");
        let again = r.finish(&t, Ok(None), 0).again.expect("asked again while it ran");
        assert!(r.may_send(&again), "the changed strategy's own run may send");
        r.finish(&again, Ok(None), 0);
        let t = ticket(&mut r, 2);
        r.on_status(false);
        assert!(!r.may_send(&t), "disconnected");
        r.on_status(true);
        assert!(!r.may_send(&t), "reconnected: the old wish is stale");
        r.start(run());
        assert!(!r.may_send(&t), "restarted");
        let t = ticket(&mut r, 3);
        r.stop("a");
        assert!(!r.may_send(&t), "stopped");
    }

    #[test]
    fn a_blocked_send_waits_and_never_stops() {
        let mut r = LiveRunner::default();
        r.on_status(true);
        r.start(run());
        for time in 1..=5 {
            let t = ticket(&mut r, time);
            let out = r.finish(&t, Err(LiveError { code: Some("blocked".into()), message: "guard".into() }), 0);
            assert!(out.stopped.is_none());
        }
        assert_eq!(r.list().len(), 1);
    }
}
