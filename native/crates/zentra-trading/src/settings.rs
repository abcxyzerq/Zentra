//! The trading display settings every tab shares, saved as the desktop app saves them.

use crate::sizing::Mode;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineValues {
    #[default]
    Money,
    R,
    Percent,
}

pub const SOUNDS: [(&str, &str); 9] = [
    ("order-filled", "Order Filled"),
    ("level-up", "Level Up"),
    ("orb", "Orb"),
    ("aura", "Aura"),
    ("punch", "Punch"),
    ("charm", "Charm"),
    ("wobble", "Wobble"),
    ("knockout", "Knockout"),
    ("ka-ching", "Ka-ching"),
];
pub const MAX_SIZES: usize = 8;
pub const CLOSED_TRADE_DAYS: [u32; 4] = [1, 3, 7, 30];

#[derive(Debug, Clone, PartialEq)]
pub struct TradeDisplay {
    pub one_click: bool,
    pub line_values: LineValues,
    pub sound: bool,
    /// 0–100.
    pub volume: f64,
    pub entry_sound: String,
    pub tp_sound: String,
    pub sl_sound: String,
    pub notify: bool,
    pub closed_trades: bool,
    pub closed_trades_days: u32,
    pub telegram: bool,
    pub telegram_token: String,
    /// The one chat that is messaged and may give commands.
    pub telegram_chat: String,
    pub telegram_preset: String,
    /// The sizes offered for a quick choice, per mode in the order of [`Mode::ALL`], smallest first.
    pub sizes: [Vec<f64>; 3],
    /// Keys this version does not know, kept for saving.
    extra: Map<String, Value>,
}

impl Default for TradeDisplay {
    fn default() -> Self {
        Self {
            one_click: true,
            line_values: LineValues::Money,
            sound: true,
            volume: 60.0,
            entry_sound: "order-filled".into(),
            tp_sound: "level-up".into(),
            sl_sound: "knockout".into(),
            notify: true,
            closed_trades: true,
            closed_trades_days: 7,
            telegram: false,
            telegram_token: String::new(),
            telegram_chat: String::new(),
            telegram_preset: String::new(),
            sizes: Mode::ALL.map(|m| m.presets().to_vec()),
            extra: Map::new(),
        }
    }
}

pub fn is_sound(id: &str) -> bool {
    SOUNDS.iter().any(|s| s.0 == id)
}

impl TradeDisplay {
    /// An error means the saved text is damaged: keep a copy before writing over it.
    pub fn load(text: Option<&str>) -> Result<TradeDisplay, String> {
        let mut out = TradeDisplay::default();
        let Some(text) = text else { return Ok(out) };
        let raw: Map<String, Value> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let get = |k: &str| raw.get(k).cloned().unwrap_or(Value::Null);
        for (key, field) in [("oneClick", &mut out.one_click), ("sound", &mut out.sound), ("notify", &mut out.notify), ("closedTrades", &mut out.closed_trades), ("telegram", &mut out.telegram)] {
            *field = get(key).as_bool().unwrap_or(*field);
        }
        out.line_values = match get("lineValues").as_str() {
            Some("r") => LineValues::R,
            Some("percent") => LineValues::Percent,
            _ => LineValues::Money,
        };
        out.volume = get("volume").as_f64().filter(|v| (0.0..=100.0).contains(v)).unwrap_or(out.volume);
        for (key, field) in [("entrySound", &mut out.entry_sound), ("tpSound", &mut out.tp_sound), ("slSound", &mut out.sl_sound)] {
            if let Some(id) = get(key).as_str().filter(|id| is_sound(id)) {
                *field = id.to_string();
            }
        }
        out.closed_trades_days = get("closedTradesDays").as_u64().map(|d| d as u32).filter(|d| CLOSED_TRADE_DAYS.contains(d)).unwrap_or(7);
        for (key, field) in [("telegramToken", &mut out.telegram_token), ("telegramChat", &mut out.telegram_chat), ("telegramPreset", &mut out.telegram_preset)] {
            if let Some(v) = get(key).as_str() {
                *field = v.to_string();
            }
        }
        for m in Mode::ALL {
            let saved: Vec<f64> = raw.get("sizes").and_then(|s| s[m.key()].as_array()).into_iter().flatten().filter_map(Value::as_f64).collect();
            if !saved.is_empty() {
                out.sizes[m as usize].clear();
                saved.into_iter().for_each(|v| _ = out.add_size(m, v));
            }
            if out.sizes[m as usize].is_empty() {
                out.sizes[m as usize] = m.presets().to_vec();
            }
        }
        out.extra = raw;
        Ok(out)
    }

