//! The state of Settings, which hold for every tab and window. Every change applies at once; "Reset defaults"
//! is the only way back.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use zentra_trading::settings::TradeDisplay;
use zentra_workspace::shortcuts::{COMMANDS, Shortcuts};

use super::App;
use super::dialogs::Dialog;
use super::i18n::msg;
use super::trade_app::{DisplayKey, TradeMsg};

/// Bars asked of the terminal for a chart, and the choices.
pub const BARS: [u64; 10] = [500, 1000, 2000, 5000, 10_000, 20_000, 50_000, 60_000, 80_000, 100_000];
/// Asked for until a count is chosen; Settings shows 1000 then, as the original does.
pub const DEFAULT_BARS: usize = 500;
pub const DEFAULT_MARGIN: i64 = 10;

/// The number fields: range of each.
fn range(key: &str) -> (i64, i64) {
    match key {
        "crosshairWidth" => (1, 4),
        "textSize" => (8, 24),
        "indicatorTextSize" => (50, 200),
        "candleSpacing" => (0, 10),
        "marginTop" | "marginBottom" => (0, 45),
        _ => (0, 500),
    }
}

#[derive(Debug, Default)]
pub struct Prefs {
    pub tab: usize,
    /// The select or colour swatch whose popover is open.
    pub open: Option<&'static str>,
    /// The command that takes the next keys.
    pub capture: Option<&'static str>,
    /// What is typed in the number and hex fields, valid or not.
    pub(crate) typed: BTreeMap<&'static str, String>,
}

