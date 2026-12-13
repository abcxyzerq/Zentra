//! Relay between a Zentra Expert Advisor and the charts in the webview.
//!
//! The app runs two instances on separate ports: one for ZentraBridge (charts, trading,
//! the journal) and one for ZentraAlgo (algo trading), so the two EAs never share a
//! connection. Each instance forwards only its own list of operations.
//!
//! MQL5 sockets can only connect out, and a webview cannot open raw TCP, so this
//! process listens on both sides: the terminal connects over TCP (newline-delimited
//! JSON) and charts connect over WebSocket. Request ids are rewritten so several
//! chart connections can share one terminal, and live subscriptions are reference
//! counted so the terminal streams each symbol/timeframe pair once.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;

pub const DEFAULT_TERMINAL_PORT: u16 = 18765;
pub const DEFAULT_CHART_PORT: u16 = 18766;
pub const DEFAULT_ALGO_TERMINAL_PORT: u16 = 18767;
pub const DEFAULT_ALGO_CHART_PORT: u16 = 18768;

/// The EA pings every 5 s while idle, but the terminal blocks it while it builds a
/// timeframe's history for the first time (tens of seconds for weekly bars). A closed
/// terminal drops the socket at once; this only catches one that hangs.
const TERMINAL_IDLE: Duration = Duration::from_secs(120);
/// A request the terminal never answers is dropped after this; the chart gave up long before
/// (its own timeout defaults to 120 s), and the terminal may stay connected for days.
const PENDING_TTL: Duration = Duration::from_secs(600);
pub struct Config {
    pub terminal_addr: SocketAddr,
    pub chart_addr: SocketAddr,
    /// Operations a chart may forward to the terminal. Everything else is dropped, except
    /// subscribe, unsubscribe and status, which the relay handles itself.
    pub ops: &'static [&'static str],
}

fn local_port(var: &str, default: u16) -> SocketAddr {
    let port = std::env::var(var).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
    SocketAddr::from(([127, 0, 0, 1], port))
}

impl Config {
    /// The ZentraBridge relay.
    pub fn from_env() -> Self {
        Config {
            terminal_addr: local_port("ZENTRA_MT5_TERMINAL_PORT", DEFAULT_TERMINAL_PORT),
            chart_addr: local_port("ZENTRA_MT5_CHART_PORT", DEFAULT_CHART_PORT),
            ops: &["bars", "symbols", "info", "snapshot", "deals", "order", "close", "cancel", "modify"],
        }
    }

    /// The ZentraAlgo relay.
    pub fn algo_from_env() -> Self {
        Config {
            terminal_addr: local_port("ZENTRA_ALGO_TERMINAL_PORT", DEFAULT_ALGO_TERMINAL_PORT),
            chart_addr: local_port("ZENTRA_ALGO_CHART_PORT", DEFAULT_ALGO_CHART_PORT),
            ops: &["bars", "symbols", "info", "positions", "target", "flatten"],
        }
    }
}

type SubKey = (String, String);

struct Terminal {
    conn: u64,
    tx: UnboundedSender<String>,
    hello: Value,
}

#[derive(Default)]
struct State {
    terminal: Option<Terminal>,
    clients: HashMap<u64, UnboundedSender<Message>>,
    /// Relay request id → (client, the client's own id, when it was sent).
    pending: HashMap<u64, (u64, Value, Instant)>,
    subs: HashMap<SubKey, HashSet<u64>>,
    /// The newest bar line per stream, so a later subscriber starts with the forming bar
    /// instead of waiting for the next tick (quiet markets may not tick for days).
    last_bar: HashMap<SubKey, String>,
    next_id: u64,
    /// This instance's forwarded operations, from its `Config`.
    ops: &'static [&'static str],
}

type Shared = Arc<Mutex<State>>;