    pub fn save(&self) -> String {
        let mut raw = self.extra.clone();
        let line = match self.line_values {
            LineValues::Money => "money",
            LineValues::R => "r",
            LineValues::Percent => "percent",
        };
        if let Value::Object(known) = json!({
            "oneClick": self.one_click, "lineValues": line, "sound": self.sound, "volume": self.volume,
            "entrySound": self.entry_sound, "tpSound": self.tp_sound, "slSound": self.sl_sound,
            "notify": self.notify, "closedTrades": self.closed_trades, "closedTradesDays": self.closed_trades_days,
            "telegram": self.telegram, "telegramToken": self.telegram_token, "telegramChat": self.telegram_chat,
            "telegramPreset": self.telegram_preset,
            "sizes": Mode::ALL.map(|m| (m.key(), &self.sizes[m as usize])).into_iter().collect::<std::collections::BTreeMap<_, _>>(),
        }) {
            raw.extend(known);
        }
        Value::Object(raw).to_string()
    }

    /// Keeps `value` for a quick choice. `false` when it is no size, or there is no room left.
    pub fn add_size(&mut self, mode: Mode, value: f64) -> bool {
        let list = &mut self.sizes[mode as usize];
        if !value.is_finite() || value <= 0.0 || (mode == Mode::RiskPercent && value > 100.0) {
            return false;
        }
        if list.contains(&value) {
            return true;
        }
        if list.len() >= MAX_SIZES {
            return false;
        }
        list.insert(list.partition_point(|v| *v < value), value);
        true
    }

    /// The last one stays.
    pub fn remove_size(&mut self, mode: Mode, value: f64) {
        let list = &mut self.sizes[mode as usize];
        if list.len() > 1 {
            list.retain(|v| *v != value);
        }
    }

    /// A new token forgets the chat of the old bot.
    pub fn set_token(&mut self, token: &str) {
        self.telegram_token = token.trim().to_string();
        self.telegram_chat.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_sizes_are_kept_sorted_and_survive_a_save() {
        let mut d = TradeDisplay::default();
        assert!(d.add_size(Mode::RiskPercent, 0.75) && d.add_size(Mode::RiskPercent, 0.75));
        assert_eq!(d.sizes[0], [0.5, 0.75, 1.0, 2.0, 3.0]);
        d.remove_size(Mode::RiskPercent, 3.0);
        assert!(!d.add_size(Mode::RiskPercent, 101.0) && !d.add_size(Mode::RiskPercent, 0.0) && !d.add_size(Mode::RiskPercent, f64::NAN));
        let back = TradeDisplay::load(Some(&d.save())).unwrap();
        assert_eq!(back.sizes, d.sizes);
        for v in [0.5, 0.75, 1.0, 2.0] {
            d.remove_size(Mode::RiskPercent, v);
        }
        assert_eq!(d.sizes[0], [2.0], "the last one stays");
        for v in 10..30 {
            d.add_size(Mode::RiskPercent, f64::from(v));
        }
        assert_eq!(d.sizes[0].len(), MAX_SIZES);
        // A damaged list falls back to the first ones.
        assert_eq!(TradeDisplay::load(Some(r#"{"sizes": {"risk-percent": [-1, "x"]}}"#)).unwrap().sizes, TradeDisplay::default().sizes);
    }
}
