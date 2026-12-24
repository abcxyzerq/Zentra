//! Price alerts: each fires once when a tick crosses its price. Only while the app is open.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::paper::round;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    pub symbol: String,
    pub price: f64,
    /// The last price seen on the symbol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Default)]
pub struct Alerts(pub Vec<Alert>);

impl Alerts {
    /// An error means the saved text is damaged: keep a copy before writing over it.
    pub fn load(text: Option<&str>) -> Result<Alerts, String> {
        let Some(text) = text else { return Ok(Alerts::default()) };
        let raw: Vec<Value> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(Alerts(raw.iter().filter_map(|a| Alert::deserialize(a).ok()).collect()))
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    pub fn add(&mut self, symbol: &str, price: f64) -> bool {
        let ok = price.is_finite() && price > 0.0 && !symbol.is_empty();
        if ok {
            self.0.push(Alert { symbol: symbol.to_uppercase(), price, ..Default::default() });
        }
        ok
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.0.len() {
            self.0.remove(index);
        }
    }

    /// A tick of `symbol`; returns the prices it crossed, which are then gone. A replayed bar is
    /// history and changes nothing.
    pub fn tick(&mut self, symbol: &str, close: f64, replaying: bool) -> Vec<f64> {
        let mut fired = Vec::new();
        if replaying {
            return fired;
        }
        let symbol = symbol.to_uppercase();
        self.0.retain_mut(|a| {
            if a.symbol != symbol {
                return true;
            }
            if a.last.is_some_and(|last| (last - a.price) * (close - a.price) <= 0.0) {
                fired.push(a.price);
                return false;
            }
            a.last = Some(close);
            true
        });
        fired
    }
}

/// The chart's price at the symbol's digits, or six significant digits.
pub fn round_price(price: f64, digits: Option<u32>) -> f64 {
    let digits = digits.unwrap_or_else(|| (5 - price.abs().log10().floor() as i32).clamp(0, 12) as u32);
    round(price, digits)
}
