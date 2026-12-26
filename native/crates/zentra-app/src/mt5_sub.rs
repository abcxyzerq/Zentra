use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::SinkExt;
use iced::Subscription;
use iced::stream;
use tokio::sync::mpsc;
use zentra_backend::mt5_bridge;
use zentra_backend::mt5_client::{FeedBar, Mt5Client, Mt5LiveEvent, Mt5Status};
use zentra_backend::token;
use serde_json::Value;
use crate::feed::{FeedCommand, FeedEvent};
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
pub fn fold(bars: &[FeedBar], minutes: i64) -> Vec<FeedBar> {
    let mut out: Vec<FeedBar> = Vec::new();
    for b in bars {
        let time_ms = fold_start(b.time_ms, minutes);
        match out.last_mut().filter(|last| last.time_ms == time_ms) {
            Some(last) => {
                last.high = last.high.max(b.high);
                last.low = last.low.min(b.low);
                last.close = b.close;
                last.volume += b.volume;
            }
            None => out.push(FeedBar { time_ms, ..b.clone() }),
        }
    }
    out
}

/// What the bar forming is folded from, per symbol and length in minutes on a chart.
type Folds = Arc<Mutex<BTreeMap<(String, i64), BTreeMap<i64, FeedBar>>>>;

fn keep(part: &mut BTreeMap<i64, FeedBar>, bar: FeedBar, minutes: i64) {
    let start = fold_start(bar.time_ms, minutes);
    if part.keys().next_back().is_none_or(|&last| fold_start(last, minutes) <= start) {
        part.retain(|&t, _| fold_start(t, minutes) == start);
        part.insert(bar.time_ms, bar);
    }
}

