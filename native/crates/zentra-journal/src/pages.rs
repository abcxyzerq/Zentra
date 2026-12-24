//! What the journal's pages compute before they draw: activity, calendar, day bars, group bars,
//! the trades filter.

use crate::format::{plural, signed};
use crate::model::{daily_summary, BreakdownRow, DaySummary, Direction, JournalData, JournalTrade};
use crate::time::{self, Zone};

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityCell {
    pub day: String,
    pub col: usize,
    /// 0 = Monday … 6 = Sunday.
    pub row: usize,
    pub trades: u32,
    pub net: f64,
    /// 0..=4
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActivityMonth {
    pub label: &'static str,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    pub weeks: usize,
    pub cells: Vec<ActivityCell>,
    pub months: Vec<ActivityMonth>,
    pub active_days: u32,
    pub streak: u32,
    pub best_streak: u32,
}

impl Activity {
    /// The card's summary line.
    pub fn summary(&self, end_is_today: bool) -> String {
        let window = if end_is_today { "in the last year" } else { "in the last year of range" };
        let days = if self.active_days == 1 { "day" } else { "days" };
        format!("{} active {days} {window} · streak {} · best {}", self.active_days, self.streak, self.best_streak)
    }
}

/// A Monday-first calendar of `weeks` weeks (53 for a year) ending on the day of `end`.
pub fn build_activity(trades: &[JournalTrade], end: i64, weeks: usize, zone: Zone) -> Activity {
    let weeks = weeks.max(1);
    let end_day = time::local_day(end, zone);
    let start = end_day - time::weekday(end_day) - (weeks as i64 - 1) * 7;
    let by_day: std::collections::HashMap<String, DaySummary> = daily_summary(trades, zone).into_iter().collect();
    let mut cells = Vec::new();
    let mut months = Vec::new();
    let (mut last_month, mut last_col) = (0, -99i64);
    let (mut max, mut active_days, mut run, mut best_streak) = (0, 0, 0, 0);
    for (i, day) in (start..=end_day).enumerate() {
        let (col, row) = (i / 7, i % 7);
        let key = time::date_key(day);
        let (count, net) = by_day.get(&key).map_or((0, 0.0), |s| (s.trades, s.net));
        if count > 0 {
            active_days += 1;
            run += 1;
            best_streak = best_streak.max(run);
            max = max.max(count);
        } else {
            run = 0;
        }
        let (_, month, date) = time::civil_from_days(day);
        if month != last_month && (row == 0 || date == 1) && col as i64 - last_col >= 3 {
            let label = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(month - 1) as usize];
            months.push(ActivityMonth { label, col });
            last_month = month;
            last_col = col as i64;
        }
        cells.push(ActivityCell { day: key, col, row, trades: count, net, level: 0 });
    }
    for c in &mut cells {
        c.level = match c.trades {
            0 => 0,
            n if max <= 4 => n.min(4) as u8,
            n => (f64::from(n) / f64::from(max) * 4.0).ceil().clamp(1.0, 4.0) as u8,
        };
    }
    Activity { weeks, cells, months, active_days, streak: run, best_streak }
}

