//! The stored journal and the figures it shows. MT5 deals are the record: trades are rebuilt
//! from them every time, and only what the trader adds is kept beside them.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::time::{self, Zone};

type Extra = Map<String, Value>;

/// JavaScript writes a number that is not one as `null`.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// A deal as the Expert Advisor reports it. Times are epoch milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JournalDeal {
    #[serde(deserialize_with = "or_default")]
    pub ticket: i64,
    #[serde(deserialize_with = "or_default")]
    pub position: i64,
    #[serde(deserialize_with = "or_default")]
    pub time: i64,
    /// `buy` and `sell` are trades; `balance`, `credit` and the rest are cash movements.
    #[serde(rename = "type")]
    pub kind: String,
    pub entry: String,
    pub symbol: String,
    #[serde(deserialize_with = "or_default")]
    pub volume: f64,
    #[serde(deserialize_with = "or_default")]
    pub price: f64,
    #[serde(deserialize_with = "or_default")]
    pub sl: f64,
    #[serde(deserialize_with = "or_default")]
    pub tp: f64,
    #[serde(deserialize_with = "or_default")]
    pub commission: f64,
    #[serde(deserialize_with = "or_default")]
    pub swap: f64,
    #[serde(deserialize_with = "or_default")]
    pub fee: f64,
    #[serde(deserialize_with = "or_default")]
    pub profit: f64,
    #[serde(flatten)]
    pub extra: Extra,
}

impl JournalDeal {
    pub fn net(&self) -> f64 {
        self.profit + self.commission + self.swap + self.fee
    }
}

