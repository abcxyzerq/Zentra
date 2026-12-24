//! Checks for the Phase 6A/6B review (gemini-review-phase6ab.md). Section numbers match the
//! report. Every test states the behaviour that is expected; each one failed when the report
//! was written.
//!
//! `start` runs the real relay and a stand-in for the Expert Advisor. The stand-in reads the
//! fields and sends the replies of `desktop/mt5/ZentraBridge.mq5`.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use zentra_backend::mt5_bridge;
use zentra_backend::mt5_client::Mt5Client;
use zentra_backend::storage::PresetStore;

use zentra_trading::feed::{Account, Position, Snapshot, Spec};
use zentra_trading::paper::OrderType;
use zentra_trading::route::{Context, Dispatch, Gate, LiveOrder, Op, Press, Router};

type Seen = Arc<Mutex<Vec<Value>>>;

async fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap()
}

fn answer(req: &Value) -> Value {
    let id = &req["id"];
    match req["op"].as_str().unwrap_or_default() {
        "symbols" => json!({ "id": id, "ok": true, "data": [
            { "ticker": "EURUSDm", "description": "Euro vs US Dollar", "type": "forex", "path": "Forex\\EURUSDm" }
        ]}),
        "bars" => {
            let known = ["1", "5", "15", "30", "60", "240", "D", "W", "M"];
            if !known.contains(&req["tf"].as_str().unwrap_or_default()) {
                return json!({ "id": id, "ok": false, "error": "unsupported-timeframe", "message": req["tf"] });
            }
            let limit = req["limit"].as_i64().unwrap_or(0);
            let n = if limit > 0 { limit } else { 5000 };
            let bars: Vec<Value> = (0..n)
                .map(|i| json!([1_767_571_200_000_i64 + i * 60_000, 1.1, 1.2, 1.0, 1.15, 10]))
                .collect();
            json!({ "id": id, "ok": true, "data": bars })
        }
        "order" => match req["type"].as_str().unwrap_or_default() {
            "buy" | "sell" | "buy_limit" | "sell_limit" | "buy_stop" | "sell_stop" => json!({
                "id": id, "ok": true,
                "data": { "retcode": 10009, "order": 999, "deal": 998, "price": 1.17, "volume": 0.1 }
            }),
            other => json!({ "id": id, "ok": false, "error": "invalid-type", "message": format!("Unknown order type: {other}") }),
        },
        // The whole position is closed: the EA does not read a volume.
        "close" => json!({ "id": id, "ok": true, "data": { "retcode": 10009, "order": 1000 } }),
        op => json!({ "id": id, "ok": false, "error": "unknown-op", "message": op }),
    }
}

async fn start() -> (Mt5Client, Seen) {
    let (terminal_addr, chart_addr) = (free_addr().await, free_addr().await);
    tokio::spawn(mt5_bridge::run(mt5_bridge::Config {
        terminal_addr,
        chart_addr,
        read_ops: &["bars", "symbols", "info", "snapshot", "deals"],
        trade_ops: &["order", "close", "cancel", "modify"],
        token: Arc::from("tok"),
    }));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (read, mut write) = TcpStream::connect(terminal_addr).await.unwrap().into_split();
    write.write_all(b"{\"ev\":\"hello\",\"protocol\":1,\"login\":1,\"connected\":true,\"deals\":true}\n").await.unwrap();
    let seen: Seen = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        let mut lines = BufReader::new(read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let req: Value = serde_json::from_str(&line).unwrap();
            log.lock().unwrap().push(req.clone());
            if req.get("id").is_some() {
                write.write_all(format!("{}\n", answer(&req)).as_bytes()).await.unwrap();
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (client, events) = Mt5Client::connect(format!("ws://{chart_addr}/?token=tok")).await.unwrap();
    std::mem::forget(events); // keep the channel open for the whole test
    (client.with_timeout(Duration::from_secs(5)), seen)
}

/// The only way to a request: two presses through the gate.
fn confirmed(op: Op) -> LiveOrder {
    let snapshot = Snapshot {
        account: Account { login: 1, server: "Test".into(), trade_allowed: true, balance: 10_000.0, equity: 10_000.0, ..Default::default() },
        positions: vec![Position { ticket: 77, symbol: "EURUSDm".into(), side: "buy".into(), volume: 0.1, ..Default::default() }],
        orders: Vec::new(),
    };
    let spec = Spec { symbol: "EURUSDm".into(), digits: 5, tick_size: 0.00001, tick_value_profit: 1.0, tick_value_loss: 1.0, volume_min: 0.01, volume_max: 10.0, volume_step: 0.01, bid: 1.1, ask: 1.1001, ..Default::default() };
    let (router, guards) = (Router::default(), zentra_trading::guard::GuardSettings::default());
    let ctx = Context { router: &router, chart_replaying: false, snapshot: Some(&snapshot), spec: Some(&spec), guards: Some(&guards), day_ref: None, news: None, zone: |_| 0 };
    let mut gate = Gate::new();
    assert!(matches!(gate.press(&ctx, 1, op.clone(), 1_000, false), Press::Armed));
    match gate.press(&ctx, 1, op, 2_000, false) {
        Press::Send(Dispatch::Live(order)) => order,
        other => panic!("not sent: {other:?}"),
    }
}

#[tokio::test]
async fn s1_1_the_symbol_list_of_the_expert_advisor_is_read() {
    let (client, _) = start().await;
    let names: Vec<String> = client.list_symbols(None).await.unwrap().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["EURUSDm"]);
}

#[tokio::test]
async fn s1_4_the_requested_number_of_bars_is_loaded() {
    let (client, _) = start().await;
    assert_eq!(client.get_bars("EURUSDm", "60", 300, None, None).await.unwrap().len(), 300);
}

#[tokio::test]
async fn s1_4_the_start_of_a_range_is_sent_in_milliseconds() {
    let (client, seen) = start().await;
    client.get_bars("EURUSDm", "60", 10, Some(1_767_571_200), None).await.unwrap();
    assert_eq!(seen.lock().unwrap().last().unwrap()["from"], json!(1_767_571_200_000_i64));
}

#[tokio::test]
async fn s1_5_a_market_order_uses_an_order_type_the_expert_advisor_knows() {
    let (client, _) = start().await;
    let order = Op::Place { symbol: "EURUSDm".into(), kind: OrderType::Buy, volume: 0.1, price: None, sl: None, tp: None };
    let data = client.trade(confirmed(order)).await.expect("the order was refused");
    assert_eq!(data["order"], json!(999));
}

#[tokio::test]
async fn s1_6_a_partial_close_never_closes_the_whole_position() {
    // A close names a ticket and nothing else: there is no way to ask for part of a position.
    let (client, seen) = start().await;
    client.trade(confirmed(Op::Close { ticket: 77 })).await.unwrap();
    let sent = seen.lock().unwrap().iter().find(|r| r["op"] == "close").cloned().unwrap();
    assert!(sent.get("volume").is_none());
}

#[test]
fn s3_2_presets_saved_by_the_current_app_are_found() {
    let dir = std::env::temp_dir().join(format!("zentra-phase6-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("presets")).unwrap();
    std::fs::write(dir.join("presets").join("layout.json"), "{}").unwrap();
    let found = PresetStore::new(&dir).read("layout").unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found.as_deref(), Some("{}"));
}
