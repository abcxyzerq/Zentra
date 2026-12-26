//! Typing on a chart: a letter or `0` opens the symbol search with it, a digit 1 to 9 the
//! timeframe entry. Also what the two dialogs do with their keys.
use iced::Task;
use iced::widget::operation;
use iced::widget::scrollable::AbsoluteOffset;

use zentra_drawings::Key;

use super::dialogs::Dialog;
use super::i18n::msg;
use super::{App, DEMO_SYMBOLS, Message, reference};

/// The height of a row of the symbol search, and of its list.
pub const ROW: f32 = 46.0;
pub const LIST: f32 = 368.0;
/// Rows drawn past the ones scrolled to.
const PAGE: usize = 100;
/// The dialogs' search field, and the timeframe entry's.
pub const SEARCH: &str = "dialog-search";
pub const ENTRY: &str = "timeframe-entry";
pub const LIST_ID: &str = "symbol-list";

/// A dialog over the charts that a side panel stays open under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Symbols,
    Indicators,
}

#[derive(Debug, Default)]
pub struct Typing {
    pub picker: Option<Picker>,
    /// What the timeframe entry holds while it is open.
    pub timeframe: Option<String>,
    /// The row of the symbol search that Enter picks.
    pub row: usize,
    /// How far its list is scrolled.
    pub scroll: f32,
}

#[derive(Debug, Clone)]
pub enum TypingMsg {
    Toggle(Picker),
    Pick,
    Scrolled(f32),
    Timeframe(String),
    Apply,
    Close,
    /// Escape went to a field.
    Escape,
}

/// The one character a chord types, if it types one.
fn typed(chord: &str) -> Option<&str> {
    let text = chord.strip_prefix("shift+").unwrap_or(chord);
    (text.chars().count() == 1).then_some(text)
}

pub fn is_typed(chord: &str) -> bool {
    typed(chord).is_some()
}

/// A typed timeframe: the value charts keep and its length in words. A count with an optional
/// unit; a bare number is minutes and a bare unit one of it.
pub fn parse_timeframe(raw: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    let digits = raw.bytes().take_while(u8::is_ascii_digit).count();
    let (count, unit) = (&raw[..digits], raw[digits..].trim_start().to_ascii_uppercase());
    let (minutes, one, many): (u64, _, _) = match unit.as_str() {
        "" if digits > 0 => (1, msg("tf.minute", "{} minute"), msg("tf.minutes", "{} minutes")),
        "S" => (0, msg("tf.second", "{} second"), msg("tf.seconds", "{} seconds")),
        "H" => (60, msg("tf.hour", "{} hour"), msg("tf.hours", "{} hours")),
        "D" => (1440, msg("tf.day", "{} day"), msg("tf.days", "{} days")),
        "W" => (10_080, msg("tf.week", "{} week"), msg("tf.weeks", "{} weeks")),
        "M" => (43_200, msg("tf.month", "{} month"), msg("tf.months", "{} months")),
        "Y" => (525_600, msg("tf.year", "{} year"), msg("tf.years", "{} years")),
        _ => return None,
    };
    let count: u64 = if digits == 0 { 1 } else { count.parse().ok()? };
    let total = count.checked_mul(minutes.max(1)).filter(|n| (1..=u64::from(u32::MAX)).contains(n))?;
    let value = match total {
        n if minutes == 0 => format!("{n}S"),
        1440 => "D".into(),
        10_080 => "W".into(),
        43_200 => "M".into(),
        n => n.to_string(),
    };
    Some((value, if count == 1 { one } else { many }.replace("{}", &count.to_string())))
}

/// The tab of the symbol search a kind the terminal names belongs to; futures are under Crypto too.
fn in_tab(kind: &str, tab: usize) -> bool {
    match tab {
        1 => kind == "stock",
        2 => kind == "etf",
        3 => matches!(kind, "crypto" | "futures"),
        4 => matches!(kind, "futures" | "root"),
        5 => kind == "forex",
        6 => kind == "commodity",
        _ => true,
    }
}

/// How well a symbol answers a query in capitals: 0 best, `None` not at all.
fn rank(ticker: &str, description: &str, query: &str) -> Option<u8> {
    let ticker = ticker.to_uppercase();
    if ticker.starts_with(query) {
        Some(0)
    } else if ticker.contains(query) {
        Some(1)
    } else {
        description.to_uppercase().contains(query).then_some(2)
    }
}

