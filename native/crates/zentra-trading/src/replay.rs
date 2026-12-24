//! The replay's demo account: each replay session in a tab trades on a fresh account. The app
//! reports the replay's events and hands over the bars it asks for.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use zentra_core::Ohlcv;
use zentra_core::timeframe::timeframe_to_ms;

use crate::feed::Spec;
use crate::paper::{ClosedTrade, PaperAccount, PaperOptions, PaperSpec, TradeResult};
use crate::route::{PaperOrder, Router, TabId};

const DEFAULT_BALANCE: f64 = 1_000.0;
pub const BALANCE_PRESETS: [f64; 5] = [1_000.0, 5_000.0, 10_000.0, 50_000.0, 100_000.0];

#[derive(Debug, Clone, PartialEq)]
pub struct ReplaySettings {
    pub balance: f64,
    pub prop: bool,
    /// Spread in points by upper-case symbol, in place of the terminal's.
    pub spreads: BTreeMap<String, u32>,
}

impl Default for ReplaySettings {
    fn default() -> Self {
        Self { balance: DEFAULT_BALANCE, prop: false, spreads: BTreeMap::new() }
    }
}

impl ReplaySettings {
    pub fn restore(payload: &Value) -> ReplaySettings {
        let balance = payload["balance"].as_f64().filter(|b| *b > 0.0 && b.is_finite()).unwrap_or(DEFAULT_BALANCE);
        let spreads = payload["spreads"].as_object().into_iter().flatten().filter_map(|(s, v)| Some((s.to_uppercase(), u32::try_from(v.as_u64()?).ok()?))).collect();
        ReplaySettings { balance, prop: payload["prop"] == json!(true), spreads }
    }

    pub fn save(&self) -> Value {
        let spreads: Map<String, Value> = self.spreads.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        json!({"balance": self.balance, "prop": self.prop, "spreads": spreads})
    }

    /// A typed starting balance: under 100 is not taken.
    pub fn set_balance(&mut self, balance: f64) -> bool {
        let ok = balance >= 100.0 && balance.is_finite();
        if ok {
            self.balance = balance;
        }
        ok
    }

    /// A custom spread in price units.
    fn spread(&self, symbol: &str, digits: u32) -> Option<f64> {
        self.spreads.get(&symbol.to_uppercase()).map(|p| f64::from(*p) / 10f64.powi(digits as i32))
    }
}

/// A chart of the replaying tab.
#[derive(Debug, Clone)]
pub struct ReplayChart {
    pub id: u64,
    pub symbol: String,
    pub timeframe: String,
    pub cursor: Option<i64>,
}

/// The chart each symbol trades on: its finest timeframe.
pub fn traded_charts(charts: &[ReplayChart]) -> Vec<&ReplayChart> {
    let mut out: Vec<&ReplayChart> = Vec::new();
    for c in charts {
        match out.iter_mut().find(|h| h.symbol == c.symbol) {
            Some(have) if timeframe_to_ms(&c.timeframe) < timeframe_to_ms(&have.timeframe) => *have = c,
            Some(_) => {}
            None => out.push(c),
        }
    }
    out
}

/// Bars to fetch from a chart's provider and hand to [`Replays::fetched`].
#[derive(Debug, Clone, PartialEq)]
pub struct Fetch {
    pub session: u64,
    pub chart: u64,
    pub symbol: String,
    /// None: only the latest bar up to `to`.
    pub from: Option<i64>,
    pub to: i64,
}

pub struct Session {
    pub id: u64,
    pub account: PaperAccount,
    /// Trading on the replay now; false once it ended, its results still on view.
    pub live: bool,
    /// Fetches still out; bars revealed meanwhile wait, as an account only moves forward.
    catching: usize,
    held: Vec<(String, Ohlcv)>,
}