/// A picture the trader attached.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    pub file: String,
    pub name: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The limits of a funded-account challenge, in the account's currency.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PropRules {
    #[serde(deserialize_with = "or_default")]
    pub start_balance: f64,
    #[serde(deserialize_with = "or_default")]
    pub profit_target: f64,
    #[serde(deserialize_with = "or_default")]
    pub max_loss: f64,
    #[serde(deserialize_with = "or_default")]
    pub daily_loss: f64,
    /// Most trades to take in a day; 0 or absent: no limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_trades: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JournalAccount {
    pub login: i64,
    pub server: String,
    pub currency: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<PropRules>,
    /// Every deal read so far, oldest first.
    pub deals: Vec<JournalDeal>,
    /// When the deals were last read from the terminal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced_at: Option<i64>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TradeNote {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// The stop and target the trader set here; they win over the opening deal's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sl: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shots: Option<Vec<Shot>>,
    /// 1 to 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mistakes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl TradeNote {
    pub fn is_reviewed(&self) -> bool {
        self.reviewed == Some(true)
    }

    /// True when the note holds nothing worth keeping.
    pub fn is_blank(&self) -> bool {
        let text = |s: &Option<String>| s.as_deref().is_none_or(str::is_empty);
        let list = |l: &Option<Vec<String>>| l.as_ref().is_none_or(Vec::is_empty);
        text(&self.notes)
            && text(&self.setup)
            && list(&self.tags)
            && list(&self.mistakes)
            && self.shots.as_ref().is_none_or(Vec::is_empty)
            && self.sl.is_none()
            && self.tp.is_none()
            && self.rating.is_none()
            && !self.is_reviewed()
            && self.extra.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DayNote {
    /// The session plan, written before trading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shots: Option<Vec<Shot>>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl DayNote {
    pub fn is_blank(&self) -> bool {
        self.plan.as_deref().is_none_or(str::is_empty)
            && self.note.as_deref().is_none_or(str::is_empty)
            && self.shots.as_ref().is_none_or(Vec::is_empty)
            && self.extra.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalData {
    pub version: u32,
    /// By [`account_key`].
    pub accounts: BTreeMap<String, JournalAccount>,
    /// By [`trade_key`].
    pub trades: BTreeMap<String, TradeNote>,
    /// By local date, `YYYY-MM-DD`.
    pub days: BTreeMap<String, DayNote>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for JournalData {
    fn default() -> Self {
        Self { version: 1, accounts: BTreeMap::new(), trades: BTreeMap::new(), days: BTreeMap::new(), extra: Map::new() }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Long,
    Short,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Direction::Long => "Long",
            Direction::Short => "Short",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct JournalTrade {
    pub key: String,
    pub account: String,
    pub position: i64,
    pub symbol: String,
    pub direction: Direction,
    pub opened_at: i64,
    pub closed_at: i64,
    pub volume: f64,
    pub entry: f64,
    pub exit: f64,
    pub sl: Option<f64>,
    pub tp: Option<f64>,
    /// Profit plus commission, swap and fees.
    pub net: f64,
    /// The move from entry to exit in units of the planned risk; none without a stop.
    pub r: Option<f64>,
    pub note: TradeNote,
    /// The position's deals, oldest first.
    pub deals: Vec<JournalDeal>,
}

pub fn account_key(login: i64, server: &str) -> String {
    format!("{login}@{server}")
}

pub fn trade_key(account: &str, position: i64) -> String {
    format!("{account}#{position}")
}

/// The local calendar day of a time, `YYYY-MM-DD`.
pub fn day_key(t: i64, zone: Zone) -> String {
    time::date_key(time::local_day(t, zone))
}

/// `deals` merged into `known` by ticket, the newer copy winning, oldest first.
pub fn merge_deals(known: &[JournalDeal], deals: &[JournalDeal]) -> Vec<JournalDeal> {
    let mut by_ticket: HashMap<i64, &JournalDeal> = HashMap::new();
    for d in known.iter().chain(deals) {
        by_ticket.insert(d.ticket, d);
    }
    let mut out: Vec<JournalDeal> = by_ticket.into_values().cloned().collect();
    out.sort_by_key(|d| (d.time, d.ticket));
    out
}

fn vwap(deals: &[&JournalDeal]) -> f64 {
    let volume: f64 = deals.iter().map(|d| d.volume).sum();
    if volume == 0.0 { 0.0 } else { deals.iter().map(|d| d.price * d.volume).sum::<f64>() / volume }
}

/// The account's closed trades, newest first: one per MT5 position. A position still open, or
/// whose opening fell before the deals read, is left out. A reversal (`inout`) counts as a close.
pub fn account_trades(data: &JournalData, account: &str) -> Vec<JournalTrade> {
    let deals = data.accounts.get(account).map_or(&[][..], |a| &a.deals);
    let mut index: HashMap<i64, usize> = HashMap::new();
    let mut groups: Vec<(i64, Vec<&JournalDeal>)> = Vec::new();
    for d in deals.iter().filter(|d| d.kind == "buy" || d.kind == "sell") {
        let i = *index.entry(d.position).or_insert_with(|| {
            groups.push((d.position, Vec::new()));
            groups.len() - 1
        });
        groups[i].1.push(d);
    }
    let mut out = Vec::new();
    for (position, group) in groups {
        let (ins, outs): (Vec<&JournalDeal>, Vec<&JournalDeal>) = group.iter().partition(|d| d.entry == "in");
        let (Some(opening), Some(last)) = (ins.first().copied(), outs.last().copied()) else { continue };
        let volume: f64 = ins.iter().map(|d| d.volume).sum();
        let closed: f64 = outs.iter().map(|d| d.volume).sum();
        if closed + 1e-9 < volume {
            continue;
        }
        let key = trade_key(account, position);
        let note = data.trades.get(&key).cloned().unwrap_or_default();
        let direction = if opening.kind == "buy" { Direction::Long } else { Direction::Short };
        let entry = vwap(&ins);
        let exit = vwap(&outs);
        let sl = note.sl.or((opening.sl > 0.0).then_some(opening.sl));
        let tp = note.tp.or((opening.tp > 0.0).then_some(opening.tp));
        let risk = sl.map_or(0.0, |sl| (entry - sl).abs());
        let sign = if direction == Direction::Long { 1.0 } else { -1.0 };
        out.push(JournalTrade {
            key,
            account: account.to_string(),
            position,
            symbol: opening.symbol.clone(),
            direction,
            opened_at: opening.time,
            closed_at: last.time,
            volume,
            entry,
            exit,
            sl,
            tp,
            net: group.iter().map(|d| d.net()).sum(),
            r: (risk > 0.0).then(|| sign * (exit - entry) / risk),
            note,
            deals: group.into_iter().cloned().collect(),
        });
    }
    out.sort_by_key(|t| std::cmp::Reverse(t.closed_at));
    out
}

impl JournalTrade {
    /// Takes over an edited note without rebuilding every trade: the note's levels win over the
    /// opening deal's, and R follows the stop.
    pub fn set_note(&mut self, note: TradeNote) {
        let opening = self.deals.iter().find(|d| d.entry == "in");
        let carried = |v: Option<f64>| v.filter(|v| *v > 0.0);
        self.sl = note.sl.or(carried(opening.map(|d| d.sl)));
        self.tp = note.tp.or(carried(opening.map(|d| d.tp)));
        let risk = self.sl.map_or(0.0, |sl| (self.entry - sl).abs());
        let sign = if self.direction == Direction::Long { 1.0 } else { -1.0 };
        self.r = (risk > 0.0).then(|| sign * (self.exit - self.entry) / risk);
        self.note = note;
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DaySummary {
    pub net: f64,
    pub trades: u32,
    pub wins: u32,
}

/// Net P&L, trades and wins by the local day each trade closed, in the order the days appear.
pub fn daily_summary(trades: &[JournalTrade], zone: Zone) -> Vec<(String, DaySummary)> {
    let mut index: HashMap<i64, usize> = HashMap::new();
    let mut days: Vec<(String, DaySummary)> = Vec::new();
    for t in trades {
        let number = time::local_day(t.closed_at, zone);
        let i = *index.entry(number).or_insert_with(|| {
            days.push((time::date_key(number), DaySummary::default()));
            days.len() - 1
        });
        let day = &mut days[i].1;
        day.net += t.net;
        day.trades += 1;
        day.wins += u32::from(t.net > 0.0);
    }
    days
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct JournalStats {
    pub trades: usize,
    pub wins: usize,
    pub losses: usize,
    /// Share of trades that made money, 0..1.
    pub win_rate: Option<f64>,
    pub net: f64,
    /// Gross profit over gross loss; none without losses.
    pub profit_factor: Option<f64>,
    pub avg_win: Option<f64>,
    pub avg_loss: Option<f64>,
    /// Net per trade.
    pub expectancy: Option<f64>,
    pub avg_r: Option<f64>,
    /// The deepest fall of the running net P&L from its high, positive.
    pub max_drawdown: f64,
    /// Share of trading days that ended up, 0..1.
    pub day_win_rate: Option<f64>,
    pub best_day: Option<(String, f64)>,
    pub worst_day: Option<(String, f64)>,
    /// Wins (positive) or losses (negative) in a row up to the latest trade; a flat trade ends a run.
    pub streak: i32,
    pub longest_win_streak: i32,
    pub longest_loss_streak: i32,
    pub avg_hold_ms: Option<f64>,
    /// Trades not marked reviewed.
    pub to_review: usize,
}

fn mean(sum: f64, n: usize) -> Option<f64> {
    (n > 0).then(|| sum / n as f64)
}

fn by_close(trades: &[JournalTrade]) -> Vec<&JournalTrade> {
    let mut sorted: Vec<&JournalTrade> = trades.iter().collect();
    sorted.sort_by_key(|t| t.closed_at);
    sorted
}

pub fn journal_stats(trades: &[JournalTrade], zone: Zone) -> JournalStats {
    let wins = trades.iter().filter(|t| t.net > 0.0).count();
    let losses = trades.iter().filter(|t| t.net < 0.0).count();
    // `+ 0.0` turns the empty sum's -0.0 into 0.0.
    let gross_win = trades.iter().filter(|t| t.net > 0.0).map(|t| t.net).sum::<f64>() + 0.0;
    let gross_loss = -trades.iter().filter(|t| t.net < 0.0).map(|t| t.net).sum::<f64>() + 0.0;
    let rs: Vec<f64> = trades.iter().filter_map(|t| t.r).collect();
    let (mut run, mut peak, mut max_drawdown) = (0.0f64, 0.0f64, 0.0f64);
    let (mut streak, mut longest_win_streak, mut longest_loss_streak) = (0i32, 0i32, 0i32);
    for t in by_close(trades) {
        run += t.net;
        peak = peak.max(run);
        max_drawdown = max_drawdown.max(peak - run);
        streak = if t.net > 0.0 { streak.max(0) + 1 } else if t.net < 0.0 { streak.min(0) - 1 } else { 0 };
        longest_win_streak = longest_win_streak.max(streak);
        longest_loss_streak = longest_loss_streak.max(-streak);
    }
    let days = daily_summary(trades, zone);
    let mut by_net: Vec<(String, f64)> = days.iter().map(|(d, s)| (d.clone(), s.net)).collect();
    by_net.sort_by(|a, b| b.1.total_cmp(&a.1));
    let net = gross_win - gross_loss;
    let n = trades.len();
    JournalStats {
        trades: n,
        wins,
        losses,
        win_rate: mean(wins as f64, n),
        net,
        profit_factor: (gross_loss > 0.0).then(|| gross_win / gross_loss),
        avg_win: mean(gross_win, wins),
        avg_loss: mean(-gross_loss, losses),
        expectancy: mean(net, n),
        avg_r: mean(rs.iter().sum(), rs.len()),
        max_drawdown,
        day_win_rate: mean(days.iter().filter(|(_, d)| d.net > 0.0).count() as f64, days.len()),
        best_day: by_net.first().cloned(),
        worst_day: by_net.last().cloned(),
        streak,
        longest_win_streak,
        longest_loss_streak,
        avg_hold_ms: mean(trades.iter().map(|t| (t.closed_at - t.opened_at) as f64).sum(), n),
        to_review: trades.iter().filter(|t| !t.note.is_reviewed()).count(),
    }
}

/// The running net P&L after each trade, oldest first, as (time, net).
pub fn equity_curve(trades: &[JournalTrade]) -> Vec<(i64, f64)> {
    let mut run = 0.0;
    by_close(trades)
        .into_iter()
        .map(|t| {
            run += t.net;
            (t.closed_at, run)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Symbol,
    Direction,
    Weekday,
    Hour,
    Hold,
    Tag,
    Mistake,
    Setup,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BreakdownRow {
    pub key: String,
    pub trades: u32,
    pub wins: u32,
    pub net: f64,
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const HOLDS: [(i64, &str); 5] = [(5 * 60_000, "< 5 min"), (30 * 60_000, "5–30 min"), (2 * 3_600_000, "30 min–2 h"), (8 * 3_600_000, "2–8 h"), (i64::MAX, "> 8 h")];

/// The keys a trade counts under: two tags count under both, no setup counts under none.
fn keys_of(t: &JournalTrade, by: Dimension, zone: Zone) -> Vec<String> {
    match by {
        Dimension::Symbol => vec![t.symbol.clone()],
        Dimension::Direction => vec![t.direction.label().into()],
        Dimension::Weekday => vec![WEEKDAYS[time::weekday(time::local_day(t.opened_at, zone)) as usize].into()],
        Dimension::Hour => vec![format!("{:02}:00", time::local_clock(t.opened_at, zone).0)],
        Dimension::Hold => {
            let held = t.closed_at - t.opened_at;
            vec![HOLDS.iter().find(|(limit, _)| held < *limit).map_or(HOLDS[4].1, |h| h.1).into()]
        }
        Dimension::Tag => t.note.tags.clone().unwrap_or_default(),
        Dimension::Mistake => t.note.mistakes.clone().unwrap_or_default(),
        Dimension::Setup => t.note.setup.iter().filter(|s| !s.is_empty()).cloned().collect(),
    }
}

/// Grouped by one dimension. Weekdays, hours and holding times keep their own order; the rest run
/// from the best net P&L down.
pub fn breakdown(trades: &[JournalTrade], by: Dimension, zone: Zone) -> Vec<BreakdownRow> {
    let mut rows: Vec<BreakdownRow> = Vec::new();
    for t in trades {
        for key in keys_of(t, by, zone) {
            let i = rows.iter().position(|r| r.key == key).unwrap_or_else(|| {
                rows.push(BreakdownRow { key, trades: 0, wins: 0, net: 0.0 });
                rows.len() - 1
            });
            rows[i].trades += 1;
            rows[i].net += t.net;
            rows[i].wins += u32::from(t.net > 0.0);
        }
    }
    match by {
        Dimension::Weekday => rows.sort_by_key(|r| WEEKDAYS.iter().position(|w| *w == r.key)),
        Dimension::Hold => rows.sort_by_key(|r| HOLDS.iter().position(|h| h.1 == r.key)),
        Dimension::Hour => rows.sort_by(|a, b| a.key.cmp(&b.key)),
        _ => rows.sort_by(|a, b| b.net.total_cmp(&a.net)),
    }
    rows
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuleProgress {
    /// Net P&L since the start.
    pub profit: f64,
    /// Share of the profit target reached, 0..1.
    pub target: f64,
    /// Share of the maximum loss used, 0..1.
    pub max_loss: f64,
    /// Share of the daily loss used today, 0..1.
    pub daily_loss: f64,
    pub today_net: f64,
    pub today_trades: usize,
}

pub fn rule_progress(rules: &PropRules, trades: &[JournalTrade], now: i64, zone: Zone) -> RuleProgress {
    let profit: f64 = trades.iter().map(|t| t.net).sum::<f64>() + 0.0;
    let today = time::local_day(now, zone);
    let todays: Vec<&JournalTrade> = trades.iter().filter(|t| time::local_day(t.closed_at, zone) == today).collect();
    let today_net: f64 = todays.iter().map(|t| t.net).sum::<f64>() + 0.0;
    let share = |used: f64, limit: f64| if limit > 0.0 { (used / limit).clamp(0.0, 1.0) } else { 0.0 };
    RuleProgress {
        profit,
        target: share(profit, rules.profit_target),
        max_loss: share(-profit, rules.max_loss),
        daily_loss: share(-today_net, rules.daily_loss),
        today_net,
        today_trades: todays.len(),
    }
}

/// What `zentra-backend` reads from the earlier journal's database.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacyDump {
    pub accounts: Vec<LegacyAccount>,
    pub executions: Vec<LegacyExecution>,
    pub trades: Vec<LegacyTrade>,
    pub days: Vec<LegacyDay>,
    pub settings: Vec<LegacySetting>,
    pub shots: Vec<LegacyShot>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacyAccount {
    pub id: String,
    pub name: String,
    pub alias: Option<String>,
    #[serde(deserialize_with = "or_default")]
    pub currency: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacyExecution {
    pub id: String,
    pub account_id: String,
    pub symbol: String,
    pub side: String,
    #[serde(deserialize_with = "or_default")]
    pub quantity: f64,
    #[serde(deserialize_with = "or_default")]
    pub price: f64,
    #[serde(deserialize_with = "or_default")]
    pub fee: f64,
    #[serde(deserialize_with = "or_default")]
    pub executed_at: String,
    pub import_metadata_json: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacyTrade {
    pub key: String,
    pub account_id: String,
    #[serde(deserialize_with = "or_default")]
    pub execution_ids_json: String,
    pub notes: Option<String>,
    pub tags_json: Option<String>,
    pub stop_loss: Option<f64>,
    pub profit_target: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacyDay {
    pub date: String,
    #[serde(deserialize_with = "or_default")]
    pub note: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LegacySetting {
    pub key: String,
    #[serde(deserialize_with = "or_default")]
    pub value: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LegacyShot {
    pub owner_type: String,
    pub owner_id: String,
    pub name: String,
    pub file: String,
}

fn parse<T: serde::de::DeserializeOwned>(text: Option<&str>) -> Option<T> {
    serde_json::from_str(text.filter(|t| !t.is_empty())?).ok()
}

/// A picture's own name: the earlier journal kept `section|bias|timeframe|file name`.
fn shot_name(name: &str) -> String {
    name.rsplit('|').next().filter(|s| !s.is_empty()).unwrap_or(name).to_string()
}

/// `MT5 <login> <word> <server>`
fn mt5_name(name: &str) -> Option<(i64, &str)> {
    let (login, rest) = name.strip_prefix("MT5 ")?.split_once(' ')?;
    let (_, server) = rest.split_once(' ')?;
    if server.is_empty() || !login.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((login.parse().ok()?, server))
}

/// The earlier journal's MT5 accounts, trades, notes, pictures and challenge rules as a journal.
pub fn from_legacy(dump: &LegacyDump) -> JournalData {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Meta {
        id: Option<Value>,
        group: Option<String>,
        reported_gross_pnl: Option<f64>,
    }
    let mut data = JournalData::default();
    let mut key_of: HashMap<&str, String> = HashMap::new();
    for a in &dump.accounts {
        let Some((login, server)) = mt5_name(&a.name) else { continue };
        let key = account_key(login, server);
        key_of.insert(&a.id, key.clone());
        let alias = a.alias.clone().filter(|a| !a.is_empty());
        data.accounts.insert(key, JournalAccount { login, server: server.into(), currency: a.currency.clone(), alias, ..Default::default() });
    }
    let mut position_of: HashMap<&str, i64> = HashMap::new();
    for x in &dump.executions {
        let Some(account) = key_of.get(x.account_id.as_str()) else { continue };
        let Some(meta) = parse::<Meta>(x.import_metadata_json.as_deref()) else { continue };
        let Some(position) = meta.group.as_deref().and_then(|g| g.strip_prefix("mt5:").unwrap_or(g).parse::<i64>().ok()) else { continue };
        let ticket = match &meta.id {
            Some(Value::Number(n)) => n.as_i64(),
            Some(Value::String(s)) => s.parse().ok(),
            _ => None,
        };
        position_of.insert(&x.id, position);
        let Some(account) = data.accounts.get_mut(account) else { continue };
        account.deals.push(JournalDeal {
            ticket: ticket.unwrap_or(0),
            position,
            time: time::parse_iso(&x.executed_at).unwrap_or(0),
            kind: x.side.clone(),
            entry: if meta.reported_gross_pnl.is_none() { "in" } else { "out" }.into(),
            symbol: x.symbol.clone(),
            volume: x.quantity,
            price: x.price,
            commission: -x.fee,
            profit: meta.reported_gross_pnl.unwrap_or(0.0),
            ..Default::default()
        });
    }
    for account in data.accounts.values_mut() {
        account.deals = merge_deals(&[], &account.deals);
    }

    let mut note_key: HashMap<&str, String> = HashMap::new();
    for t in &dump.trades {
        let Some(account) = key_of.get(t.account_id.as_str()) else { continue };
        let first = parse::<Vec<String>>(Some(&t.execution_ids_json)).and_then(|ids| ids.into_iter().next());
        let Some(&position) = first.as_deref().and_then(|id| position_of.get(id)) else { continue };
        let key = trade_key(account, position);
        note_key.insert(&t.key, key.clone());
        let note = TradeNote {
            notes: t.notes.clone().filter(|n| !n.trim().is_empty()),
            tags: parse::<Vec<String>>(t.tags_json.as_deref()).filter(|t| !t.is_empty()),
            sl: t.stop_loss,
            tp: t.profit_target,
            ..Default::default()
        };
        if !note.is_blank() {
            data.trades.insert(key, note);
        }
    }
    for d in dump.days.iter().filter(|d| !d.note.trim().is_empty()) {
        data.days.insert(d.date.clone(), DayNote { note: Some(d.note.clone()), ..Default::default() });
    }
    for s in &dump.shots {
        let shot = Shot { file: s.file.clone(), name: shot_name(&s.name), ..Default::default() };
        let shots = match s.owner_type.as_str() {
            "day" => &mut data.days.entry(s.owner_id.clone()).or_default().shots,
            "trade" => match note_key.get(s.owner_id.as_str()) {
                Some(key) => &mut data.trades.entry(key.clone()).or_default().shots,
                None => continue,
            },
            _ => continue,
        };
        shots.get_or_insert_default().push(shot);
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Rules {
        start_balance: Option<f64>,
        profit_target: Option<f64>,
        max_loss: Option<f64>,
        daily_loss: Option<f64>,
    }
    let rules = dump.settings.iter().find(|s| s.key == "accountRules");
    let rules = parse::<BTreeMap<String, Value>>(rules.map(|s| s.value.as_str())).unwrap_or_default();
    for (id, value) in rules {
        let Some(account) = key_of.get(id.as_str()).and_then(|k| data.accounts.get_mut(k)) else { continue };
        let Ok(r) = serde_json::from_value::<Rules>(value) else { continue };
        let Some(start_balance) = r.start_balance.filter(|b| *b != 0.0) else { continue };
        account.rules = Some(PropRules {
            start_balance,
            profit_target: r.profit_target.unwrap_or(0.0),
            max_loss: r.max_loss.unwrap_or(0.0),
            daily_loss: r.daily_loss.unwrap_or(0.0),
            ..Default::default()
        });
    }
    data
}
