//! The terminal of `--demo-trade`: a paper account behind the same requests and replies as the
//! Expert Advisor. No socket; it cannot reach a real terminal.

use serde_json::{Value, json};
use zentra_trading::paper::{OrderRequest, PaperAccount, PaperOptions, PaperSpec};
use zentra_trading::route::Failure;

use crate::demo_data::{find_demo_spec, generate_demo_bars};

/// How the next orders end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FakeFail {
    /// The broker says no.
    Refuse,
    /// No answer: the result is unknown.
    Timeout,
}

pub struct Fake {
    account: PaperAccount,
    deals: Vec<Value>,
    pub fail: Option<FakeFail>,
    /// Answers reads with the reference pictures' account.
    pub fixed: bool,
    /// The orders it was asked to carry out.
    pub received: Vec<Value>,
}

impl Fake {
    pub fn new(fail: Option<FakeFail>) -> Fake {
        let account = PaperAccount::new(PaperOptions { balance: 10_000.0, prop: false, ..Default::default() });
        Fake { account, deals: Vec::new(), fail, fixed: false, received: Vec::new() }
    }

    /// The symbol's details and newest price, loaded the first time it is asked for.
    fn market(&mut self, symbol: &str) -> Option<&'static str> {
        let demo = find_demo_spec(symbol)?;
        if self.account.quote(demo.ticker).is_none() {
            let tick = 10f64.powi(-(demo.digits as i32));
            self.account.set_spec(PaperSpec {
                symbol: demo.ticker.into(),
                digits: demo.digits,
                tick_size: tick,
                tick_value_profit: 1.0,
                tick_value_loss: 1.0,
                volume_min: 0.01,
                volume_max: 100.0,
                volume_step: 0.01,
                currency_profit: "USD".into(),
                spread: tick * 10.0,
            });
            if let Some(bar) = generate_demo_bars(demo.ticker, "60", 300).last() {
                self.price(demo.ticker, bar.time_ms, bar.close);
            }
        }
        Some(demo.ticker)
    }

    /// Moves the market: the demo's timeframes are separate walks, so the price follows the
    /// chart on screen.
    pub fn price(&mut self, symbol: &str, time_ms: i64, close: f64) {
        self.account.bar(symbol, &zentra_core::Ohlcv { time_ms, open: close, high: close, low: close, close, volume: 0.0 });
    }

    /// The `data` of a `snapshot` or `deals` reply.
    pub fn watch(&mut self, symbol: &str, time_ms: i64, close: f64) {
        if self.market(symbol).is_some() && self.account.quote(symbol).is_none_or(|q| (q.bid - close).abs() > f64::EPSILON) {
            self.price(symbol, time_ms, close);
        }
    }

    pub fn read(&mut self, request: &Value) -> Result<Value, String> {
        if self.fixed {
            return Ok(crate::state::reference::read(request));
        }
        if request["op"] == "deals" {
            let offset = request["offset"].as_u64().unwrap_or(0) as usize;
            let rest: Vec<&Value> = self.deals.iter().skip(offset).collect();
            return Ok(json!({ "total": self.deals.len(), "deals": rest }));
        }
        let symbol = request["symbol"].as_str().and_then(|s| self.market(s));
        let spec = symbol.and_then(|s| {
            let demo = find_demo_spec(s)?;
            let q = self.account.quote(s)?;
            let tick = 10f64.powi(-(demo.digits as i32));
            Some(json!({ "symbol": s, "digits": demo.digits, "tickSize": tick, "tickValueProfit": 1.0, "tickValueLoss": 1.0,
                "volumeMin": 0.01, "volumeMax": 100.0, "volumeStep": 0.01, "stopsLevel": 0, "bid": q.bid, "ask": q.ask, "currencyProfit": "USD" }))
        });
        let mut data = serde_json::to_value(self.account.snapshot()).map_err(|e| e.to_string())?;
        data["account"]["login"] = json!(7);
        data["account"]["server"] = json!("Zentra-Fake");
        if let Some(spec) = spec {
            data["spec"] = spec;
        }
        Ok(data)
    }

    #[allow(clippy::too_many_arguments)]
    fn deal(&mut self, position: i64, kind: &str, entry: &str, symbol: &str, volume: f64, price: f64, profit: f64) {
        let ticket = self.deals.len() as i64 + 1;
        // The demo bars end at a fixed time; the deals belong on the last of them.
        let time = generate_demo_bars(symbol, "60", 300).last().map_or(0, |b| b.time_ms) - if entry == "in" { 36_000_000 } else { 0 };
        self.deals.push(json!({ "ticket": ticket, "position": position, "time": time, "type": kind, "entry": entry, "symbol": symbol,
            "volume": volume, "price": price, "profit": profit }));
    }

    /// Carries out an order request as the Expert Advisor would.
    pub fn trade(&mut self, request: Value) -> Result<Value, Failure> {
        let fail = |code: &str, message: String| Failure { code: code.into(), message };
        self.received.push(request.clone());
        match self.fail {
            Some(FakeFail::Refuse) => return Err(fail("trade-rejected", "Invalid stops (10016)".into())),
            Some(FakeFail::Timeout) => return Err(fail("timeout", "No answer from MetaTrader 5.".into())),
            None => {}
        }
        let number = |key: &str| request[key].as_f64().unwrap_or(0.0);
        let ticket = request["ticket"].as_i64().unwrap_or(0);
        let result = match request["op"].as_str() {
            Some("order") => {
                let mut order: OrderRequest = serde_json::from_value(request.clone()).map_err(|e| fail("invalid-type", e.to_string()))?;
                order.symbol = self.market(&order.symbol).ok_or_else(|| fail("unknown-symbol", order.symbol.clone()))?.into();
                let out = self.account.place(&order);
                if let Ok(done) = &out
                    && self.account.positions.iter().any(|p| p.ticket == done.order)
                {
                    let side = if order.kind.side() == zentra_trading::paper::Side::Buy { "buy" } else { "sell" };
                    self.deal(done.order, side, "in", &order.symbol, done.volume, done.price, 0.0);
                }
                out
            }
            Some("close") => {
                let held = self.account.positions.iter().find(|p| p.ticket == ticket).cloned();
                let out = self.account.close_position(ticket);
                if let (Ok(done), Some(p)) = (&out, held) {
                    let side = if p.side == zentra_trading::paper::Side::Buy { "sell" } else { "buy" };
                    self.deal(ticket, side, "out", &p.symbol, p.volume, done.price, p.profit);
                }
                out
            }
            Some("cancel") => self.account.cancel_order(ticket),
            Some("modify") => {
                let pending = self.account.orders.iter().find(|o| o.ticket == ticket).map(|o| o.price);
                match pending {
                    Some(old) => self.account.modify_order(ticket, request["price"].as_f64().unwrap_or(old), number("sl"), number("tp")),
                    None => self.account.modify_position(ticket, number("sl"), number("tp")),
                }
            }
            _ => return Err(fail("unknown-op", "Unknown operation".into())),
        };
        let done = result.map_err(|why| fail("trade-rejected", why))?;
        serde_json::to_value(done).map_err(|e| fail("trade-rejected", e.to_string()))
    }
}