impl App {
    /// `(ticker, description, kind)` of every symbol there is.
    fn all_symbols(&self) -> Vec<(String, String, String)> {
        if self.feed_connected && !self.feed_symbols.is_empty() {
            return self.feed_symbols.iter().map(|s| (s.name.clone(), s.description.clone().unwrap_or_default(), s.kind.clone().unwrap_or_default())).collect();
        }
        if reference::is_custom() {
            let text = |s: &serde_json::Value, key: &str| s[key].as_str().unwrap_or_default().to_string();
            return reference::fixture()["symbols"].as_array().into_iter().flatten().map(|s| (text(s, "ticker"), text(s, "description"), text(s, "type"))).collect();
        }
        let kind = |t: &str| match t {
            "XAUUSD" => "commodity",
            "BTCUSD" => "crypto",
            _ => "forex",
        };
        DEMO_SYMBOLS.iter().map(|s| (s.ticker.to_string(), s.description.to_string(), kind(s.ticker).to_string())).collect()
    }

    /// The rows of the symbol search: starred symbols first, in the order they were starred.
    pub fn symbol_rows(&self) -> Vec<(String, String)> {
        let query = self.symbol_search.trim().to_uppercase();
        let starred = self.favorite_symbols();
        let mut rows: Vec<_> = self
            .all_symbols()
            .into_iter()
            .filter(|(_, _, kind)| in_tab(&kind.to_lowercase(), self.symbol_tab))
            .filter_map(|(ticker, about, kind)| {
                let rank = rank(&ticker, &about, &query)?;
                let star = starred.iter().position(|s| *s == ticker).unwrap_or(usize::MAX);
                Some((star, rank, ticker, if about.is_empty() { kind } else { about }))
            })
            .collect();
        rows.sort_by_key(|r| (r.0, r.1));
        rows.truncate((self.typing.scroll / ROW) as usize + PAGE);
        rows.into_iter().map(|r| (r.2, r.3)).collect()
    }

    /// The search is on another query or tab: it starts at its first row again.
    pub(super) fn restart_symbols(&mut self) -> Task<Message> {
        self.typing.row = 0;
        self.typing.scroll = 0.0;
        operation::scroll_to(LIST_ID, AbsoluteOffset { x: 0.0, y: 0.0 })
    }

    pub(super) fn update_typing(&mut self, message: TypingMsg) -> Task<Message> {
        match message {
            TypingMsg::Toggle(picker) => {
                self.menu = None;
                self.dialog_offset = iced::Vector::new(0.0, 0.0);
                self.indicator_search.clear();
                self.symbol_search.clear();
                self.typing.timeframe = None;
                self.typing.picker = (self.typing.picker != Some(picker)).then_some(picker);
                if self.typing.picker.is_some() {
                    return Task::batch([self.restart_symbols(), operation::focus(SEARCH)]);
                }
            }
            TypingMsg::Pick => {
                if let Some((ticker, _)) = self.symbol_rows().into_iter().nth(self.typing.row) {
                    return self.handle(Message::PickSymbol(ticker));
                }
            }
            TypingMsg::Scrolled(y) => self.typing.scroll = y,
            TypingMsg::Timeframe(text) => self.typing.timeframe = Some(text.to_uppercase()),
            TypingMsg::Apply => {
                if let Some((timeframe, _)) = self.typing.timeframe.as_deref().and_then(parse_timeframe) {
                    self.typing.timeframe = None;
                    return self.handle(Message::SelectTimeframe(timeframe));
                }
            }
            TypingMsg::Close => self.typing.timeframe = None,
            TypingMsg::Escape if matches!(self.dialog, Some(Dialog::Layouts(_))) => {
                if let Some(message) = self.dismiss_dialog() {
                    return self.handle(message);
                }
            }
            TypingMsg::Escape if self.typing.timeframe.is_some() || self.typing.picker.is_some() || self.template_name.is_some() || self.trading.size_edit.is_some() => {
                self.dismiss_top();
            }
            TypingMsg::Escape => {}
        }
        Task::none()
    }

