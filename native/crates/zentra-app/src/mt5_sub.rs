use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::SinkExt;
use iced::Subscription;
use iced::stream;
use tokio::sync::mpsc;
use zentra_backend::mt5_bridge;
use zentra_backend::mt5_client::{Mt5Bar, Mt5Client, Mt5LiveEvent, Mt5Status, Mt5SymbolInfo};
use zentra_backend::token;
use serde_json::Value;
use zentra_indicators::Request;
use zentra_trading::route::{Failure, LiveOrder};
use zentra_core::{Ohlcv, normalize_timeframe, to_mt5_timeframe};

/// The minute timeframes the terminal has.
const NATIVE_MINUTES: [i64; 18] = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30, 60, 120, 180, 240, 360, 480, 720];

/// How a minute timeframe the terminal does not have, such as 45, is made: its length in minutes
/// and the longest one the terminal has that divides it.
fn folded(tf: &str) -> Option<(i64, i64)> {
    let minutes = tf.parse::<i64>().ok().filter(|m| *m > 0 && !NATIVE_MINUTES.contains(m))?;
    NATIVE_MINUTES.iter().rev().find(|&&m| m < minutes && minutes % m == 0).map(|&m| (minutes, m))
}

/// The timeframe asked of the terminal for a chart of `tf`.
fn wire(tf: &str) -> String {
    let tf = to_mt5_timeframe(tf);
    folded(&tf).map_or(tf, |f| f.1.to_string())
}

/// When the bar of `minutes` holding `time_ms` opens.
fn fold_start(time_ms: i64, minutes: i64) -> i64 {
    time_ms - time_ms.rem_euclid(minutes * 60_000)
}

/// `bars`, ascending, as bars of `minutes`.
pub fn fold(bars: &[Mt5Bar], minutes: i64) -> Vec<Mt5Bar> {
    let mut out: Vec<Mt5Bar> = Vec::new();
    for b in bars {
        let time_ms = fold_start(b.time_ms, minutes);
        match out.last_mut().filter(|last| last.time_ms == time_ms) {
            Some(last) => {
                last.high = last.high.max(b.high);
                last.low = last.low.min(b.low);
                last.close = b.close;
                last.volume += b.volume;
            }
            None => out.push(Mt5Bar { time_ms, ..b.clone() }),
        }
    }
    out
}

/// What the bar forming is folded from, per symbol and length in minutes on a chart.
type Folds = Arc<Mutex<BTreeMap<(String, i64), BTreeMap<i64, Mt5Bar>>>>;

fn keep(part: &mut BTreeMap<i64, Mt5Bar>, bar: Mt5Bar, minutes: i64) {
    let start = fold_start(bar.time_ms, minutes);
    if part.keys().next_back().is_none_or(|&last| fold_start(last, minutes) <= start) {
        part.retain(|&t, _| fold_start(t, minutes) == start);
        part.insert(bar.time_ms, bar);
    }
}

/// History in any timeframe the app offers.
async fn history(c: &Mt5Client, folds: &Folds, symbol: &str, tf: &str, limit: usize, from: Option<i64>, to: Option<i64>) -> Result<Vec<Mt5Bar>, String> {
    let tf = to_mt5_timeframe(&normalize_timeframe(tf));
    let Some((minutes, part)) = folded(&tf) else {
        return c.get_bars(symbol, &tf, limit, from, to).await;
    };
    let factor = (minutes / part) as usize;
    let parts = c.get_bars(symbol, &part.to_string(), (limit + 1) * factor, from, to).await?;
    // The newest page seeds the bar that is still forming.
    if to.is_none()
        && let Ok(mut folds) = folds.lock()
    {
        let part = folds.entry((symbol.to_string(), minutes)).or_default();
        for bar in parts.iter().rev().take(factor).rev() {
            keep(part, bar.clone(), minutes);
        }
    }
    let mut out = fold(&parts, minutes);
    // A page that starts inside a bar would show only its tail.
    if out.len() > 1 && parts.first().is_some_and(|b| b.time_ms != out[0].time_ms) {
        out.remove(0);
    }
    if from.is_none() {
        out.drain(..out.len().saturating_sub(limit));
    }
    Ok(out)
}