#[derive(Debug, Clone)]
pub enum PrefMsg {
    Tab(usize),
    Open(&'static str),
    Close,
    Set(&'static str, Value),
    /// A value picked from a select, which then closes.
    Choose(&'static str, Value),
    Display(DisplayKey, Value),
    Typed(&'static str, String),
    Capture(&'static str),
    ResetKey(&'static str),
    Reset,
    /// Shows this many days of closed trades; 0 is off.
    Closed(u64),
}

impl App {
    fn prefs(&mut self) -> Option<&mut Prefs> {
        match &mut self.dialog {
            Some(Dialog::Prefs(p)) => Some(p),
            _ => None,
        }
    }

    pub(crate) fn chart_config(&self) -> Value {
        self.workspace().active().rest.get("rendererConfig").cloned().unwrap_or_default()
    }

    pub fn bars_to_fetch(&self) -> usize {
        self.chosen_bars().map_or(DEFAULT_BARS, |n| n as usize)
    }

    pub fn chosen_bars(&self) -> Option<u64> {
        self.doc.rest.get("barsToFetch").and_then(Value::as_u64).filter(|n| BARS.contains(n))
    }

    fn close_popover(&mut self) {
        if let Some(p) = self.prefs() {
            p.open = None;
            p.typed.remove("hex");
        }
    }

    pub(super) fn update_prefs(&mut self, m: PrefMsg) {
        if self.prefs().is_none() {
            return;
        }
        match m {
            PrefMsg::Tab(tab) => {
                if let Some(p) = self.prefs() {
                    *p = Prefs { tab, ..Prefs::default() };
                }
            }
            PrefMsg::Open(key) => {
                if let Some(p) = self.prefs() {
                    p.open = (p.open != Some(key)).then_some(key);
                    p.typed.remove("hex");
                }
            }
            PrefMsg::Close => self.close_popover(),
            PrefMsg::Set(key, value) => self.set_pref(key, value),
            PrefMsg::Choose(key, value) => {
                self.set_pref(key, value);
                self.close_popover();
            }
            PrefMsg::Display(key, value) => {
                self.update_trade(TradeMsg::Display(key, value));
                self.close_popover();
            }
            PrefMsg::Typed(key, typed) => {
                let value = if key == "hex" {
                    let t = typed.trim();
                    let valid = t.strip_prefix('#').is_some_and(|h| (h.len() == 6 || h.len() == 8) && h.bytes().all(|b| b.is_ascii_hexdigit()));
                    valid.then(|| json!(t.to_lowercase()))
                } else {
                    let (min, max) = range(key);
                    typed.trim().parse::<i64>().ok().map(|v| json!(v.clamp(min, max)))
                };
                let target = if key == "hex" { self.prefs().and_then(|p| p.open) } else { Some(key) };
                if let Some(p) = self.prefs() {
                    p.typed.insert(key, typed);
                }
                if let (Some(value), Some(target)) = (value, target) {
                    self.set_pref(target, value);
                }
            }
            PrefMsg::Capture(id) => {
                if let Some(p) = self.prefs() {
                    p.capture = Some(id);
                }
            }
            PrefMsg::ResetKey(id) => {
                self.shortcuts.set(id, None);
                self.save_shortcuts();
            }
            PrefMsg::Reset => self.reset_prefs(),
            PrefMsg::Closed(days) => {
                if days > 0 {
                    self.update_trade(TradeMsg::Display(DisplayKey::ClosedDays, json!(days)));
                }
                self.update_trade(TradeMsg::Display(DisplayKey::ClosedTrades, json!(days > 0)));
                self.close_popover();
            }
        }
    }

    fn set_pref(&mut self, key: &'static str, value: Value) {
        // The second swatch of a shared colour carries a space, to have its own popover.
        let key = key.trim_end();
        if let Some(part) = key.strip_prefix("candles.") {
            let mut candles = self.chart_config()["candles"].clone();
            if !candles.is_object() {
                candles = json!({});
            }
            candles[part] = value;
            self.set_config("candles", candles);
            self.share();
        } else if let Some(part) = key.strip_prefix("statusline.") {
            let mut parts = self.workspace().active().rest.get("statuslineParts").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
            parts[part] = value;
            self.apply_changes(None, BTreeMap::from([("statuslineParts".to_string(), parts)]));
        } else if key == "favoritesMode" {
            self.doc.rest.insert(key.into(), value);
        } else if key == "barsToFetch" {
            self.doc.rest.insert(key.into(), value);
            // Every chart asks for its market again, with the new count.
            if self.feed_connected {
                for cell in self.cells.values_mut() {
                    cell.want = Default::default();
                }
            }
        } else {
            self.apply_changes(None, BTreeMap::from([(key.to_string(), value)]));
        }
    }

    /// The keys pressed while a shortcut waits for them. `true` when they were taken.
    pub(super) fn capture_shortcut(&mut self, chord: Option<&str>, escape: bool) -> bool {
        let Some(prefs) = self.prefs() else { return false };
        let Some(id) = prefs.capture else { return false };
        if escape {
            prefs.capture = None;
        } else if let Some(chord) = chord {
            prefs.capture = None;
            let taken: Vec<&str> = COMMANDS
                .iter()
                .filter(|c| c.id != id && self.shortcuts.keys(c.id).iter().any(|k| k == chord))
                .map(|c| command_label(c.id, c.label))
                .collect();
            self.shortcuts.set(id, Some(chord));
            self.save_shortcuts();
            self.notice = (!taken.is_empty())
                .then(|| format!("{} {}", msg("settings.shortcut.taken", "Taken from:"), taken.join(", ")));
        }
        true
    }

    fn save_shortcuts(&mut self) {
        let saved = serde_json::from_str(&self.shortcuts.to_json()).unwrap_or_default();
        self.doc.rest.insert("shortcuts".into(), saved);
    }

    fn reset_prefs(&mut self) {
        self.reset_chart();
        self.apply_changes(None, BTreeMap::from([("theme".to_string(), json!("quiet-dark")), ("timezone".to_string(), json!("Etc/UTC"))]));
        // The bot's token and chat are the user's data, not a look.
        let mut display = TradeDisplay::default();
        display.telegram_token.clone_from(&self.trading.display.telegram_token);
        display.telegram_chat.clone_from(&self.trading.display.telegram_chat);
        self.trading.display = display;
        self.save_display();
        self.shortcuts = Shortcuts::default();
        self.save_shortcuts();
        for key in ["favoritesMode", "favoritesBar", "barsToFetch"] {
            self.doc.rest.remove(key);
        }
        if let Some(p) = self.prefs() {
            p.typed.clear();
        }
    }
}

pub fn command_label(id: &str, english: &'static str) -> &'static str {
    super::i18n::translated(&format!("command.{id}")).unwrap_or(english)
}