    /// A key while one of the dialogs is open; `None` when none is. A key typed before the
    /// field has the keyboard still lands in it.
    pub(super) fn key_in_dialog(&mut self, chord: Option<&str>, key: Option<Key>) -> Option<Task<Message>> {
        let text = chord.and_then(typed);
        if let Some(entry) = &self.typing.timeframe {
            let Some(text) = text else { return Some(Task::none()) };
            let longer = format!("{entry}{text}");
            return Some(Task::batch([self.update_typing(TypingMsg::Timeframe(longer)), operation::focus(ENTRY)]));
        }
        match self.typing.picker? {
            Picker::Indicators => Some(Task::none()),
            Picker::Symbols => {
                if let Some(Key::Arrow(_, by @ (-1 | 1))) = key {
                    let last = self.symbol_rows().len().saturating_sub(1);
                    // The step is up the screen for a drawing, down a list.
                    self.typing.row = if by < 0 { (self.typing.row + 1).min(last) } else { self.typing.row.saturating_sub(1) };
                    let top = self.typing.row as f32 * ROW;
                    let y = self.typing.scroll.clamp((top + ROW - LIST).max(0.0), top);
                    self.typing.scroll = y;
                    return Some(operation::scroll_to(LIST_ID, AbsoluteOffset { x: 0.0, y }));
                }
                let Some(text) = text else { return Some(Task::none()) };
                self.symbol_search = format!("{}{text}", self.symbol_search).to_uppercase();
                Some(Task::batch([self.restart_symbols(), operation::focus(SEARCH)]))
            }
        }
    }

    /// Bare typing on a chart.
    pub(super) fn type_on_chart(&mut self, chord: &str) -> Task<Message> {
        let Some(text) = typed(chord) else { return Task::none() };
        if text == "0" || text.chars().all(char::is_alphabetic) {
            let open = self.update_typing(TypingMsg::Toggle(Picker::Symbols));
            self.symbol_search = text.to_uppercase();
            return open;
        }
        if text.bytes().all(|b| b.is_ascii_digit()) {
            self.menu = None;
            self.dialog_offset = iced::Vector::new(0.0, 0.0);
            self.typing.timeframe = Some(text.into());
            return operation::focus(ENTRY);
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_timeframe_reads_as_a_value_and_words() {
        let read = |s: &str| parse_timeframe(s).map(|t| t.0);
        assert_eq!(["15", "4H", "D", "3M", "90", "1d", "15s"].map(|s| read(s).unwrap()), ["15", "240", "D", "129600", "90", "D", "15S"]);
        assert_eq!(["", "0", "X", "4HH", "-5", "99999999999999999999"].map(read), [const { None }; 6]);
        assert_eq!(parse_timeframe("90").unwrap().1, "90 minutes");
        assert_eq!(parse_timeframe("h").unwrap().1, "1 hour");
    }

    fn press(app: &mut App, chord: &str) {
        let window = iced::window::Id::unique();
        drop(app.update(Message::KeyPress { window, chord: Some(chord.into()), key: None }));
    }

    #[test]
    fn letters_open_the_search_and_digits_the_timeframe_entry() {
        let mut app = App::new_for_test();
        app.right_panel = super::super::RightPanel::Objects;
        press(&mut app, "x");
        press(&mut app, "shift+a");
        assert_eq!((app.typing.picker, app.symbol_search.as_str()), (Some(Picker::Symbols), "XA"));
        assert_eq!(app.symbol_rows()[0].0, "XAUUSD");
        drop(app.update(Message::Typing(TypingMsg::Pick)));
        assert_eq!((app.typing.picker, app.engine.symbol.ticker.as_str()), (None, "XAUUSD"));
        assert_eq!(app.right_panel, super::super::RightPanel::Objects, "the side panel stays");

        press(&mut app, "9");
        press(&mut app, "0");
        assert_eq!(app.typing.timeframe.as_deref(), Some("90"));
        drop(app.update(Message::Typing(TypingMsg::Apply)));
        assert_eq!((app.typing.timeframe.as_deref(), app.engine.timeframe.as_str()), (None, "90"));
    }

    #[test]
    fn a_symbol_is_found_by_ticker_then_by_name() {
        let ranks = [("XAUUSD", "Gold"), ("NAS100", "US Tech 100 Index"), ("SP500", "")].map(|(t, d)| rank(t, d, "X"));
        assert_eq!(ranks, [Some(0), Some(2), None]);
        assert_eq!(rank("EURUSD", "", "USD"), Some(1));
    }
}