/// The bars from `from_ms` to `to_ms`, a page at a time going back. A terminal that keeps less
/// history answers with what it has.
async fn paged_history(c: &Mt5Client, folds: &Folds, symbol: &str, tf: &str, from_ms: i64, to_ms: i64) -> Result<Vec<Mt5Bar>, String> {
    const PAGE: usize = 5000;
    // Far past a year of one-minute bars and their warm-up.
    const MOST: usize = 1_000_000;
    let mut pages: Vec<Vec<Mt5Bar>> = Vec::new();
    let (mut to, mut count) = (to_ms, 0);
    while count < MOST {
        let page = history(c, folds, symbol, tf, PAGE, None, Some(to / 1000)).await?;
        let Some(first) = page.first().map(|b| b.time_ms) else { break };
        // A page that reaches no further back would repeat for ever.
        if first > to {
            break;
        }
        count += page.len();
        pages.push(page);
        if first <= from_ms {
            break;
        }
        to = first - 1000;
    }
    let mut out: Vec<Mt5Bar> = pages.into_iter().rev().flatten().filter(|b| b.time_ms >= from_ms && b.time_ms <= to_ms).collect();
    out.dedup_by_key(|b| b.time_ms);
    Ok(out)
}

/// Live bars reach the screen at most this often: at most 30 redraws a second.
pub const BATCH: Duration = Duration::from_millis(40);

/// Holds live bars between redraws. A bar held again replaces the earlier state; bars of
/// markets no chart on screen shows wait until one does.
#[derive(Default)]
pub struct Coalescer {
    held: BTreeMap<(String, String, i64), Mt5Bar>,
    /// `None` until the app says what is on screen.
    watched: Option<BTreeSet<(String, String)>>,
}

/// Charts name timeframes `60`, the terminal `H1`.
fn market(symbol: &str, tf: &str) -> (String, String) {
    (symbol.to_string(), normalize_timeframe(tf))
}

impl Coalescer {
    pub fn push(&mut self, symbol: &str, tf: &str, bar: Mt5Bar) {
        let (symbol, tf) = market(symbol, tf);
        self.held.insert((symbol, tf, bar.time_ms), bar);
        // shortcut: a hidden market keeps only its newest bars; older ones come with the next load.
        if self.held.len() > 4096 {
            self.held.pop_first();
        }
    }

    pub fn watch(&mut self, watched: BTreeSet<(String, String)>) {
        self.watched = Some(watched.iter().map(|(s, t)| market(s, t)).collect());
    }

    /// The bars due now, oldest first per market. Empty means no message and no frame.
    pub fn take(&mut self) -> Vec<(String, String, Mt5Bar)> {
        let due: Vec<(String, String, i64)> = self
            .held
            .keys()
            .filter(|k| self.watched.as_ref().is_none_or(|w| w.contains(&(k.0.clone(), k.1.clone()))))
            .cloned()
            .collect();
        due.into_iter().filter_map(|k| self.held.remove(&k).map(|bar| (k.0, k.1, bar))).collect()
    }
}

/// What the live strategies ask of ZentraAlgo, the terminal that trades for them.
#[derive(Debug)]
pub enum AlgoCommand {
    Subscribe { symbol: String, tf: String },
    Unsubscribe { symbol: String, tf: String },
    Bars { id: u64, symbol: String, tf: String, limit: usize },
    /// Built by the gate only; sent once.
    Trade(LiveOrder),
}

#[derive(Debug, Clone)]
pub enum AlgoEvent {
    Connected(mpsc::UnboundedSender<AlgoCommand>),
    /// `account` is `login@server`.
    Status { terminal: bool, account: Option<String> },
    /// The forming bar of a market opened.
    Bar { symbol: String, tf: String, time: i64 },
    Bars { id: u64, bars: Result<Vec<Ohlcv>, String> },
    Traded { id: u64, result: Result<Value, Failure> },
}

fn account_of(hello: Option<&Value>) -> Option<String> {
    let hello = hello?;
    Some(format!("{}@{}", hello.get("login")?.as_i64()?, hello.get("server")?.as_str()?))
}

