//! Account guards: limits the user sets below a prop firm's rules. They only stop new orders:
//! closing, cancelling and moving stops always go through. A guard that cannot be evaluated blocks.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zentra_journal::format::money;
use zentra_journal::time::{self, Zone};

use crate::feed::{Account, Deal, Snapshot};
use crate::news::{NewsEvent, news_near, symbol_currencies};
use crate::paper::{OrderType, Side, days_from_civil, server_day, to_fixed};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardSettings {
    pub news: bool,
    pub news_minutes: f64,
    pub daily_loss: bool,
    pub daily_loss_percent: f64,
    pub stop_loss: bool,
    pub max_risk_percent: f64,
    pub no_hedge: bool,
    pub max_open: bool,
    pub max_open_count: f64,
    pub rate: bool,
    pub rate_per_minute: f64,
}

impl Default for GuardSettings {
    fn default() -> Self {
        Self {
            news: false,
            news_minutes: 2.0,
            daily_loss: false,
            daily_loss_percent: 4.0,
            stop_loss: false,
            max_risk_percent: 1.0,
            no_hedge: false,
            max_open: false,
            max_open_count: 3.0,
            rate: false,
            rate_per_minute: 5.0,
        }
    }
}

impl GuardSettings {
    fn read(raw: Option<&Value>) -> GuardSettings {
        let mut out = GuardSettings::default();
        let Some(raw) = raw else { return out };
        for (key, field) in [("news", &mut out.news), ("dailyLoss", &mut out.daily_loss), ("stopLoss", &mut out.stop_loss), ("noHedge", &mut out.no_hedge), ("maxOpen", &mut out.max_open), ("rate", &mut out.rate)] {
            *field = raw[key].as_bool().unwrap_or(*field);
        }
        for (key, field) in [
            ("newsMinutes", &mut out.news_minutes),
            ("dailyLossPercent", &mut out.daily_loss_percent),
            ("maxRiskPercent", &mut out.max_risk_percent),
            ("maxOpenCount", &mut out.max_open_count),
            ("ratePerMinute", &mut out.rate_per_minute),
        ] {
            *field = raw[key].as_f64().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(*field);
        }
        out
    }
}

/// The saved guards of every account.
#[derive(Debug, Default)]
pub struct GuardStore {
    accounts: Map<String, Value>,
    damaged: bool,
}

impl GuardStore {
    pub fn load(text: Option<&str>) -> GuardStore {
        match text.map(serde_json::from_str::<Map<String, Value>>) {
            None => GuardStore::default(),
            Some(Ok(accounts)) => GuardStore { accounts, damaged: false },
            Some(Err(_)) => GuardStore { accounts: Map::new(), damaged: true },
        }
    }

    /// None when the saved guards cannot be read: no order may then go out.
    pub fn settings(&self, account: &str) -> Option<GuardSettings> {
        (!self.damaged).then(|| GuardSettings::read(self.accounts.get(account)))
    }

    /// Returns the text to write; none while the saved text is unreadable.
    pub fn save(&mut self, account: &str, settings: &GuardSettings) -> Option<String> {
        if self.damaged {
            return None;
        }
        let entry = self.accounts.entry(account.to_string()).or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        if let (Some(into), Ok(Value::Object(new))) = (entry.as_object_mut(), serde_json::to_value(settings)) {
            into.extend(new);
        }
        serde_json::to_string(&self.accounts).ok()
    }
}

#[derive(Debug, Clone)]
pub struct GuardOrder<'a> {
    pub symbol: &'a str,
    pub kind: OrderType,
    /// Money lost at the stop; none without one.
    pub risk: Option<f64>,
    pub currency_profit: &'a str,
}

/// What the guards know when an order is about to go out.
#[derive(Debug, Clone)]
pub struct GuardState<'a> {
    pub snapshot: &'a Snapshot,
    /// The higher of balance and equity when the server day began; none until known.
    pub day_ref: Option<f64>,
    /// None when the calendar cannot be relied on.
    pub news: Option<&'a [NewsEvent]>,
    /// Send times of the latest orders, epoch ms.
    pub sent: &'a [i64],
    pub now: i64,
    pub zone: Zone,
}

const MINUTE: i64 = 60_000;

fn clock(t: i64, zone: Zone) -> String {
    let day = time::WEEKDAYS[time::weekday(time::local_day(t, zone)) as usize];
    format!("{} {}", &day[..3], zentra_journal::format::clock(t, zone))
}