impl Session {
    fn new(id: u64, settings: &ReplaySettings) -> Session {
        let account = PaperAccount::new(PaperOptions { balance: settings.balance, prop: settings.prop, ..Default::default() });
        Session { id, account, live: true, catching: 0, held: Vec::new() }
    }

    /// Not traded yet: its balance and rules can still change.
    pub fn untouched(&self) -> bool {
        self.account.history.is_empty() && self.account.positions.is_empty() && self.account.orders.is_empty()
    }

    fn catch_up(&mut self, charts: &[ReplayChart]) -> Vec<Fetch> {
        let out: Vec<Fetch> = traded_charts(charts)
            .into_iter()
            .filter_map(|c| {
                let to = c.cursor?;
                let last = self.account.last_bar_time(&c.symbol);
                if last.is_some_and(|l| to <= l) {
                    return None;
                }
                Some(Fetch { session: self.id, chart: c.id, symbol: c.symbol.clone(), from: last.map(|l| l + 1), to })
            })
            .collect();
        self.catching += out.len();
        out
    }
}

#[derive(Default)]
struct Tab {
    settings: ReplaySettings,
    session: Option<Session>,
    /// The next start replaces the session. It stays until then, so the tab never reaches the
    /// terminal while it still replays.
    fresh: bool,
}

#[derive(Default)]
pub struct Replays {
    tabs: BTreeMap<TabId, Tab>,
    next: u64,
}

impl Replays {
    pub fn settings(&self, tab: TabId) -> ReplaySettings {
        self.tabs.get(&tab).map(|t| t.settings.clone()).unwrap_or_default()
    }

    /// New settings start an untraded session over; returns the bars to fetch.
    pub fn set_settings(&mut self, tab: TabId, settings: ReplaySettings, router: &mut Router, charts: &[ReplayChart]) -> Vec<Fetch> {
        let next = self.next + 1;
        let t = self.tabs.entry(tab).or_default();
        t.settings = settings;
        match &mut t.session {
            Some(s) if s.live && s.untouched() => {
                self.next = next;
                *s = Session::new(next, &t.settings);
                router.set_replay(tab, Some(next));
                s.catch_up(charts)
            }
            _ => Vec::new(),
        }
    }

    /// The tab's replay started or moved. Returns the bars to fetch, and a notice to show.
    pub fn started(&mut self, tab: TabId, router: &mut Router, charts: &[ReplayChart]) -> (Vec<Fetch>, Option<&'static str>) {
        let t = self.tabs.entry(tab).or_default();
        let mut notice = None;
        if std::mem::take(&mut t.fresh)
            && let Some(old) = t.session.take()
                && !old.untouched() {
                    notice = Some("The demo account starts over from the new replay position.");
                }
        if !t.session.as_ref().is_some_and(|s| s.live) {
            self.next += 1;
            t.session = Some(Session::new(self.next, &t.settings));
        }
        let Some(s) = &mut t.session else { return (Vec::new(), notice) };
        router.set_replay(tab, Some(s.id));
        (s.catch_up(charts), notice)
    }

    /// The next start opens a fresh session: the account cannot follow the replay back in time.
    pub fn restart(&mut self, tab: TabId) {
        self.tabs.entry(tab).or_default().fresh = true;
    }

    /// The replay ended or the tab closed: the tab trades on the terminal again.
    pub fn ended(&mut self, tab: TabId, router: &mut Router) {
        if let Some(s) = self.tabs.get_mut(&tab).and_then(|t| t.session.as_mut()) {
            s.live = false;
        }
        router.set_replay(tab, None);
    }

    pub fn session(&self, tab: TabId) -> Option<&Session> {
        self.tabs.get(&tab)?.session.as_ref()
    }

    fn live_mut(&mut self, tab: TabId) -> Option<&mut Session> {
        self.tabs.get_mut(&tab)?.session.as_mut().filter(|s| s.live)
    }