/// The second relay's client, reconnecting on its own.
async fn algo_worker(ws_url: String, mut output: iced::futures::channel::mpsc::Sender<Mt5Event>) {
    let mut backoff_ms: u64 = 200;
    loop {
        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        let Ok((client, mut live_rx)) = Mt5Client::connect(ws_url.clone()).await else {
            backoff_ms = (backoff_ms * 2).min(5_000);
            continue;
        };
        backoff_ms = 200;
        let (tx, mut rx) = mpsc::unbounded_channel::<AlgoCommand>();
        let (done_tx, mut done_rx) = mpsc::unbounded_channel::<AlgoEvent>();
        if output.send(Mt5Event::Algo(AlgoEvent::Connected(tx))).await.is_err() {
            return;
        }
        let mut newest: BTreeMap<(String, String), i64> = BTreeMap::new();
        loop {
            let event = tokio::select! {
                Some(event) = done_rx.recv() => event,
                live = live_rx.recv() => match live {
                    Some(Mt5LiveEvent::Status(status)) => AlgoEvent::Status { terminal: status.terminal_connected, account: account_of(status.hello.as_ref()) },
                    Some(Mt5LiveEvent::Bar { symbol, tf, bar }) => {
                        let tf = normalize_timeframe(&tf);
                        let last = newest.entry((symbol.clone(), tf.clone())).or_insert(i64::MIN);
                        if bar.time_ms <= *last {
                            continue;
                        }
                        *last = bar.time_ms;
                        AlgoEvent::Bar { symbol, tf, time: bar.time_ms }
                    }
                    Some(Mt5LiveEvent::Disconnected) | None => break,
                },
                command = rx.recv() => match command {
                    Some(AlgoCommand::Subscribe { symbol, tf }) => {
                        let _ = client.subscribe(&symbol, &to_mt5_timeframe(&tf));
                        continue;
                    }
                    Some(AlgoCommand::Unsubscribe { symbol, tf }) => {
                        newest.remove(&(symbol.clone(), tf.clone()));
                        let _ = client.unsubscribe(&symbol, &to_mt5_timeframe(&tf));
                        continue;
                    }
                    Some(AlgoCommand::Bars { id, symbol, tf, limit }) => {
                        let (c, t) = (client.clone(), done_tx.clone());
                        tokio::spawn(async move {
                            let got = history(&c, &Folds::default(), &symbol, &tf, limit, None, None).await;
                            let bars = got.map(|bars| bars.iter().map(|b| Ohlcv { time_ms: b.time_ms, open: b.open, high: b.high, low: b.low, close: b.close, volume: b.volume }).collect());
                            let _ = t.send(AlgoEvent::Bars { id, bars });
                        });
                        continue;
                    }
                    Some(AlgoCommand::Trade(order)) => {
                        let (c, t) = (client.clone(), done_tx.clone());
                        tokio::spawn(async move {
                            let id = order.id();
                            let result = c.trade(order).await;
                            let _ = t.send(AlgoEvent::Traded { id, result });
                        });
                        continue;
                    }
                    None => break,
                },
            };
            if output.send(Mt5Event::Algo(event)).await.is_err() {
                return;
            }
        }
        let off = AlgoEvent::Status { terminal: false, account: None };
        if output.send(Mt5Event::Algo(off)).await.is_err() {
            return;
        }
    }
}

/// Commands sent from the UI thread to the background MT5 worker.
#[derive(Debug)]
pub enum Mt5Command {
    LoadBars { symbol: String, tf: String, limit: usize },
    LoadOlderBars {
        symbol: String,
        tf: String,
        to_ms: i64,
        limit: usize,
    },
    #[allow(dead_code)]
    ListSymbols { query: Option<String> },
    LoadInfo { symbol: String },
    Subscribe { symbol: String, tf: String },
    Unsubscribe { symbol: String, tf: String },
    /// The markets some chart on screen shows: live bars of the others are held back.
    Watch(BTreeSet<(String, String)>),
    /// Built by the gate only; sent once.
    Trade(LiveOrder),
    /// `snapshot` requests, answered together.
    Snapshot(Vec<Value>),
    /// A page of deals, for the day's starting balance or the closed trades.
    Deals { day: bool, request: Value },
    /// A page of deals for the Journal.
    JournalDeals { number: u64, request: Value },
    /// Every bar of a range for a backtest, loaded in pages, with the symbol's details.
    BacktestBars { number: u64, symbol: String, tf: String, from_ms: i64, to_ms: i64 },
    /// The other markets an indicator reads.
    Fetch { key: (String, String), instance: String, id: u64, requests: Vec<Request> },
}

