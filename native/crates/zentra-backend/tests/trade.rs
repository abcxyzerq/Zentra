//! Orders against a fake Expert Advisor behind the real relay, on free ports: every request
//! type with its fields, a refusal, a timeout and a lost connection.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use zentra_backend::mt5_bridge;
use zentra_backend::mt5_client::Mt5Client;

use zentra_trading::feed::{Account, Order, Position, Snapshot, Spec, parse_snapshot, snapshot_request};
use zentra_trading::lines::Change;
use zentra_trading::paper::OrderType;
use zentra_trading::route::{Context, Dispatch, Gate, LiveOrder, Op, Outcome, Press, Router};

type Seen = Arc<Mutex<Vec<Value>>>;

async fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap()
}

/// `answers` turns a request into a reply; none leaves it unanswered; `"drop"` hangs up.
async fn start(answers: fn(&Value) -> Option<Value>) -> (Mt5Client, Seen) {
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
            match answers(&req) {
                Some(v) if v == "drop" => break,
                Some(mut reply) => {
                    reply["id"] = req["id"].clone();
                    write.write_all(format!("{reply}\n").as_bytes()).await.unwrap();
                }
                None => {}
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    let (client, events) = Mt5Client::connect(format!("ws://{chart_addr}/?token=tok")).await.unwrap();
    std::mem::forget(events);
    (client.with_timeout(Duration::from_millis(500)), seen)
}

fn snapshot() -> Snapshot {
    Snapshot {
        account: Account { login: 1, server: "Test".into(), trade_allowed: true, balance: 10_000.0, equity: 10_000.0, ..Default::default() },
        positions: vec![Position { ticket: 77, symbol: "EURUSD".into(), side: "buy".into(), volume: 0.1, ..Default::default() }],
        orders: vec![Order { ticket: 88, symbol: "EURUSD".into(), kind: "buy_limit".into(), volume: 0.1, price: 1.09, ..Default::default() }],
    }
}

fn spec() -> Spec {
    Spec { symbol: "EURUSD".into(), digits: 5, tick_size: 0.00001, tick_value_profit: 1.0, tick_value_loss: 1.0, volume_min: 0.01, volume_max: 10.0, volume_step: 0.01, bid: 1.1, ask: 1.1001, ..Default::default() }
}

fn with_ctx<R>(f: impl FnOnce(&Context) -> R) -> R {
    let (snapshot, spec, router) = (snapshot(), spec(), Router::default());
    let guards = zentra_trading::guard::GuardSettings::default();
    f(&Context { router: &router, chart_replaying: false, snapshot: Some(&snapshot), spec: Some(&spec), guards: Some(&guards), day_ref: None, news: None, zone: |_| 0 })
}

fn confirmed(gate: &mut Gate, op: Op, at: i64) -> LiveOrder {
    with_ctx(|ctx| {
        assert!(matches!(gate.press(ctx, 1, op.clone(), at, false), Press::Armed));
        match gate.press(ctx, 1, op, at + 1_000, false) {
            Press::Send(Dispatch::Live(order)) => order,
            other => panic!("not sent: {other:?}"),
        }
    })
}

fn limit() -> Op {
    Op::Place { symbol: "EURUSD".into(), kind: OrderType::BuyLimit, volume: 0.1, price: Some(1.095), sl: Some(1.09), tp: Some(1.11) }
}

fn done(req: &Value) -> Option<Value> {
    Some(json!({ "ok": true, "data": { "retcode": 10009, "order": req["ticket"].as_i64().unwrap_or(500), "price": 1.095, "volume": 0.1 } }))
}

#[tokio::test]
async fn every_request_type_reaches_the_terminal_with_its_fields() {
    let (client, seen) = start(done).await;
    let mut gate = Gate::new();
    let ops = [limit(), Op::Close { ticket: 77 }, Op::Cancel { ticket: 88 }];
    for (i, op) in ops.into_iter().enumerate() {
        let order = confirmed(&mut gate, op, (i as i64 + 1) * 10_000);
        let id = order.id();
        let data = client.trade(order).await.unwrap();
        assert!(matches!(gate.result(id, Ok(&data), 1), Some(Outcome::Done { retcode: 10009, .. })));
    }
    // A dragged line: a missing stop is written as 0, which the Expert Advisor reads as "remove".
    let change = Change { ticket: 88, pending: true, price: 1.092, sl: 0.0, tp: 1.12 };
    let Press::Send(Dispatch::Live(order)) = with_ctx(|ctx| gate.drag(ctx, 1, &change, 90_000)) else { panic!("not sent") };
    client.trade(order).await.unwrap();

    let sent: Vec<Value> = seen.lock().unwrap().iter().filter(|r| r.get("op").is_some()).cloned().map(|mut r| {
        r.as_object_mut().unwrap().remove("id");
        r
    }).collect();
    assert_eq!(sent, [
        json!({"op": "order", "symbol": "EURUSD", "type": "buy_limit", "volume": 0.1, "price": 1.095, "sl": 1.09, "tp": 1.11, "comment": "Zentra"}),
        json!({"op": "close", "ticket": 77}),
        json!({"op": "cancel", "ticket": 88}),
        json!({"op": "modify", "ticket": 88, "price": 1.092, "sl": 0.0, "tp": 1.12}),
    ]);
}

#[tokio::test]
async fn the_reads_parse() {
    let (client, _) = start(|req| Some(match req["op"].as_str() {
        Some("snapshot") => json!({"ok": true, "data": {"account": {"login": 1, "server": "Test", "currency": "USD", "balance": 1.0, "equity": 1.0, "tradeAllowed": true}, "positions": [], "orders": [], "spec": {"symbol": "EURUSD", "digits": 5, "bid": 1.1}}}),
        _ => json!({"ok": true, "data": {"total": 0, "deals": []}}),
    })).await;
    let data = client.read(snapshot_request(0, "EURUSD")).await.unwrap();
    let (snapshot, spec) = parse_snapshot(&data).unwrap();
    assert_eq!((snapshot.account.login, spec.unwrap().bid), (1, 1.1));
    let data = client.read(zentra_trading::feed::deals_request(0, 0, 0)).await.unwrap();
    assert_eq!(zentra_trading::feed::DealPages::default().add(&data), Ok(None));
}

#[tokio::test]
async fn a_refusal_shows_the_brokers_reason_and_frees_the_order() {
    let (client, _) = start(|_| Some(json!({"ok": false, "error": "trade-rejected", "message": "Invalid stops (10016)"}))).await;
    let mut gate = Gate::new();
    let order = confirmed(&mut gate, limit(), 10_000);
    let id = order.id();
    let failure = client.trade(order).await.unwrap_err();
    assert_eq!(gate.result(id, Err(&failure), 1), Some(Outcome::Refused("Invalid stops (10016)".into())));
    assert!(!gate.blocked("1@Test", &limit()));
}

#[tokio::test]
async fn a_timeout_is_unknown_sent_once_and_blocks() {
    let (client, seen) = start(|_| None).await;
    let mut gate = Gate::new();
    let order = confirmed(&mut gate, limit(), 10_000);
    let id = order.id();
    let failure = client.trade(order).await.unwrap_err();
    assert_eq!(failure.code, "timeout");
    assert!(matches!(gate.result(id, Err(&failure), 1), Some(Outcome::Unknown(_))));
    assert!(gate.blocked("1@Test", &limit()));
    assert_eq!(seen.lock().unwrap().iter().filter(|r| r["op"] == "order").count(), 1);
}

#[tokio::test]
async fn a_lost_connection_is_unknown_and_blocks() {
    let (client, _) = start(|_| Some(json!("drop"))).await;
    let mut gate = Gate::new();
    let order = confirmed(&mut gate, Op::Close { ticket: 77 }, 10_000);
    let id = order.id();
    let failure = client.trade(order).await.unwrap_err();
    assert!(matches!(gate.result(id, Err(&failure), 1), Some(Outcome::Unknown(_))), "{failure:?}");
    assert!(gate.blocked("1@Test", &Op::Close { ticket: 77 }));
}
