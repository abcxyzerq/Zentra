//! The terminal's account as the Expert Advisor reports it, and the rules for stale quotes.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub use zentra_journal::JournalDeal as Deal;

use crate::paper;

pub const POLL_MS: i64 = 1_000;
/// A spec no reply has refreshed for this long is too old to size or check an order.
pub const STALE_MS: i64 = 5 * POLL_MS;
/// While prices move, they are asked for this often instead.
pub const TICK_POLL_MS: i64 = 100;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub login: i64,
    pub server: String,
    pub currency: String,
    #[serde(default)]
    pub mode: String,
    pub balance: f64,
    pub equity: f64,
    #[serde(default)]
    pub margin: f64,
    #[serde(default)]
    pub free_margin: f64,
    #[serde(default)]
    pub profit: f64,
    #[serde(default)]
    pub leverage: f64,
    /// Missing reads as not allowed.
    #[serde(default)]
    pub trade_allowed: bool,
    #[serde(default)]
    pub trade_blocked: String,
}

impl Account {
    pub fn key(&self) -> String {
        format!("{}@{}", self.login, self.server)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub ticket: i64,
    pub symbol: String,
    #[serde(default)]
    pub digits: u32,
    /// `buy` or `sell`.
    pub side: String,
    pub volume: f64,
    pub price: f64,
    #[serde(default)]
    pub current: f64,
    #[serde(default)]
    pub sl: f64,
    #[serde(default)]
    pub tp: f64,
    #[serde(default)]
    pub profit: f64,
    #[serde(default)]
    pub swap: f64,
    #[serde(default)]
    pub time: i64,
    /// The Expert Advisor's magic number; a strategy's positions carry its own.
    #[serde(default)]
    pub magic: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub ticket: i64,
    pub symbol: String,
    #[serde(default)]
    pub digits: u32,
    /// `buy_limit`, `sell_stop`, `buy_stop_limit`, … as the terminal names it.
    #[serde(rename = "type")]
    pub kind: String,
    pub volume: f64,
    pub price: f64,
    #[serde(default)]
    pub sl: f64,
    #[serde(default)]
    pub tp: f64,
    #[serde(default)]
    pub time: i64,
}

impl Order {
    pub fn side(&self) -> &str {
        if self.kind.starts_with("sell") { "sell" } else { "buy" }
    }
}

/// A symbol's details. A field the terminal leaves out reads 0, which refuses an order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Spec {
    pub symbol: String,
    pub digits: u32,
    pub tick_size: f64,
    pub tick_value_profit: f64,
    pub tick_value_loss: f64,
    pub volume_min: f64,
    pub volume_max: f64,
    pub volume_step: f64,
    pub stops_level: f64,
    pub bid: f64,
    pub ask: f64,
    pub currency_profit: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub account: Account,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
}

impl From<&paper::Snapshot> for Snapshot {
    fn from(s: &paper::Snapshot) -> Self {
        // Both sides serialize to the Expert Advisor's shape.
        serde_json::to_value(s).and_then(serde_json::from_value).unwrap_or_default()
    }
}

/// The `data` of a `snapshot` reply. A malformed position or order fails the whole reply: a list
/// with a hole in it would let the guards pass what they must refuse.
pub fn parse_snapshot(data: &Value) -> Result<(Snapshot, Option<Spec>), String> {
    let snapshot = Snapshot::deserialize(data).map_err(|e| format!("Unreadable snapshot: {e}"))?;
    let spec = data.get("spec").and_then(|s| Spec::deserialize(s).ok());
    Ok((snapshot, spec))
}

pub fn snapshot_request(id: u64, symbol: &str) -> Value {
    if symbol.is_empty() { json!({"op": "snapshot", "id": id}) } else { json!({"op": "snapshot", "id": id, "symbol": symbol}) }
}

pub fn deals_request(id: u64, from: i64, offset: usize) -> Value {
    json!({"op": "deals", "id": id, "from": from, "offset": offset})
}