/// Events emitted from the background MT5 worker back to the UI thread.
#[derive(Debug, Clone)]
pub enum Mt5Event {
    Connected(mpsc::UnboundedSender<Mt5Command>),
    /// Another program holds the ports; a message on the sender looks again.
    PortsTaken(mpsc::Sender<()>),
    Status(Mt5Status),
    Symbols(Vec<Mt5SymbolInfo>),
    SymbolInfo(Mt5SymbolInfo),
    Bars {
        symbol: String,
        tf: String,
        bars: Vec<Mt5Bar>,
    },
    OlderBars {
        symbol: String,
        tf: String,
        bars: Vec<Mt5Bar>,
    },
    LiveBar {
        symbol: String,
        tf: String,
        bar: Mt5Bar,
    },
    /// Live bars gathered since the last batch, the latest state of each.
    LiveBars(Vec<(String, String, Mt5Bar)>),
    Error(String),
    Traded { id: u64, result: Result<Value, Failure> },
    Snapshots(Vec<Result<Value, String>>),
    Deals { day: bool, reply: Result<Value, String> },
    JournalDeals { number: u64, reply: Result<Value, String> },
    Fetched { key: (String, String), instance: String, id: u64, bars: Vec<Vec<Mt5Bar>> },
    BacktestBars { number: u64, reply: Result<(Vec<Mt5Bar>, Option<Value>), String> },
    Algo(AlgoEvent),
}