impl State {
    fn next(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn status(&self) -> String {
        match &self.terminal {
            // "ops" lets other local readers see what this relay forwards before asking.
            Some(t) => json!({ "ev": "status", "terminal": true, "hello": t.hello, "ops": self.ops }).to_string(),
            None => json!({ "ev": "status", "terminal": false, "ops": self.ops }).to_string(),
        }
    }

    fn broadcast_status(&self) {
        let status = self.status();
        for tx in self.clients.values() {
            let _ = tx.send(Message::text(status.clone()));
        }
    }

    fn send_client(&self, client: u64, text: String) {
        if let Some(tx) = self.clients.get(&client) {
            let _ = tx.send(Message::text(text));
        }
    }

    fn send_terminal(&self, line: String) {
        if let Some(t) = &self.terminal {
            let _ = t.tx.send(line);
        }
    }

    fn fail_pending(&mut self) {
        for (_, (client, id, _)) in self.pending.drain() {
            if let Some(tx) = self.clients.get(&client) {
                let reply = json!({ "id": id, "ok": false, "error": "terminal-offline", "message": "MetaTrader 5 disconnected" });
                let _ = tx.send(Message::text(reply.to_string()));
            }
        }
    }
}

pub async fn run(config: Config) {
    let terminal = match TcpListener::bind(config.terminal_addr).await {
        Ok(l) => l,
        Err(e) => return eprintln!("MT5 bridge: cannot listen on {}: {e}", config.terminal_addr),
    };
    let charts = match TcpListener::bind(config.chart_addr).await {
        Ok(l) => l,
        Err(e) => return eprintln!("MT5 bridge: cannot listen on {}: {e}", config.chart_addr),
    };
    eprintln!("MT5 bridge: terminal on {}, charts on ws://{}", config.terminal_addr, config.chart_addr);
    let state: Shared = Arc::new(Mutex::new(State { ops: config.ops, ..State::default() }));
    let s = state.clone();
    tokio::spawn(async move {
        loop {
            match terminal.accept().await {
                Ok((stream, _)) => drop(tokio::spawn(serve_terminal(s.clone(), stream))),
                // Out of file descriptors fails at once; without a pause this spins a core.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    });
    loop {
        match charts.accept().await {
            Ok((stream, _)) => drop(tokio::spawn(serve_client(state.clone(), stream))),
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

async fn serve_terminal(state: Shared, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    // The first line must be the EA's hello; anything else is not a bridge.
    let hello = match tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await {
        Ok(Ok(Some(line))) => match serde_json::from_str::<Value>(&line) {
            Ok(v) if v["ev"] == "hello" => v,
            _ => return,
        },
        _ => return,
    };
    let (tx, mut rx) = unbounded_channel::<String>();
    let conn = {
        let mut st = state.lock().unwrap();
        // The first terminal keeps the relay. A second bridge EA (another chart, another
        // terminal, an older build) taking over would be taken over back on its next retry,
        // every few seconds: each swap failed every request and reloaded every chart.
        // The one exception: a bridge that reads closed deals replaces one that cannot, so
        // an old EA left on a chart cannot keep trade history from the journal. It cannot
        // take the relay back, so there is at most one swap.
        if let Some(current) = &st.terminal {
            if !(reads_deals(&hello) && !reads_deals(&current.hello)) {
                return;
            }
            st.fail_pending();
        }
        let conn = st.next();
        // It may be logged in to another account, whose bars differ.
        st.last_bar.clear();
        for (symbol, tf) in st.subs.keys() {
            let _ = tx.send(json!({ "op": "subscribe", "symbol": symbol, "tf": tf }).to_string());
        }
        st.terminal = Some(Terminal { conn, tx, hello });
        st.broadcast_status();
        conn
    };
    let writer = tokio::spawn(async move {
        while let Some(mut line) = rx.recv().await {
            line.push('\n');
            if write.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    while let Ok(Ok(Some(line))) = tokio::time::timeout(TERMINAL_IDLE, lines.next_line()).await {
        if !on_terminal_line(&state, conn, &line) {
            break;
        }
    }
    writer.abort();
    let mut st = state.lock().unwrap();
    if st.terminal.as_ref().map(|t| t.conn) == Some(conn) {
        st.terminal = None;
        st.fail_pending();
        st.broadcast_status();
    }
}

/// ZentraBridge 1.12 and later announce that they serve the account's closed deals.
fn reads_deals(hello: &Value) -> bool {
    hello.get("deals").and_then(Value::as_bool) == Some(true)
}

/// Routes one line from the terminal. Returns false once this connection was replaced.
fn on_terminal_line(state: &Shared, conn: u64, line: &str) -> bool {
    let Ok(mut msg) = serde_json::from_str::<Value>(line) else { return true };
    let mut st = state.lock().unwrap();
    if st.terminal.as_ref().map(|t| t.conn) != Some(conn) {
        return false;
    }
    match msg.get("ev").and_then(Value::as_str) {
        Some("bar") => {
            let key = (field(&msg, "symbol"), field(&msg, "tf"));
            let Some(subscribers) = st.subs.get(&key) else { return true };
            for client in subscribers {
                st.send_client(*client, line.to_owned());
            }
            st.last_bar.insert(key, line.to_owned());
        }
        Some("hello") => {
            if let Some(t) = st.terminal.as_mut() {
                t.hello = msg;
            }
            // A repeated hello announces an account switch: cached bars belong to the old one.
            st.last_bar.clear();
            st.broadcast_status();
        }
        Some(_) => {}
        None => {
            let Some(id) = msg.get("id").and_then(Value::as_u64) else { return true };
            if let Some((client, original, _)) = st.pending.remove(&id) {
                msg["id"] = original;
                st.send_client(client, msg.to_string());
            }
        }
    }
    true
}

async fn serve_client(state: Shared, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let handshake = tokio_tungstenite::accept_hdr_async(stream, check_origin);
    let Ok(Ok(ws)) = tokio::time::timeout(Duration::from_secs(5), handshake).await else { return };
    let (mut sink, mut source) = ws.split();
    let (tx, mut rx) = unbounded_channel::<Message>();
    let client = {
        let mut st = state.lock().unwrap();
        let client = st.next();
        let _ = tx.send(Message::text(st.status()));
        st.clients.insert(client, tx);
        client
    };
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sink.send(msg).await.is_err() {
                break;
            }
        }
    });
    while let Some(Ok(msg)) = source.next().await {
        match msg {
            Message::Text(text) => on_client_message(&state, client, text.as_str()),
            Message::Close(_) => break,
            _ => {}
        }
    }
    writer.abort();
    let mut st = state.lock().unwrap();
    st.clients.remove(&client);
    st.pending.retain(|_, (c, _, _)| *c != client);
    let mut emptied = Vec::new();
    for (key, set) in st.subs.iter_mut() {
        if set.remove(&client) && set.is_empty() {
            emptied.push(key.clone());
        }
    }
    for (symbol, tf) in emptied {
        st.subs.remove(&(symbol.clone(), tf.clone()));
        st.last_bar.remove(&(symbol.clone(), tf.clone()));
        st.send_terminal(json!({ "op": "unsubscribe", "symbol": symbol, "tf": tf }).to_string());
    }
}

fn on_client_message(state: &Shared, client: u64, text: &str) {
    let Ok(Value::Object(mut msg)) = serde_json::from_str::<Value>(text) else { return };
    let op = msg.get("op").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut st = state.lock().unwrap();
    match op.as_str() {
        "subscribe" | "unsubscribe" => {
            let (symbol, tf) = (str_field(&msg, "symbol"), str_field(&msg, "tf"));
            if symbol.is_empty() || tf.is_empty() {
                return;
            }
            let key = (symbol.clone(), tf.clone());
            let forward = if op == "subscribe" {
                let set = st.subs.entry(key.clone()).or_default();
                let first = set.insert(client) && set.len() == 1;
                if let Some(line) = st.last_bar.get(&key).filter(|_| !first) {
                    st.send_client(client, line.clone());
                }
                first
            } else {
                let emptied = st.subs.get_mut(&key).is_some_and(|set| set.remove(&client) && set.is_empty());
                if emptied {
                    st.subs.remove(&key);
                    st.last_bar.remove(&key);
                }
                emptied
            };
            if forward {
                st.send_terminal(json!({ "op": op, "symbol": symbol, "tf": tf }).to_string());
            }
        }
        "status" => st.send_client(client, st.status()),
        _ if st.ops.contains(&op.as_str()) => {
            let Some(original) = msg.get("id").cloned() else { return };
            if st.terminal.is_none() {
                let reply = json!({ "id": original, "ok": false, "error": "terminal-offline", "message": "MetaTrader 5 is not connected" });
                st.send_client(client, reply.to_string());
                return;
            }
            let id = st.next();
            st.pending.retain(|_, (_, _, at)| at.elapsed() < PENDING_TTL);
            st.pending.insert(id, (client, original, Instant::now()));
            msg.insert("id".into(), json!(id));
            st.send_terminal(Value::Object(msg).to_string());
        }
        _ => {}
    }
}

fn field(msg: &Value, key: &str) -> String {
    msg.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn str_field(msg: &serde_json::Map<String, Value>, key: &str) -> String {
    msg.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Only local pages may read the terminal's data; any website could otherwise
/// connect to this port from the user's browser.
fn check_origin(req: &Request, res: Response) -> Result<Response, ErrorResponse> {
    match req.headers().get("origin").and_then(|v| v.to_str().ok()) {
        Some(origin) if !origin_allowed(origin) => {
            let mut err = ErrorResponse::new(Some("origin not allowed".into()));
            *err.status_mut() = StatusCode::FORBIDDEN;
            Err(err)
        }
        _ => Ok(res),
    }
}

fn origin_allowed(origin: &str) -> bool {
    let Some((scheme, rest)) = origin.split_once("://") else { return false };
    let host = if rest.starts_with('[') {
        rest.split_inclusive(']').next().unwrap_or_default()
    } else {
        rest.split([':', '/']).next().unwrap_or_default()
    };
    match scheme {
        "tauri" => true,
        "http" | "https" => matches!(host, "localhost" | "127.0.0.1" | "[::1]") || host.ends_with(".localhost"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// A relay's terminal side on a free port.
    async fn terminal_relay() -> (SocketAddr, Shared) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state: Shared = Arc::default();
        let s = state.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve_terminal(s.clone(), stream));
            }
        });
        (addr, state)
    }

    fn login(st: &Shared) -> Option<Value> {
        st.lock().unwrap().terminal.as_ref().map(|t| t.hello["login"].clone())
    }

    async fn connect(addr: SocketAddr, hello: Value) -> TcpStream {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(format!("{hello}\n").as_bytes()).await.unwrap();
        stream
    }

    async fn wait_for_login(state: &Shared, expected: Value) {
        for _ in 0..200 {
            if login(state).as_ref() == Some(&expected) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(login(state), Some(expected));
    }

    async fn assert_turned_away(mut stream: TcpStream) {
        let mut buf = [0u8; 64];
        let read = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await.expect("the terminal is closed");
        assert!(matches!(read, Ok(0) | Err(_)), "the terminal is turned away");
    }

    #[tokio::test]
    async fn first_terminal_keeps_the_relay() {
        let (addr, state) = terminal_relay().await;
        let first = connect(addr, json!({ "ev": "hello", "login": 1 })).await;
        wait_for_login(&state, json!(1)).await;

        assert_turned_away(connect(addr, json!({ "ev": "hello", "login": 2 })).await).await;
        assert_eq!(login(&state), Some(json!(1)), "the first terminal keeps the relay");
        drop(first);
    }

    #[tokio::test]
    async fn a_bridge_that_reads_deals_replaces_one_that_cannot() {
        let (addr, state) = terminal_relay().await;
        let old = connect(addr, json!({ "ev": "hello", "login": 1 })).await;
        wait_for_login(&state, json!(1)).await;

        let new = connect(addr, json!({ "ev": "hello", "login": 2, "deals": true })).await;
        wait_for_login(&state, json!(2)).await;
        assert_turned_away(old).await;

        assert_turned_away(connect(addr, json!({ "ev": "hello", "login": 3 })).await).await;
        assert_eq!(login(&state), Some(json!(2)), "the old bridge cannot take the relay back");
        drop(new);
    }

    #[test]
    fn allows_local_and_app_origins() {
        for origin in ["http://localhost:5191", "http://127.0.0.1:5190", "http://[::1]:5191", "tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"] {
            assert!(origin_allowed(origin), "{origin}");
        }
    }

    #[test]
    fn rejects_remote_origins() {
        for origin in ["https://example.com", "http://localhost.example.com", "http://127.0.0.1.example.com", "null", "file://"] {
            assert!(!origin_allowed(origin), "{origin}");
        }
    }
}