/// Collects the pages of `deals` replies.
#[derive(Debug, Default)]
pub struct DealPages {
    pub deals: Vec<Deal>,
}

impl DealPages {
    /// Adds a reply's `data`; returns the offset of the next page, or none when all are read.
    pub fn add(&mut self, data: &Value) -> Result<Option<usize>, String> {
        let total = data.get("total").and_then(Value::as_u64).ok_or("Unreadable deals reply.")? as usize;
        let page = data.get("deals").ok_or("Unreadable deals reply.")?;
        let page = Vec::<Deal>::deserialize(page).map_err(|e| format!("Unreadable deals reply: {e}"))?;
        let empty = page.is_empty();
        self.deals.extend(page);
        Ok((!empty && self.deals.len() < total).then_some(self.deals.len()))
    }
}

/// The relay's address with its token. Never log the result.
pub fn relay_url(url: &str, token: Option<&str>) -> String {
    match token {
        Some(t) => format!("{}/?token={t}", url.trim_end_matches('/')),
        None => url.to_string(),
    }
}

/// The terminal's feed. Times are the computer's epoch ms.
#[derive(Debug, Default)]
pub struct Feed {
    pub snapshot: Option<Snapshot>,
    /// By upper-case symbol: the name as asked for, and how many watch it.
    watched: HashMap<String, (String, usize)>,
    specs: HashMap<String, (Spec, i64)>,
    busy: bool,
    again: bool,
}

impl Feed {
    pub fn watch(&mut self, symbol: &str) {
        self.watched.entry(symbol.to_uppercase()).or_insert_with(|| (symbol.to_string(), 0)).1 += 1;
    }

    pub fn unwatch(&mut self, symbol: &str) {
        let key = symbol.to_uppercase();
        if let Some(entry) = self.watched.get_mut(&key) {
            entry.1 -= 1;
            if entry.1 == 0 {
                self.watched.remove(&key);
                self.specs.remove(&key);
            }
        }
    }

    /// The symbols to ask a snapshot for now (`""` for one without a symbol); none while the last
    /// poll is still out or the terminal is gone.
    pub fn poll(&mut self, terminal: bool) -> Vec<String> {
        if !terminal {
            self.specs.clear();
            self.snapshot = None;
            self.busy = false;
            return Vec::new();
        }
        if self.busy {
            self.again = true;
            return Vec::new();
        }
        self.busy = true;
        let names: Vec<String> = self.watched.values().map(|w| w.0.clone()).collect();
        if names.is_empty() { vec![String::new()] } else { names }
    }

    /// All replies of one poll; returns whether another poll was asked for meanwhile.
    pub fn replies(&mut self, replies: &[Result<Value, String>], now: i64) -> bool {
        let mut first = None;
        for data in replies.iter().flatten() {
            let Ok((snapshot, spec)) = parse_snapshot(data) else { continue };
            if let Some(spec) = spec {
                let key = spec.symbol.to_uppercase();
                if self.watched.contains_key(&key) {
                    self.specs.insert(key, (spec, now));
                }
            }
            first.get_or_insert(snapshot);
        }
        if first.is_some() {
            self.snapshot = first;
        }
        self.busy = false;
        std::mem::take(&mut self.again)
    }

    /// The latest spec of a watched symbol; none once the terminal stops refreshing it.
    pub fn spec_of(&self, symbol: &str, now: i64) -> Option<&Spec> {
        self.specs.get(&symbol.to_uppercase()).filter(|(_, at)| now - at < STALE_MS).map(|(s, _)| s)
    }
}

/// The spread a chart draws: ask − bid at the symbol's digits, none without a quote.
pub fn live_spread(spec: Option<&Spec>) -> Option<f64> {
    let s = spec.filter(|s| s.bid > 0.0 && s.ask >= s.bid)?;
    Some(paper::round(s.ask - s.bid, s.digits))
}