/// Background subscription that starts both embedded MT5 relays and connects `Mt5Client`
/// with a persistent reconnect loop and non-dropping channel sends.
pub fn mt5_subscription() -> Subscription<Mt5Event> {
    Subscription::run(|| {
        stream::channel(64, async move |mut output| {
            let relay_token: Arc<str> = Arc::from(token::random_hex(32));

            let (chart_addr, algo_addr) = loop {
                let bridge_cfg = mt5_bridge::Config::from_env(relay_token.clone());
                let algo_cfg = mt5_bridge::Config::algo_from_env(relay_token.clone());
                let algo_addr = algo_cfg.chart_addr;
                match mt5_bridge::start_pair(bridge_cfg, algo_cfg).await {
                    Ok(addr) => break (addr, algo_addr),
                    Err(err) => {
                        eprintln!("MT5 relay: {err}");
                        let (retry, mut again) = mpsc::channel(1);
                        if output.send(Mt5Event::PortsTaken(retry)).await.is_err() || again.recv().await.is_none() {
                            return;
                        }
                    }
                }
            };

            let ws_url = format!("ws://{chart_addr}/?token={relay_token}");
            tokio::spawn(algo_worker(format!("ws://{algo_addr}/?token={relay_token}"), output.clone()));

            let mut backoff_ms: u64 = 200;
            loop {
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                let Ok((client, mut live_rx)) = Mt5Client::connect(ws_url.clone()).await else {
                    backoff_ms = (backoff_ms * 2).min(5_000);
                    continue;
                };
                backoff_ms = 200;

                let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<Mt5Command>();
                if output.send(Mt5Event::Connected(cmd_tx)).await.is_err() {
                    return;
                }

                let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<Mt5Event>();
                let (watch_tx, mut watch_rx) = mpsc::unbounded_channel();

                let folds: Folds = Arc::default();
                let live_folds = folds.clone();

                // Forward live events from Mt5Client.
                let live_ev_tx = ev_tx.clone();
                let live_client = client.clone();
                let live_task = tokio::spawn(async move {
                    while let Some(ev) = live_rx.recv().await {
                        match ev {
                            Mt5LiveEvent::Status(status) => {
                                let is_online = status.terminal_connected;
                                let _ = live_ev_tx.send(Mt5Event::Status(status));
                                if is_online {
                                    let c = live_client.clone();
                                    let t = live_ev_tx.clone();
                                    tokio::spawn(async move {
                                        // Without an answer too: what waits for the list goes on.
                                        let _ = t.send(Mt5Event::Symbols(c.list_symbols(None).await.unwrap_or_default()));
                                    });
                                }
                            }
                            Mt5LiveEvent::Bar { symbol, tf, bar } => {
                                if let (Ok(mut folds), Ok(part_minutes)) = (live_folds.lock(), normalize_timeframe(&tf).parse::<i64>()) {
                                    for ((_, minutes), part) in folds.iter_mut().filter(|((s, m), _)| *s == symbol && folded(&m.to_string()).is_some_and(|f| f.1 == part_minutes)) {
                                        keep(part, bar.clone(), *minutes);
                                        if let Some(bar) = fold(&part.values().cloned().collect::<Vec<_>>(), *minutes).pop() {
                                            let _ = live_ev_tx.send(Mt5Event::LiveBar { symbol: symbol.clone(), tf: minutes.to_string(), bar });
                                        }
                                    }
                                }
                                let _ = live_ev_tx.send(Mt5Event::LiveBar { symbol, tf, bar });
                            }
                            Mt5LiveEvent::Disconnected => {
                                let _ = live_ev_tx.send(Mt5Event::Status(Mt5Status {
                                    terminal_connected: false,
                                    hello: None,
                                    ops: Vec::new(),
                                }));
                                break;
                            }
                        }
                    }
                });

                // Handle commands from UI.
                let cmd_ev_tx = ev_tx;
                let cmd_task = tokio::spawn(async move {
                    let folds = folds;
                    let mut wanted: BTreeSet<(String, String)> = BTreeSet::new();
                    while let Some(cmd) = cmd_rx.recv().await {
                        match cmd {
                            Mt5Command::LoadBars { symbol, tf, limit } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                let f = folds.clone();
                                tokio::spawn(async move {
                                    match history(&c, &f, &symbol, &tf, limit, None, None).await {
                                        Ok(bars) => {
                                            let _ = t.send(Mt5Event::Bars { symbol, tf, bars });
                                        }
                                        Err(err) => {
                                            let _ = t.send(Mt5Event::Error(err));
                                        }
                                    }
                                });
                            }
                            Mt5Command::LoadOlderBars {
                                symbol,
                                tf,
                                to_ms,
                                limit,
                            } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                let f = folds.clone();
                                tokio::spawn(async move {
                                    match history(&c, &f, &symbol, &tf, limit, None, Some(to_ms / 1000)).await {
                                        Ok(bars) => {
                                            let _ = t.send(Mt5Event::OlderBars { symbol, tf, bars });
                                        }
                                        Err(err) => {
                                            let _ = t.send(Mt5Event::Error(err));
                                        }
                                    }
                                });
                            }
                            Mt5Command::ListSymbols { query } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    match c.list_symbols(query.as_deref()).await {
                                        Ok(symbols) => {
                                            let _ = t.send(Mt5Event::Symbols(symbols));
                                        }
                                        Err(err) => {
                                            let _ = t.send(Mt5Event::Error(err));
                                        }
                                    }
                                });
                            }
                            Mt5Command::LoadInfo { symbol } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    if let Ok(info) = c.symbol_info(&symbol).await {
                                        let _ = t.send(Mt5Event::SymbolInfo(info));
                                    }
                                });
                            }
                            Mt5Command::Subscribe { symbol, tf } => {
                                let tf = to_mt5_timeframe(&tf);
                                if let (Some((minutes, _)), Ok(mut folds)) = (folded(&tf), folds.lock()) {
                                    folds.entry((symbol.clone(), minutes)).or_default();
                                }
                                let _ = client.subscribe(&symbol, &wire(&tf));
                                wanted.insert((symbol, tf));
                            }
                            Mt5Command::Trade(order) => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let id = order.id();
                                    let result = c.trade(order).await;
                                    let _ = t.send(Mt5Event::Traded { id, result });
                                });
                            }
                            Mt5Command::Snapshot(requests) => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let mut replies = Vec::new();
                                    for request in requests {
                                        replies.push(c.read(request).await);
                                    }
                                    let _ = t.send(Mt5Event::Snapshots(replies));
                                });
                            }
                            Mt5Command::Deals { day, request } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let reply = c.read(request).await;
                                    let _ = t.send(Mt5Event::Deals { day, reply });
                                });
                            }
                            Mt5Command::JournalDeals { number, request } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let reply = c.read(request).await;
                                    let _ = t.send(Mt5Event::JournalDeals { number, reply });
                                });
                            }
                            Mt5Command::BacktestBars { number, symbol, tf, from_ms, to_ms } => {
                                let c = client.clone();
                                let f = folds.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let reply = paged_history(&c, &f, &symbol, &tf, from_ms, to_ms).await;
                                    let spec = c.read(zentra_trading::feed::snapshot_request(number, &symbol)).await.ok().and_then(|mut d| d.get_mut("spec").map(Value::take)).filter(|s| !s.is_null());
                                    let _ = t.send(Mt5Event::BacktestBars { number, reply: reply.map(|bars| (bars, spec)) });
                                });
                            }
                            Mt5Command::Fetch { key, instance, id, requests } => {
                                let c = client.clone();
                                let f = folds.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let mut bars = Vec::new();
                                    for r in requests {
                                        // A market that does not answer counts as having no bars.
                                        let secs = |ms: i64| ms / 1000;
                                        let got = history(&c, &f, &r.symbol, &r.timeframe, r.limit.max(1), r.from.map(secs), r.to.map(secs)).await;
                                        bars.push(got.unwrap_or_default());
                                    }
                                    let _ = t.send(Mt5Event::Fetched { key, instance, id, bars });
                                });
                            }
                            Mt5Command::Watch(set) => {
                                let _ = watch_tx.send(set);
                            }
                            Mt5Command::Unsubscribe { symbol, tf } => {
                                let tf = to_mt5_timeframe(&tf);
                                if let (Some((minutes, _)), Ok(mut folds)) = (folded(&tf), folds.lock()) {
                                    folds.remove(&(symbol.clone(), minutes));
                                }
                                let sent = wire(&tf);
                                wanted.remove(&(symbol.clone(), tf));
                                // Another chart may live on the same bars.
                                if !wanted.iter().any(|(s, t)| *s == symbol && wire(t) == sent) {
                                    let _ = client.unsubscribe(&symbol, &sent);
                                }
                            }
                        }
                    }
                });

                // Drain the event channel into the app, live bars in batches.
                let mut bars = Coalescer::default();
                let mut tick = tokio::time::interval(BATCH);
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    let event = tokio::select! {
                        event = ev_rx.recv() => match event {
                            Some(Mt5Event::LiveBar { symbol, tf, bar }) => {
                                bars.push(&symbol, &tf, bar);
                                continue;
                            }
                            Some(event) => event,
                            None => break,
                        },
                        Some(set) = watch_rx.recv() => {
                            bars.watch(set);
                            continue;
                        }
                        _ = tick.tick() => {
                            let due = bars.take();
                            if due.is_empty() {
                                continue;
                            }
                            Mt5Event::LiveBars(due)
                        }
                    };
                    if output.send(event).await.is_err() {
                        live_task.abort();
                        cmd_task.abort();
                        return;
                    }
                }
                live_task.abort();
                cmd_task.abort();
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_quarter_hours_make_one_bar() {
        let bar = |minute: i64, price: f64| Mt5Bar { time_ms: minute * 60_000, open: price, high: price + 1.0, low: price - 1.0, close: price + 0.5, volume: 2.0 };
        let out = fold(&[bar(0, 10.0), bar(15, 12.0), bar(30, 8.0), bar(45, 9.0)], 45);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].open, out[0].high, out[0].low, out[0].close, out[0].volume), (10.0, 13.0, 7.0, 8.5, 6.0));
        assert_eq!(out[1].time_ms, 45 * 60_000);
    }

    #[test]
    fn any_minutes_are_made_of_the_longest_the_terminal_has() {
        assert_eq!([folded("45"), folded("7"), folded("90"), folded("2880")], [Some((45, 15)), Some((7, 1)), Some((90, 30)), Some((2880, 720))]);
        assert_eq!([folded("5"), folded("240"), folded("D"), folded("15S")], [None; 4]);
        assert_eq!([wire("90"), wire("60"), wire("D")], ["30", "60", "D"]);
    }
}