/// History in any timeframe the app offers.
async fn history(c: &Mt5Client, folds: &Folds, symbol: &str, tf: &str, limit: usize, from: Option<i64>, to: Option<i64>) -> Result<Vec<FeedBar>, String> {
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
async fn paged_history(c: &Mt5Client, folds: &Folds, symbol: &str, tf: &str, from_ms: i64, to_ms: i64) -> Result<Vec<FeedBar>, String> {
    const PAGE: usize = 5000;
    // Far past a year of one-minute bars and their warm-up.
    const MOST: usize = 1_000_000;
    let mut pages: Vec<Vec<FeedBar>> = Vec::new();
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
    let mut out: Vec<FeedBar> = pages.into_iter().rev().flatten().filter(|b| b.time_ms >= from_ms && b.time_ms <= to_ms).collect();
    out.dedup_by_key(|b| b.time_ms);
    Ok(out)
}

/// Live bars reach the app at most this often: 30 redraws a second. The first bar after
/// a pause does not wait.
pub const BATCH: Duration = Duration::from_millis(33);

/// Holds live bars between redraws. A bar held again replaces the earlier state; bars of
/// markets no chart on screen shows wait until one does.
#[derive(Default)]
pub struct Coalescer {
    held: BTreeMap<(String, String, i64), FeedBar>,
    /// `None` until the app says what is on screen.
    watched: Option<BTreeSet<(String, String)>>,
}

/// Charts name timeframes `60`, the terminal `H1`.
fn market(symbol: &str, tf: &str) -> (String, String) {
    (symbol.to_string(), normalize_timeframe(tf))
}

impl Coalescer {
    pub fn push(&mut self, symbol: &str, tf: &str, bar: FeedBar) {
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
    pub fn take(&mut self) -> Vec<(String, String, FeedBar)> {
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
async fn algo_worker(ws_url: String, mut output: iced::futures::channel::mpsc::Sender<FeedEvent>) {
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
        if output.send(FeedEvent::Algo(AlgoEvent::Connected(tx))).await.is_err() {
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
                    // ZentraAlgo does not send it.
                    Some(Mt5LiveEvent::TradeChanged) => continue,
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
            if output.send(FeedEvent::Algo(event)).await.is_err() {
                return;
            }
        }
        let off = AlgoEvent::Status { terminal: false, account: None };
        if output.send(FeedEvent::Algo(off)).await.is_err() {
            return;
        }
    }
}

/// Drains the event channel into the app, live bars in batches. False once the app is gone.
async fn deliver(
    events: &mut mpsc::UnboundedReceiver<FeedEvent>,
    watched: &mut mpsc::UnboundedReceiver<BTreeSet<(String, String)>>,
    output: &mut iced::futures::channel::mpsc::Sender<FeedEvent>,
) -> bool {
    let mut bars = Coalescer::default();
    let mut next = tokio::time::Instant::now();
    let mut held = false;
    loop {
        let event = tokio::select! {
            // In this order: bars that came together leave together.
            biased;
            event = events.recv() => match event {
                Some(FeedEvent::LiveBar { symbol, tf, bar }) => {
                    bars.push(&symbol, &tf, bar);
                    held = true;
                    continue;
                }
                Some(event) => event,
                None => return true,
            },
            Some(set) = watched.recv() => {
                bars.watch(set);
                held = true;
                continue;
            }
            _ = tokio::time::sleep_until(next), if held => {
                held = false;
                let due = bars.take();
                if due.is_empty() {
                    continue;
                }
                next = tokio::time::Instant::now() + BATCH;
                FeedEvent::LiveBars(due)
            }
        };
        if output.send(event).await.is_err() {
            return false;
        }
    }
}

/// Background subscription that starts both embedded MT5 relays and connects `Mt5Client`
/// with a persistent reconnect loop and non-dropping channel sends.
pub fn mt5_subscription() -> Subscription<FeedEvent> {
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
                        if output.send(FeedEvent::PortsTaken(retry)).await.is_err() || again.recv().await.is_none() {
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

                let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<FeedCommand>();
                if output.send(FeedEvent::Connected(cmd_tx)).await.is_err() {
                    return;
                }

                let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<FeedEvent>();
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
                                let _ = live_ev_tx.send(FeedEvent::Status(status));
                                if is_online {
                                    let c = live_client.clone();
                                    let t = live_ev_tx.clone();
                                    tokio::spawn(async move {
                                        // Without an answer too: what waits for the list goes on.
                                        let _ = t.send(FeedEvent::Symbols(c.list_symbols(None).await.unwrap_or_default()));
                                    });
                                }
                            }
                            Mt5LiveEvent::Bar { symbol, tf, bar } => {
                                if let (Ok(mut folds), Ok(part_minutes)) = (live_folds.lock(), normalize_timeframe(&tf).parse::<i64>()) {
                                    for ((_, minutes), part) in folds.iter_mut().filter(|((s, m), _)| *s == symbol && folded(&m.to_string()).is_some_and(|f| f.1 == part_minutes)) {
                                        keep(part, bar.clone(), *minutes);
                                        if let Some(bar) = fold(&part.values().cloned().collect::<Vec<_>>(), *minutes).pop() {
                                            let _ = live_ev_tx.send(FeedEvent::LiveBar { symbol: symbol.clone(), tf: minutes.to_string(), bar });
                                        }
                                    }
                                }
                                let _ = live_ev_tx.send(FeedEvent::LiveBar { symbol, tf, bar });
                            }
                            Mt5LiveEvent::TradeChanged => {
                                let _ = live_ev_tx.send(FeedEvent::TradeChanged);
                            }
                            Mt5LiveEvent::Disconnected => {
                                let _ = live_ev_tx.send(FeedEvent::Status(Mt5Status {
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
                            FeedCommand::LoadBars { symbol, tf, limit } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                let f = folds.clone();
                                tokio::spawn(async move {
                                    match history(&c, &f, &symbol, &tf, limit, None, None).await {
                                        Ok(bars) => {
                                            let _ = t.send(FeedEvent::Bars { symbol, tf, bars });
                                        }
                                        Err(error) => {
                                            let _ = t.send(FeedEvent::BarsFailed { symbol, tf, error });
                                        }
                                    }
                                });
                            }
                            FeedCommand::LoadOlderBars {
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
                                            let _ = t.send(FeedEvent::OlderBars { symbol, tf, bars });
                                        }
                                        Err(err) => {
                                            let _ = t.send(FeedEvent::Error(err));
                                        }
                                    }
                                });
                            }
                            FeedCommand::ListSymbols { query } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    match c.list_symbols(query.as_deref()).await {
                                        Ok(symbols) => {
                                            let _ = t.send(FeedEvent::Symbols(symbols));
                                        }
                                        Err(err) => {
                                            let _ = t.send(FeedEvent::Error(err));
                                        }
                                    }
                                });
                            }
                            FeedCommand::LoadInfo { symbol } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    if let Ok(info) = c.symbol_info(&symbol).await {
                                        let _ = t.send(FeedEvent::SymbolInfo(info));
                                    }
                                });
                            }
                            FeedCommand::Subscribe { symbol, tf } => {
                                let tf = to_mt5_timeframe(&tf);
                                if let (Some((minutes, _)), Ok(mut folds)) = (folded(&tf), folds.lock()) {
                                    folds.entry((symbol.clone(), minutes)).or_default();
                                }
                                let _ = client.subscribe(&symbol, &wire(&tf));
                                wanted.insert((symbol, tf));
                            }
                            FeedCommand::Trade(order) => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let id = order.id();
                                    let result = c.trade(order).await;
                                    let _ = t.send(FeedEvent::Traded { id, result });
                                });
                            }
                            FeedCommand::Snapshot(requests) => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    // Together: one by one, each symbol would cost another round trip.
                                    let replies = futures_util::future::join_all(requests.into_iter().map(|r| c.read(r))).await;
                                    let _ = t.send(FeedEvent::Snapshots(replies));
                                });
                            }
                            FeedCommand::Deals { day, request } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let reply = c.read(request).await;
                                    let _ = t.send(FeedEvent::Deals { day, reply });
                                });
                            }
                            FeedCommand::JournalDeals { number, request } => {
                                let c = client.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let reply = c.read(request).await;
                                    let _ = t.send(FeedEvent::JournalDeals { number, reply });
                                });
                            }
                            FeedCommand::BacktestBars { number, symbol, tf, from_ms, to_ms } => {
                                let c = client.clone();
                                let f = folds.clone();
                                let t = cmd_ev_tx.clone();
                                tokio::spawn(async move {
                                    let reply = paged_history(&c, &f, &symbol, &tf, from_ms, to_ms).await;
                                    let spec = c.read(zentra_trading::feed::snapshot_request(number, &symbol)).await.ok().and_then(|mut d| d.get_mut("spec").map(Value::take)).filter(|s| !s.is_null());
                                    let _ = t.send(FeedEvent::BacktestBars { number, reply: reply.map(|bars| (bars, spec)) });
                                });
                            }
                            FeedCommand::Fetch { key, instance, id, requests } => {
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
                                    let _ = t.send(FeedEvent::Fetched { key, instance, id, bars });
                                });
                            }
                            FeedCommand::Watch(set) => {
                                let _ = watch_tx.send(set);
                            }
                            FeedCommand::Unsubscribe { symbol, tf } => {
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

                let alive = deliver(&mut ev_rx, &mut watch_rx, &mut output).await;
                live_task.abort();
                cmd_task.abort();
                if !alive {
                    return;
                }
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_quarter_hours_make_one_bar() {
        let bar = |minute: i64, price: f64| FeedBar { time_ms: minute * 60_000, open: price, high: price + 1.0, low: price - 1.0, close: price + 0.5, volume: 2.0 };
        let out = fold(&[bar(0, 10.0), bar(15, 12.0), bar(30, 8.0), bar(45, 9.0)], 45);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].open, out[0].high, out[0].low, out[0].close, out[0].volume), (10.0, 13.0, 7.0, 8.5, 6.0));
        assert_eq!(out[1].time_ms, 45 * 60_000);
    }

    #[tokio::test]
    async fn the_first_bar_after_a_pause_does_not_wait_and_a_burst_is_batched() {
        let (tx, mut events) = mpsc::unbounded_channel();
        let (_watch, mut watched) = mpsc::unbounded_channel();
        let (mut output, mut out) = iced::futures::channel::mpsc::channel(64);
        tokio::spawn(async move { deliver(&mut events, &mut watched, &mut output).await });
        let live = |close: f64| FeedEvent::LiveBar { symbol: "S".into(), tf: "M1".into(), bar: FeedBar { time_ms: 0, open: 1.0, high: 9.0, low: 0.0, close, volume: 1.0 } };
        let close = |event: Option<FeedEvent>| match event {
            Some(FeedEvent::LiveBars(bars)) => bars.iter().map(|b| b.2.close).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        use futures_util::StreamExt;
        let mut waits = Vec::new();
        for i in 0..20 {
            tokio::time::sleep(Duration::from_millis(40)).await;
            let sent = std::time::Instant::now();
            tx.send(live(f64::from(i))).unwrap();
            assert_eq!(close(out.next().await), [f64::from(i)]);
            waits.push(sent.elapsed());
        }
        waits.sort();
        assert!(waits[10] < Duration::from_millis(5), "{waits:?}");
        // Right after a batch, updates of one bar wait together and the newest wins.
        for c in [21.0, 22.0, 23.0] {
            tx.send(live(c)).unwrap();
        }
        assert_eq!(close(out.next().await), [23.0]);
    }

    #[test]
    fn any_minutes_are_made_of_the_longest_the_terminal_has() {
        assert_eq!([folded("45"), folded("7"), folded("90"), folded("2880")], [Some((45, 15)), Some((7, 1)), Some((90, 30)), Some((2880, 720))]);
        assert_eq!([folded("5"), folded("240"), folded("D"), folded("15S")], [None; 4]);
        assert_eq!([wire("90"), wire("60"), wire("D")], ["30", "60", "D"]);
    }
}