    /// The bars of a [`Fetch`] (none on a failure).
    pub fn fetched(&mut self, tab: TabId, fetch: &Fetch, bars: &[Ohlcv]) {
        let Some(s) = self.live_mut(tab).filter(|s| s.id == fetch.session) else { return };
        for bar in bars.iter().filter(|b| b.time_ms <= fetch.to) {
            s.account.bar(&fetch.symbol, bar);
        }
        s.catching = s.catching.saturating_sub(1);
        if s.catching == 0 {
            for (symbol, bar) in std::mem::take(&mut s.held) {
                s.account.bar(&symbol, &bar);
            }
        }
    }

    /// A bar a chart shows. Only bars the replay reveals, of the symbol's finest chart, count.
    pub fn bar(&mut self, tab: TabId, chart: u64, charts: &[ReplayChart], bar: &Ohlcv) {
        let Some(s) = self.live_mut(tab) else { return };
        let Some(c) = traded_charts(charts).into_iter().find(|c| c.id == chart) else { return };
        if c.cursor.is_none_or(|cursor| bar.time_ms > cursor) {
            return;
        }
        if s.catching > 0 {
            s.held.push((c.symbol.clone(), *bar));
        } else {
            s.account.bar(&c.symbol, bar);
        }
    }

    /// The terminal's details of `symbol` with the replay's prices; the details are kept on the
    /// account too.
    pub fn spec_of(&mut self, tab: TabId, symbol: &str, live: Option<&Spec>) -> Option<Spec> {
        let t = self.tabs.get_mut(&tab)?;
        let s = t.session.as_mut()?;
        let live = live?;
        let spread = t.settings.spread(symbol, live.digits).unwrap_or_else(|| (live.ask - live.bid).max(0.0));
        s.account.set_spec(PaperSpec {
            symbol: live.symbol.clone(),
            digits: live.digits,
            tick_size: live.tick_size,
            tick_value_profit: live.tick_value_profit,
            tick_value_loss: live.tick_value_loss,
            volume_min: live.volume_min,
            volume_max: live.volume_max,
            volume_step: live.volume_step,
            currency_profit: live.currency_profit.clone(),
            spread,
        });
        let q = s.account.quote(symbol)?;
        Some(Spec { bid: q.bid, ask: q.ask, ..live.clone() })
    }

    /// Runs an order the gate made for this tab's session.
    pub fn run(&mut self, tab: TabId, order: PaperOrder) -> Result<TradeResult, String> {
        let s = self.live_mut(tab).filter(|s| s.id == order.session()).ok_or("That replay has ended.")?;
        order.run(&mut s.account)
    }
}

/// The balance after each closed trade, from the starting balance.
pub fn balance_points(start: f64, history: &[ClosedTrade]) -> Vec<f64> {
    let mut sorted: Vec<&ClosedTrade> = history.iter().collect();
    sorted.sort_by_key(|t| t.close_time);
    let mut balance = start;
    std::iter::once(start)
        .chain(sorted.into_iter().map(|t| {
            balance += t.profit;
            balance
        }))
        .collect()
}

/// `values` as points in a 100 × 40 box, and the y of `base` (the starting balance) in it.
pub fn curve_points(values: &[f64], base: f64) -> (Vec<(f64, f64)>, f64) {
    let lo = values.iter().fold(base, |m, v| m.min(*v));
    let hi = values.iter().fold(base, |m, v| m.max(*v));
    let span = if hi - lo == 0.0 { 1.0 } else { hi - lo };
    let y = |v: f64| 3.0 + (hi - v) / span * 34.0;
    let last = values.len().saturating_sub(1).max(1) as f64;
    (values.iter().enumerate().map(|(i, v)| (i as f64 / last * 100.0, y(*v))).collect(), y(base))
}

/// How full a loss-limit meter is: empty (calm), `warn` or `high`.
pub fn meter_level(used: f64) -> &'static str {
    if used >= 0.8 { "high" } else if used >= 0.5 { "warn" } else { "" }
}
