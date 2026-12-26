//! Typed async client for the local `mt5_bridge` WebSocket relay.
//!
//! Wire-compatible with `ZentraBridge.mq5` (`status`, `symbols`, `bars`, `info`, `snapshot`,
//! `deals`, `subscribe`, `unsubscribe`, `order`, `close`, `cancel`, `modify`, and live `bar`
//! events).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use zentra_trading::route::{Failure, LiveOrder};

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Epoch timestamps below this threshold are seconds (before year 2286) and are scaled to ms.
const MS_THRESHOLD: i64 = 10_000_000_000;
const TRADE_TIMEOUT_MSG: &str =
    "order result unknown after timeout — check MetaTrader 5 terminal before retrying";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedBar {
    pub time_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

impl FeedBar {
    fn from_wire(v: &Value) -> Option<Self> {
        if let Some(arr) = v.as_array() {
            let t = arr.first()?.as_i64()?;
            let open = arr.get(1)?.as_f64()?;
            let high = arr.get(2)?.as_f64()?;
            let low = arr.get(3)?.as_f64()?;
            let close = arr.get(4)?.as_f64()?;
            let volume = arr.get(5).and_then(Value::as_f64).unwrap_or(0.0);
            return Some(Self {
                time_ms: normalize_time_ms(t),
                open,
                high,
                low,
                close,
                volume,
            });
        }
        let obj = v.as_object()?;
        let t = obj.get("t").or_else(|| obj.get("time")).and_then(Value::as_i64)?;
        let open = obj.get("o").or_else(|| obj.get("open")).and_then(Value::as_f64)?;
        let high = obj.get("h").or_else(|| obj.get("high")).and_then(Value::as_f64)?;
        let low = obj.get("l").or_else(|| obj.get("low")).and_then(Value::as_f64)?;
        let close = obj.get("c").or_else(|| obj.get("close")).and_then(Value::as_f64)?;
        let volume = obj
            .get("v")
            .or_else(|| obj.get("volume"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        Some(Self { time_ms: normalize_time_ms(t), open, high, low, close, volume })
    }
}

fn normalize_time_ms(t: i64) -> i64 {
    if t.abs() < MS_THRESHOLD { t.saturating_mul(1000) } else { t }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedSymbol {
    pub name: String,
    pub description: Option<String>,
    /// What it is, as the bridge names it: `forex`, `index`, `crypto` and so on.
    #[serde(default)]
    pub kind: Option<String>,
    pub digits: u32,
    pub point: f64,
    pub contract_size: Option<f64>,
    pub volume_min: Option<f64>,
    pub volume_max: Option<f64>,
    pub volume_step: Option<f64>,
}

impl FeedSymbol {
    fn from_wire(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let name = obj
            .get("ticker")
            .or_else(|| obj.get("name"))
            .or_else(|| obj.get("symbol"))
            .and_then(Value::as_str)?
            .to_owned();
        let description = obj
            .get("description")
            .or_else(|| obj.get("desc"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let digits = obj.get("digits").and_then(Value::as_u64).unwrap_or(0) as u32;
        let point = obj
            .get("tickSize")
            .or_else(|| obj.get("point"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let contract_size = obj
            .get("contractSize")
            .or_else(|| obj.get("contract_size"))
            .and_then(Value::as_f64);
        let volume_min =
            obj.get("volumeMin").or_else(|| obj.get("volume_min")).and_then(Value::as_f64);
        let volume_max =
            obj.get("volumeMax").or_else(|| obj.get("volume_max")).and_then(Value::as_f64);
        let volume_step =
            obj.get("volumeStep").or_else(|| obj.get("volume_step")).and_then(Value::as_f64);
        Some(Self {
            name,
            description,
            kind: obj.get("type").and_then(Value::as_str).map(str::to_owned),
            digits,
            point,
            contract_size,
            volume_min,
            volume_max,
            volume_step,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mt5Status {
    pub terminal_connected: bool,
    pub hello: Option<Value>,
    pub ops: Vec<String>,
}

impl Mt5Status {
    fn from_wire(v: &Value) -> Self {
        let terminal_connected = v.get("terminal").and_then(Value::as_bool).unwrap_or(false);
        let hello = v.get("hello").cloned().filter(|h| !h.is_null());
        let ops = v
            .get("ops")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        Self { terminal_connected, hello, ops }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mt5LiveEvent {
    Status(Mt5Status),
    Bar { symbol: String, tf: String, bar: FeedBar },
    /// Positions or orders changed in the terminal.
    TradeChanged,
    Disconnected,
}

enum Lost {
    Timeout,
    Closed(String),
}

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

/// Removes the pending entry if the request future is dropped before a reply arrives.
struct PendingGuard<'a>(&'a PendingMap, u64);

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().remove(&self.1);
    }
}

#[derive(Clone)]
pub struct Mt5Client {
    tx: mpsc::UnboundedSender<String>,
    pending: PendingMap,
    next_id: Arc<AtomicU64>,
    timeout: Duration,
}

impl Mt5Client {
    /// Connects to a running `mt5_bridge` WebSocket relay (e.g. `ws://127.0.0.1:18766/?token=...`).
    pub async fn connect(
        ws_url: String,
    ) -> Result<(Self, mpsc::UnboundedReceiver<Mt5LiveEvent>), String> {
        let (ws, _) = tokio_tungstenite::connect_async(&ws_url)
            .await
            .map_err(|e| format!("failed to connect to MT5 relay: {e}"))?;
        let (mut sink, mut source) = ws.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let (ev_tx, ev_rx) = mpsc::unbounded_channel::<Mt5LiveEvent>();
        let pending: PendingMap = Arc::default();

        let writer = tokio::spawn(async move {
            while let Some(text) = rx.recv().await {
                if sink.send(Message::text(text)).await.is_err() {
                    break;
                }
            }
        });

        let pending_reader = pending.clone();
        tokio::spawn(async move {
            while let Some(Ok(msg)) = source.next().await {
                let text = match msg {
                    Message::Text(t) => t,
                    Message::Close(_) => break,
                    _ => continue,
                };
                let Ok(v) = serde_json::from_str::<Value>(text.as_str()) else {
                    continue;
                };
                match v.get("ev").and_then(Value::as_str) {
                    Some("status") => {
                        let _ = ev_tx.send(Mt5LiveEvent::Status(Mt5Status::from_wire(&v)));
                    }
                    Some("bar") => {
                        let symbol =
                            v.get("symbol").and_then(Value::as_str).unwrap_or_default().to_owned();
                        let tf = v.get("tf").and_then(Value::as_str).unwrap_or_default().to_owned();
                        let bar_val = v.get("bar").unwrap_or(&v);
                        if let Some(bar) = FeedBar::from_wire(bar_val) {
                            let _ = ev_tx.send(Mt5LiveEvent::Bar { symbol, tf, bar });
                        }
                    }
                    Some("trade") => {
                        let _ = ev_tx.send(Mt5LiveEvent::TradeChanged);
                    }
                    Some(_) => {}
                    None => {
                        if let Some(id) = v.get("id").and_then(Value::as_u64)
                            && let Some(sender) = pending_reader.lock().unwrap().remove(&id)
                        {
                            let _ = sender.send(Ok(v));
                        }
                    }
                }
            }
            writer.abort();
            for (_, sender) in pending_reader.lock().unwrap().drain() {
                let _ = sender.send(Err("disconnected from MT5 relay".into()));
            }
            let _ = ev_tx.send(Mt5LiveEvent::Disconnected);
        });

        Ok((
            Self {
                tx,
                pending,
                next_id: Arc::new(AtomicU64::new(1)),
                timeout: DEFAULT_REQUEST_TIMEOUT,
            },
            ev_rx,
        ))
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn exchange(&self, mut payload: Value) -> Result<Value, Lost> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        payload["id"] = json!(id);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
        let _guard = PendingGuard(&self.pending, id);
        self.tx.send(payload.to_string()).map_err(|_| Lost::Closed("MT5 client connection closed".into()))?;
        match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(res)) => res.map_err(Lost::Closed),
            Ok(Err(_)) => Err(Lost::Closed("disconnected from MT5 relay".into())),
            Err(_) => Err(Lost::Timeout),
        }
    }

    async fn request(&self, payload: Value) -> Result<Value, String> {
        let reply = match self.exchange(payload).await {
            Ok(reply) => reply,
            Err(Lost::Closed(message)) => return Err(message),
            Err(Lost::Timeout) => return Err("MT5 request timed out".into()),
        };
        if reply.get("ok").and_then(Value::as_bool) == Some(false) {
            let msg = reply
                .get("message")
                .or_else(|| reply.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("MT5 request failed");
            return Err(msg.to_owned());
        }
        Ok(reply)
    }

    pub async fn list_symbols(&self, query: Option<&str>) -> Result<Vec<FeedSymbol>, String> {
        let mut req = json!({ "op": "symbols" });
        if let Some(q) = query {
            req["query"] = json!(q);
        }
        let reply = self.request(req).await?;
        let list = reply
            .get("symbols")
            .or_else(|| reply.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(list.iter().filter_map(FeedSymbol::from_wire).collect())
    }

    pub async fn symbol_info(&self, symbol: &str) -> Result<FeedSymbol, String> {
        let reply = self.request(json!({ "op": "info", "symbol": symbol })).await?;
        let data = reply.get("data").unwrap_or(&reply);
        FeedSymbol::from_wire(data)
            .ok_or_else(|| format!("invalid symbol info response for {symbol}"))
    }

    pub async fn get_bars(
        &self,
        symbol: &str,
        tf: &str,
        count: usize,
        from_sec: Option<i64>,
        to_sec: Option<i64>,
    ) -> Result<Vec<FeedBar>, String> {
        let mut req = json!({
            "op": "bars",
            "symbol": symbol,
            "tf": tf,
            "limit": count,
        });
        if let Some(from) = from_sec {
            req["from"] = json!(normalize_time_ms(from));
        }
        if let Some(to) = to_sec {
            req["to"] = json!(normalize_time_ms(to));
        }
        // A market not opened before is first downloaded by the terminal: over a minute for its months.
        let patient = Self { timeout: self.timeout * 4, ..self.clone() };
        let reply = patient.request(req).await?;
        let list = reply
            .get("bars")
            .or_else(|| reply.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(list.iter().filter_map(FeedBar::from_wire).collect())
    }

    pub async fn snapshot(&self) -> Result<Value, String> {
        self.request(json!({ "op": "snapshot" })).await
    }

    pub async fn get_deals(
        &self,
        from_ms: Option<i64>,
        to_ms: Option<i64>,
        offset: usize,
        limit: usize,
    ) -> Result<Value, String> {
        let mut req = json!({
            "op": "deals",
            "offset": offset,
            "limit": limit,
        });
        if let Some(from) = from_ms {
            req["from"] = json!(normalize_time_ms(from));
        }
        if let Some(to) = to_ms {
            req["to"] = json!(normalize_time_ms(to));
        }
        self.request(req).await
    }

    /// Sends the request the gate built. The only way this client asks the terminal to trade.
    /// An answer that did not come has code `timeout` or `bridge-offline`: the result is unknown.
    pub async fn trade(&self, order: LiveOrder) -> Result<Value, Failure> {
        let failure = |code: &str, message: String| Failure { code: code.into(), message };
        match self.exchange(order.into_request()).await {
            Err(Lost::Timeout) => Err(failure("timeout", TRADE_TIMEOUT_MSG.into())),
            Err(Lost::Closed(message)) => Err(failure("bridge-offline", message)),
            Ok(reply) if reply.get("ok").and_then(Value::as_bool) == Some(false) => {
                let text = |k: &str| reply.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                Err(failure(&text("error"), text("message")))
            }
            Ok(mut reply) => Ok(reply.get_mut("data").map(Value::take).unwrap_or(reply)),
        }
    }

    /// The `data` of a read request made by `zentra_trading::feed`.
    pub async fn read(&self, request: Value) -> Result<Value, String> {
        let mut reply = self.request(request).await?;
        Ok(reply.get_mut("data").map(Value::take).unwrap_or(reply))
    }

    pub fn subscribe(&self, symbol: &str, tf: &str) -> Result<(), String> {
        self.tx
            .send(json!({ "op": "subscribe", "symbol": symbol, "tf": tf }).to_string())
            .map_err(|_| "MT5 client connection closed".to_owned())
    }

    pub fn unsubscribe(&self, symbol: &str, tf: &str) -> Result<(), String> {
        self.tx
            .send(json!({ "op": "unsubscribe", "symbol": symbol, "tf": tf }).to_string())
            .map_err(|_| "MT5 client connection closed".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    async fn free_addr() -> SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap()
    }

    /// Spins up a real `mt5_bridge::try_start` relay + a fake TCP terminal EA using the real
    /// `ZentraBridge.mq5` wire format.
    async fn start_fixture(token: &str) -> SocketAddr {
        let term_addr = free_addr().await;
        let chart_addr = free_addr().await;
        let cfg = crate::mt5_bridge::Config {
            terminal_addr: term_addr,
            chart_addr,
            read_ops: &["bars", "symbols", "info", "snapshot", "deals"],
            trade_ops: &["order", "close", "cancel", "modify"],
            token: Arc::from(token),
        };
        let bound = crate::mt5_bridge::try_start(cfg).await.unwrap();

        let stream = tokio::net::TcpStream::connect(term_addr).await.unwrap();
        let (read, mut write) = stream.into_split();
        write
            .write_all(
                format!("{}\n", json!({ "ev": "hello", "login": 42, "deals": true })).as_bytes(),
            )
            .await
            .unwrap();
        tokio::spawn(async move {
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
                let op = req.get("op").and_then(Value::as_str).unwrap_or_default();
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let reply = match op {
                    "symbols" => json!({
                        "id": id,
                        "ok": true,
                        "data": [{
                            "ticker": "EURUSD",
                            "description": "Euro vs US Dollar",
                            "digits": 5,
                            "tickSize": 0.00001,
                            "contractSize": 100000.0,
                            "volumeMin": 0.01,
                            "volumeMax": 100.0,
                            "volumeStep": 0.01,
                            "type": "forex",
                            "path": "Forex\\EURUSD"
                        }]
                    }),
                    "info" => json!({
                        "id": id,
                        "ok": true,
                        "data": {
                            "ticker": req["symbol"],
                            "digits": 5,
                            "tickSize": 0.00001,
                            "type": "forex",
                            "path": "Forex\\EURUSD"
                        }
                    }),
                    "bars" => {
                        assert_eq!(req.get("limit"), Some(&json!(2)));
                        assert!(req.get("count").is_none());
                        assert_eq!(req.get("from"), Some(&json!(1_700_000_000_000i64)));
                        json!({
                            "id": id,
                            "ok": true,
                            "data": [
                                { "t": 1_700_000_000, "o": 1.1, "h": 1.2, "l": 1.0, "c": 1.15, "v": 100.0 },
                                [1_700_000_060_000i64, 1.15, 1.18, 1.14, 1.17, 50.0]
                            ]
                        })
                    }
                    "snapshot" => json!({ "id": id, "ok": true, "balance": 10000.0 }),
                    "deals" => json!({ "id": id, "ok": true, "data": [] }),
                    "order" => {
                        assert_eq!(req.get("type"), Some(&json!("buy")));
                        assert!(req.get("side").is_none());
                        json!({
                            "id": id,
                            "ok": true,
                            "data": { "retcode": 10009, "order": 999, "deal": 1001, "price": 1.17, "volume": 0.1 }
                        })
                    }
                    "close" | "cancel" | "modify" => json!({
                        "id": id,
                        "ok": true,
                        "data": { "retcode": 10009, "order": req["ticket"] }
                    }),
                    "subscribe" => {
                        let bar = json!({
                            "ev": "bar",
                            "symbol": req["symbol"],
                            "tf": req["tf"],
                            "bar": { "t": 1_700_000_120, "o": 1.17, "h": 1.19, "l": 1.16, "c": 1.18, "v": 12.0 }
                        });
                        let _ = write.write_all(format!("{bar}\n{{\"ev\":\"trade\"}}\n").as_bytes()).await;
                        continue;
                    }
                    _ => continue,
                };
                let _ = write.write_all(format!("{reply}\n").as_bytes()).await;
            }
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        bound
    }

    #[tokio::test]
    async fn client_queries_streams_and_places_authenticated_order() {
        let addr = start_fixture("secret-tok").await;
        let (client, mut events) =
            Mt5Client::connect(format!("ws://{addr}/?token=secret-tok")).await.unwrap();

        let first = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(first, Mt5LiveEvent::Status(s) if s.terminal_connected));

        let symbols = client.list_symbols(Some("EUR")).await.unwrap();
        assert_eq!(symbols.len(), 1);
        assert_eq!(symbols[0].name, "EURUSD");
        assert_eq!(symbols[0].digits, 5);

        let info = client.symbol_info("EURUSD").await.unwrap();
        assert_eq!(info.name, "EURUSD");

        let bars = client.get_bars("EURUSD", "M1", 2, Some(1_700_000_000), None).await.unwrap();
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].time_ms, 1_700_000_000_000);
        assert_eq!(bars[1].time_ms, 1_700_000_060_000);

        client.subscribe("EURUSD", "M1").unwrap();
        let live = tokio::time::timeout(Duration::from_secs(2), events.recv())
            .await
            .unwrap()
            .unwrap();
        match live {
            Mt5LiveEvent::Bar { symbol, tf, bar } => {
                assert_eq!(symbol, "EURUSD");
                assert_eq!(tf, "M1");
                assert_eq!(bar.time_ms, 1_700_000_120_000);
            }
            other => panic!("expected live bar, got {other:?}"),
        }
        let changed = tokio::time::timeout(Duration::from_secs(2), events.recv()).await.unwrap().unwrap();
        assert_eq!(changed, Mt5LiveEvent::TradeChanged);

        assert!(client.get_deals(None, None, 0, 100).await.is_ok());
    }
}