/// The month `by` months from `YYYY-MM`.
pub fn shift_month(month: &str, by: i64) -> Option<String> {
    let (y, m) = month.split_once('-')?;
    let total = y.parse::<i64>().ok()? * 12 + m.parse::<i64>().ok()? - 1 + by;
    Some(format!("{}-{:02}", total.div_euclid(12), total.rem_euclid(12) + 1))
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthDay {
    pub value: Option<String>,
    pub detail: String,
    /// The day's net; its sign is the tone.
    pub net: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Week {
    pub monday: String,
    pub net: f64,
    pub days: u32,
    pub trades: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Month {
    /// The month's trades, newest first as given.
    pub trades: Vec<JournalTrade>,
    pub days: std::collections::BTreeMap<String, MonthDay>,
    /// Weeks run Monday to Sunday and count only this month's days.
    pub weeks: Vec<Week>,
    pub green_days: usize,
    pub trading_days: usize,
}

pub fn calendar_month(data: &JournalData, trades: &[JournalTrade], month: &str, zone: Zone) -> Month {
    let prefix = format!("{month}-");
    let mine: Vec<JournalTrade> = trades.iter().filter(|t| time::date_key(time::local_day(t.closed_at, zone)).starts_with(&prefix)).cloned().collect();
    let mut summary = daily_summary(&mine, zone);
    summary.sort_by(|a, b| a.0.cmp(&b.0));
    let mut days = std::collections::BTreeMap::new();
    let mut weeks: Vec<Week> = Vec::new();
    for (key, d) in &summary {
        let detail = format!("{} · {}%", plural(d.trades.into(), "trade", "trades"), (f64::from(d.wins) / f64::from(d.trades) * 100.0).round());
        days.insert(key.clone(), MonthDay { value: Some(signed(d.net)), detail, net: d.net });
        let Some(number) = time::parse_date_key(key) else { continue };
        let monday = time::date_key(number - time::weekday(number));
        if weeks.last().is_none_or(|w| w.monday != monday) {
            weeks.push(Week { monday, net: 0.0, days: 0, trades: 0 });
        }
        if let Some(w) = weeks.last_mut() {
            w.net += d.net;
            w.days += 1;
            w.trades += d.trades;
        }
    }
    for (key, n) in data.days.iter().filter(|(k, _)| k.starts_with(&prefix)) {
        if !days.contains_key(key) && !n.is_blank() {
            days.insert(key.clone(), MonthDay { value: None, detail: "Note".into(), net: 0.0 });
        }
    }
    Month { trades: mine, days, weeks, green_days: summary.iter().filter(|(_, d)| d.net > 0.0).count(), trading_days: summary.len() }
}

/// Days that fit with their result written under them; more show it on hover.
pub const NAMED_DAYS: usize = 14;
/// The overview draws the last this many trading days.
pub const DAY_BARS: usize = 30;

#[derive(Debug, Clone, PartialEq)]
pub struct DayBar {
    pub day: String,
    pub net: f64,
    /// Percent of the plot from its top, and the bar's height in percent.
    pub top: f64,
    pub height: f64,
    /// The result written under the bar, when there is room.
    pub value: Option<String>,
    pub date: Option<String>,
}

/// The overview's bars, one per trading day, from a common zero.
pub fn day_bars(trades: &[JournalTrade], zone: Zone) -> Vec<DayBar> {
    let mut days = daily_summary(trades, zone);
    days.sort_by(|a, b| a.0.cmp(&b.0));
    let days = &days[days.len().saturating_sub(DAY_BARS)..];
    let top = days.iter().fold(0.0f64, |m, (_, d)| m.max(d.net));
    let low = days.iter().fold(0.0f64, |m, (_, d)| m.min(d.net));
    let range = if top - low == 0.0 { 1.0 } else { top - low };
    let named = days.len() <= NAMED_DAYS;
    days.iter()
        .enumerate()
        .map(|(i, (day, d))| {
            let date = time::parse_date_key(day).map(|n| {
                let (_, m, date) = time::civil_from_days(n);
                format!("{date:02} {}", time::short_month(m))
            });
            DayBar {
                day: day.clone(),
                net: d.net,
                top: (top - d.net.max(0.0)) / range * 100.0,
                height: d.net.abs() / range * 100.0,
                value: named.then(|| signed(d.net)),
                date: date.filter(|_| named || i % 5 == 0),
            }
        })
        .collect()
}

/// The reports' bars from a middle line: (left, width) in percent, the largest reaching the edge.
pub fn group_bars(rows: &[BreakdownRow]) -> Vec<(f64, f64)> {
    let most = rows.iter().fold(0.0f64, |m, r| m.max(r.net.abs()));
    let most = if most == 0.0 { 1.0 } else { most };
    rows.iter()
        .map(|r| {
            let width = r.net.abs() / most * 50.0;
            let left = if r.net < 0.0 { 50.0 - width } else { 50.0 };
            ((left * 100.0).round() / 100.0, (width * 100.0).round() / 100.0)
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TradeFilter {
    pub side: Option<Direction>,
    /// `Some(true)` wins, `Some(false)` losses.
    pub wins: Option<bool>,
    pub reviewed: Option<bool>,
    pub query: String,
}

impl TradeFilter {
    pub fn matches(&self, t: &JournalTrade) -> bool {
        if self.side.is_some_and(|s| s != t.direction) {
            return false;
        }
        if self.wins.is_some_and(|w| if w { t.net <= 0.0 } else { t.net >= 0.0 }) {
            return false;
        }
        if self.reviewed.is_some_and(|r| r != t.note.is_reviewed()) {
            return false;
        }
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let n = &t.note;
        let texts = [Some(&t.symbol), n.setup.as_ref(), n.notes.as_ref()];
        let lists = n.tags.iter().chain(&n.mistakes).flatten();
        texts.into_iter().flatten().chain(lists).any(|s| s.to_lowercase().contains(&query))
    }
}

/// A comma-separated list as a clean list, or none when empty.
pub fn clean_list(text: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for s in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o == s) {
            out.push(s.into());
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The sync line after a sync that added `added` deals, at the clock time `at`.
pub fn synced_status(at: &str, added: usize) -> String {
    let new = if added > 0 { format!(" · {}", plural(added as i64, "new deal", "new deals")) } else { String::new() };
    format!("Synced {at}{new}")
}

pub const NOT_CONNECTED: &str = "MetaTrader 5 is not connected; showing saved trades.";
/// A position that closes or opens writes deals: read them after this.
pub const SETTLE_MS: i64 = 1_500;