/// Why the guards refuse `order`, or none when it may go out.
pub fn guard_check(g: &GuardSettings, order: &GuardOrder, s: &GuardState) -> Option<String> {
    let Snapshot { account, positions, orders } = s.snapshot;
    let risk = order.risk.filter(|r| r.is_finite() && *r >= 0.0);
    if g.daily_loss {
        let Some(day_ref) = s.day_ref.filter(|r| r.is_finite() && *r > 0.0) else {
            return Some("Daily loss guard: reading the day's starting balance…".into());
        };
        if !account.equity.is_finite() {
            return Some("Daily loss guard: the equity is unknown.".into());
        }
        let budget = day_ref * g.daily_loss_percent / 100.0;
        let lost = (day_ref - account.equity).max(0.0);
        if lost >= budget {
            return Some(format!("Daily loss guard: −{} today reached your {}% limit ({}).", money(lost), g.daily_loss_percent, money(budget)));
        }
        let Some(risk) = risk else { return Some("Daily loss guard: set a stop loss so the order's risk is known.".into()) };
        if lost + risk > budget {
            return Some(format!("Daily loss guard: this order risks {}, but only {} of today's limit is left.", money(risk), money(budget - lost)));
        }
    }
    if g.stop_loss {
        let Some(risk) = risk else { return Some("Stop loss guard: set a stop loss.".into()) };
        if !(account.balance.is_finite() && account.balance > 0.0) {
            return Some("Stop loss guard: the balance is unknown.".into());
        }
        let pct = risk / account.balance * 100.0;
        if pct > g.max_risk_percent + 1e-9 {
            return Some(format!("Stop loss guard: this order risks {}% of the balance, over your {}% cap.", to_fixed(pct, 2), g.max_risk_percent));
        }
    }
    if g.news {
        let Some(news) = s.news else { return Some("News guard: the news calendar could not load.".into()) };
        if let Some(e) = news_near(news, &symbol_currencies(order.symbol, order.currency_profit), s.now, g.news_minutes) {
            let until = e.time + (g.news_minutes * MINUTE as f64) as i64;
            return Some(format!("News guard: {} {} at {}. Orders open again at {}.", e.currency, e.title, clock(e.time, s.zone), clock(until, s.zone)));
        }
    }
    if g.no_hedge {
        let mine = if order.kind.side() == Side::Buy { "buy" } else { "sell" };
        let same = |symbol: &str| symbol.eq_ignore_ascii_case(order.symbol);
        let other = positions.iter().filter(|p| same(&p.symbol)).map(|p| p.side.as_str()).chain(orders.iter().filter(|o| same(&o.symbol)).map(|o| o.side())).find(|side| *side != mine);
        if let Some(other) = other {
            return Some(format!("Hedge guard: a {other} position or order is open on {}; an opposite order would hedge it.", order.symbol));
        }
    }
    let open = positions.len() + orders.len();
    if g.max_open && open as f64 >= g.max_open_count {
        return Some(format!("Open trades guard: {open} positions and orders are open, your limit is {}.", g.max_open_count));
    }
    if g.rate {
        let recent: Vec<i64> = s.sent.iter().copied().filter(|t| s.now - t < MINUTE).collect();
        if recent.len() as f64 >= g.rate_per_minute {
            let wait = recent.first().map_or(60, |first| (first + MINUTE - s.now + 999) / 1000);
            return Some(format!("Order rate guard: {} orders in the last minute. Wait {wait} s.", recent.len()));
        }
    }
    None
}

/// Where the server day that holds `now` began: 00:00 server time, 17:00 in New York.
pub fn server_day_start(now: i64) -> i64 {
    let day = server_day(now);
    let mut parts = day.split('-').map(|p| p.parse::<i64>().unwrap_or(1));
    let (y, m, d) = (parts.next().unwrap_or(1970), parts.next().unwrap_or(1), parts.next().unwrap_or(1));
    let midnight = days_from_civil(y, m as u32, d as u32) * time::DAY;
    // Server time runs 3 h ahead of UTC in summer and 2 h in winter.
    let summer = midnight - 3 * time::HOUR;
    if server_day(summer) == day { summer } else { midnight - 2 * time::HOUR }
}

