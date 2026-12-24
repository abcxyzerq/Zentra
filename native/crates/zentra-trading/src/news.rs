//! The week's high-impact news, for the news guard. The app fetches the calendar.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zentra_journal::time::parse_iso;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewsEvent {
    /// Epoch ms.
    pub time: i64,
    /// Such as `USD`; `ALL` moves every market.
    pub currency: String,
    pub title: String,
}

pub const REFRESH_MS: i64 = 3_600_000;
pub const RETRY_MS: i64 = 300_000;
/// A calendar older than this cannot vouch for the next minutes, so the guard cannot hold.
pub const MAX_AGE_MS: i64 = 24 * 3_600_000;
const CURRENCIES: [&str; 9] = ["USD", "EUR", "GBP", "JPY", "AUD", "NZD", "CAD", "CHF", "CNY"];

/// The high-impact events of the feed's JSON; a malformed entry is skipped.
pub fn parse_calendar(json: &Value) -> Vec<NewsEvent> {
    let text = |e: &Value, key: &str| e.get(key).and_then(Value::as_str).map(str::to_string);
    json.as_array()
        .into_iter()
        .flatten()
        .filter(|e| e.get("impact").and_then(Value::as_str) == Some("High"))
        .filter_map(|e| Some(NewsEvent { time: parse_iso(&text(e, "date")?)?, currency: text(e, "country")?.to_uppercase(), title: text(e, "title").unwrap_or_default() }))
        .collect()
}

/// The currencies whose news moves `symbol`: those in its name, plus its profit currency.
pub fn symbol_currencies(symbol: &str, currency_profit: &str) -> Vec<String> {
    let name = symbol.to_uppercase();
    let mut found: Vec<String> = CURRENCIES.iter().filter(|c| name.contains(**c)).map(|c| c.to_string()).collect();
    let profit = currency_profit.to_uppercase();
    if !profit.is_empty() && !found.contains(&profit) {
        found.push(profit);
    }
    found
}

pub fn news_near<'a>(events: &'a [NewsEvent], currencies: &[String], now: i64, minutes: f64) -> Option<&'a NewsEvent> {
    let span = (minutes * 60_000.0) as i64;
    events.iter().find(|e| (e.time - now).abs() <= span && (e.currency == "ALL" || currencies.contains(&e.currency)))
}

#[derive(Debug, Clone, Default)]
pub struct Calendar {
    pub events: Vec<NewsEvent>,
    /// When the events were fetched; 0 never.
    pub at: i64,
    /// Why the last load failed, or empty.
    pub error: String,
}

impl Calendar {
    pub fn from_cache(text: Option<&str>) -> Calendar {
        let raw: Value = text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        let events = raw["events"].as_array().into_iter().flatten().filter_map(|e| NewsEvent::deserialize(e).ok()).collect();
        Calendar { events, at: raw["at"].as_i64().unwrap_or(0), error: String::new() }
    }

    /// Takes the fetched text; returns the cache text to keep, or the reason it was refused.
    pub fn loaded(&mut self, body: Result<&str, &str>, now: i64) -> Result<String, String> {
        let parsed = body.map_err(str::to_string).and_then(|t| {
            let json: Value = serde_json::from_str(t).map_err(|e| e.to_string())?;
            if json.is_array() { Ok(json) } else { Err("unexpected reply".to_string()) }
        });
        match parsed {
            Ok(json) => {
                self.events = parse_calendar(&json);
                self.at = now;
                self.error.clear();
                Ok(json!({"at": now, "events": self.events}).to_string())
            }
            Err(e) => {
                self.error = e.clone();
                Err(e)
            }
        }
    }

    /// How long after `now` to fetch again; 0 for at once.
    pub fn next_fetch_ms(&self, now: i64) -> i64 {
        if !self.error.is_empty() { RETRY_MS } else { (self.at + REFRESH_MS - now).clamp(0, REFRESH_MS) }
    }

    /// The events the guard may rely on, or none when it cannot be evaluated.
    pub fn usable(&self, now: i64) -> Option<&[NewsEvent]> {
        (self.at > 0 && now - self.at < MAX_AGE_MS).then_some(&self.events[..])
    }
}