/// Profit, swap, commission and fees of the trades; deposits and withdrawals left out.
pub fn trading_result<'a>(deals: impl IntoIterator<Item = &'a Deal>) -> f64 {
    deals.into_iter().filter(|d| d.kind == "buy" || d.kind == "sell").map(Deal::net).sum::<f64>() + 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayRecord {
    pub day: String,
    #[serde(rename = "ref")]
    pub reference: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate: Option<bool>,
    pub seen: i64,
}

/// The app saw the account this close to the day's turn: the first snapshot after it is the start.
const CONTINUOUS_MS: i64 = 2 * MINUTE;

/// The deals to read to find where today started.
#[derive(Debug, Clone, PartialEq)]
pub struct DayRead {
    pub account: String,
    pub from: i64,
    midnight: i64,
    balance: f64,
    /// What the broker lent: part of the equity, never of the balance.
    credit: f64,
}

/// What `today` is measured from: an account's balance without the trades closed since midnight.
#[derive(Debug)]
struct Midnight {
    account: String,
    midnight: i64,
    base: f64,
}

/// A read this old is made again, in case a deal reached the history after the balance changed.
const REREAD_MS: i64 = MINUTE;

/// Each account's equity at the start of the server day, for the guards, and its result since the
/// user's own midnight, the day the Journal counts by.
#[derive(Debug, Default)]
pub struct DayTracker {
    days: BTreeMap<String, DayRecord>,
    reading: Option<String>,
    midnight: Option<Midnight>,
    /// The latest read asked for, and when.
    asked: Option<(DayRead, i64)>,
}

impl DayTracker {
    /// An unreadable record only means today's start is read from the deals again.
    pub fn load(text: Option<&str>) -> DayTracker {
        DayTracker { days: text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default(), ..DayTracker::default() }
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.days).unwrap_or_default()
    }

    /// Call on every snapshot, with the user's last midnight. Returns the deals to read when
    /// something closed, or a day's start is not known.
    pub fn track(&mut self, snapshot: &Snapshot, midnight: i64, now: i64) -> Option<DayRead> {
        let key = snapshot.account.key();
        let today = server_day(now);
        let start = server_day_start(now);
        let (balance, equity) = (snapshot.account.balance, snapshot.account.equity);
        let known = match self.days.get_mut(&key) {
            Some(rec) if rec.day == today => {
                rec.seen = now;
                true
            }
            Some(rec) if rec.seen >= start - CONTINUOUS_MS => {
                *rec = DayRecord { day: today, reference: balance.max(equity), estimate: None, seen: now };
                true
            }
            _ => false,
        };
        if self.reading.as_ref() == Some(&key) {
            return None;
        }
        let read = DayRead { account: key.clone(), from: start.min(midnight), midnight, balance, credit: equity - balance - snapshot.account.profit };
        let fresh = self.asked.as_ref().is_some_and(|(r, at)| (&r.account, r.from, r.midnight, r.balance) == (&key, read.from, midnight, balance) && now - at < REREAD_MS);
        if known && fresh {
            return None;
        }
        self.reading = Some(key);
        self.asked = Some((read.clone(), now));
        Some(read)
    }

    /// The deals of a [`DayRead`]. On a failure the start stays unknown and is read again.
    pub fn read(&mut self, read: &DayRead, deals: Result<&[Deal], &str>, now: i64) {
        self.reading = None;
        let Ok(deals) = deals else { return };
        let since = |from: i64| trading_result(deals.iter().filter(|d| d.time >= from));
        self.midnight = Some(Midnight { account: read.account.clone(), midnight: read.midnight, base: read.balance - since(read.midnight) });
        let start = server_day_start(now);
        // What was seen at the day's turn is better than what the deals tell.
        let seen = self.days.get(&read.account).is_some_and(|r| r.day == server_day(now) && r.estimate.is_none());
        if start < read.from || seen {
            return;
        }
        let record = DayRecord { day: server_day(now), reference: read.balance + read.credit - since(start), estimate: Some(false), seen: now };
        self.days.insert(read.account.clone(), record);
    }

    /// The result since `midnight`: closed trades, and what the open ones stand at.
    pub fn today(&self, account: &Account, midnight: i64) -> Option<f64> {
        let m = self.midnight.as_ref().filter(|m| m.midnight == midnight && m.account == account.key())?;
        Some(account.balance + account.profit - m.base)
    }

    /// Today's starting reference and whether it is an estimate.
    pub fn day(&self, account: &str, now: i64) -> Option<(f64, bool)> {
        self.days.get(account).filter(|r| r.day == server_day(now)).map(|r| (r.reference, r.estimate == Some(true)))
    }
}
