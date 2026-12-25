//! Trading: the trade panel, order bar, chart lines, alerts and guards. Every order goes
//! through the `Gate`; only [`App::dispatch`] hands one on. A tab in replay trades its paper
//! account and nothing else.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;
use zentra_chart::{Arrow, MarkInput, MarkLine, Marks, Part};
use zentra_core::LineStyle;
use zentra_trading::alerts::{Alerts, round_price};
use zentra_trading::events::Watcher;
use zentra_trading::feed::{DealPages, Deal, Feed, POLL_MS, Snapshot, Spec, TICK_POLL_MS, deals_request, snapshot_request};
use zentra_trading::guard::{DayRead, DayTracker, GuardSettings, GuardStore, server_day_start};
use zentra_trading::lines::{self, Change, InitialStops, Level, Overrides, Role};
use zentra_trading::news::Calendar;
use zentra_trading::paper::{self, Side};
use zentra_trading::replay::{ReplayChart, ReplaySettings, Replays};
use zentra_trading::route::{CONFIRM_MS, Context, Dispatch, Failure, Gate, LiveOrder, Op, Outcome, Press, Router, TabId, StrategyTarget};
use zentra_trading::settings::{LineValues, TradeDisplay, is_sound};
use zentra_trading::sizing::{Mode, Sizing};
use zentra_trading::ticket::{self, Edit, Kind, OrderBar, Ticket};

use super::fake::{Fake, FakeFail};
use super::i18n::msg;
use super::persist::TextFile;
use super::{App, ChartKey, sound};
use crate::feed::FeedCommand;
use super::platform_app::Dirs;

const GUARDS_KEY: &str = "zentra-trade-guards";
const DAY_KEY: &str = "zentra-trade-guard-day";
const NEWS_KEY: &str = "zentra-news-calendar";
const ALERTS_KEY: &str = "vela-desktop-price-alerts";
const DISPLAY_KEY: &str = "vela-desktop-trade-display";
const STOPS_KEY: &str = "vela-desktop-initial-stops";
/// The field of a new quick size.
pub const SIZE_FIELD: &str = "size-field";
const SIZING_KEY: &str = "vela-desktop-trade-sizing";

/// How long a line says how an order ended.
const RESULT_MS: i64 = 1_600;
/// How often the closed trades are read again.
const DEALS_MS: i64 = 30_000;
/// Without input for this long, the user is taken to be away.
const AWAY: std::time::Duration = std::time::Duration::from_secs(60);
/// A pointer that moved less than this pressed and did not drag.
const DRAG_PX: f32 = 3.0;

#[derive(Debug, Clone)]
pub enum TradeMsg {
    Poll,
    /// The confirm bar drains.
    Tick,
    Side(Side),
    Pending(bool),
    Sizing(Mode),
    Preset(f64),
    /// The field that adds a quick size: opened or typed in, or closed.
    SizeEdit(Option<String>),
    SaveSize,
    RemoveSize(f64),
    Field(Field, String),
    Submit,
    /// The order bar and the chart's buttons: two presses on the same side.
    Bar(Side),
    /// The shortcuts: a side's lines on the chart, or off it when they are there. Never sends.
    Lines(Side),
    Close(i64),
    Cancel(i64),
    Breakeven(i64),
    CloseTicket,
    AddAlert(f64),
    RemoveAlert(usize),
    Guard(GuardKey, bool),
    GuardValue(GuardKey, String),
    Display(DisplayKey, Value),
    TelegramToken(String),
    /// Tries the bot out: says in the chat that it is connected, or here what is missing.
    TelegramConnect,
    /// The volume was let go: the entry sound is its sample.
    HearVolume,
    ReplayBalance(f64),
    ReplayProp(bool),
    ToggleSection(Section),
    /// Positions (false) or Orders.
    List(bool),
    /// The sizing mode's list.
    SizeMenu(bool),
    ReplayCustom(String),
    /// A symbol's replay spread in points; empty follows the terminal's.
    ReplaySpread(String, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    Size,
    Price,
    Sl,
    Tp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuardKey {
    News,
    DailyLoss,
    StopLoss,
    NoHedge,
    MaxOpen,
    Rate,
}

impl GuardKey {
    pub const ALL: [GuardKey; 6] = [GuardKey::News, GuardKey::DailyLoss, GuardKey::StopLoss, GuardKey::NoHedge, GuardKey::MaxOpen, GuardKey::Rate];

    pub fn on(self, g: &GuardSettings) -> bool {
        match self {
            GuardKey::News => g.news,
            GuardKey::DailyLoss => g.daily_loss,
            GuardKey::StopLoss => g.stop_loss,
            GuardKey::NoHedge => g.no_hedge,
            GuardKey::MaxOpen => g.max_open,
            GuardKey::Rate => g.rate,
        }
    }

    pub fn value(self, g: &GuardSettings) -> Option<f64> {
        match self {
            GuardKey::News => Some(g.news_minutes),
            GuardKey::DailyLoss => Some(g.daily_loss_percent),
            GuardKey::StopLoss => Some(g.max_risk_percent),
            GuardKey::NoHedge => None,
            GuardKey::MaxOpen => Some(g.max_open_count),
            GuardKey::Rate => Some(g.rate_per_minute),
        }
    }

    fn set(self, g: &mut GuardSettings, on: bool) {
        match self {
            GuardKey::News => g.news = on,
            GuardKey::DailyLoss => g.daily_loss = on,
            GuardKey::StopLoss => g.stop_loss = on,
            GuardKey::NoHedge => g.no_hedge = on,
            GuardKey::MaxOpen => g.max_open = on,
            GuardKey::Rate => g.rate = on,
        }
    }

    fn set_value(self, g: &mut GuardSettings, v: f64) {
        match self {
            GuardKey::News => g.news_minutes = v,
            GuardKey::DailyLoss => g.daily_loss_percent = v,
            GuardKey::StopLoss => g.max_risk_percent = v,
            GuardKey::NoHedge => {}
            GuardKey::MaxOpen => g.max_open_count = v,
            GuardKey::Rate => g.rate_per_minute = v,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayKey {
    OrderBar,
    LineValues,
    Sound,
    Volume,
    EntrySound,
    TpSound,
    SlSound,
    Notify,
    ClosedTrades,
    ClosedDays,
    Telegram,
    TelegramChat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Guards,
    More,
    Flags,
    Setup,
    Spread,
}

impl Drag {
    /// The line that follows the pointer: an exit pulled out of a tag is its own line.
    fn moving(&self, buy: bool) -> Option<String> {
        let ticket = self.line.strip_prefix("t:").and_then(|l| l.split_once(':')).map(|l| l.0);
        let exit = match self.part {
            "" => return Some(self.line.clone()),
            "sl+" => "sl",
            "tp+" => "tp",
            // The Buy or Sell box pulls whichever exit lies that way.
            "send" => {
                if (self.price > self.from) == buy { "tp" } else { "sl" }
            }
            _ => return None,
        };
        Some(match ticket {
            Some(ticket) => format!("new:{ticket}:{exit}"),
            None => format!("k:{exit}"),
        })
    }
}

/// Which account a button trades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Venue {
    Offline,
    Real,
    Demo,
    Replay,
}

impl Venue {
    pub fn label(self) -> &'static str {
        match self {
            Venue::Offline => msg("trade.venue.offline", "Not connected"),
            Venue::Real => msg("trade.venue.real", "Real"),
            Venue::Demo => msg("trade.venue.demo", "Demo"),
            Venue::Replay => msg("trade.venue.replay", "Replay"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub text: String,
    pub bad: bool,
    at: i64,
    /// Stays until the result is known.
    keep: bool,
}

pub(super) struct TabTrade {
    num: TabId,
    ticket: Ticket,
    /// The ticket's lines show on the chart.
    open: bool,
    bar: OrderBar,
    typed: BTreeMap<Field, String>,
}

impl TabTrade {
    fn shown(&self) -> bool {
        self.open || self.ticket.one_click
    }
}

/// An order on the wire.
struct Inflight {
    tab: String,
    ticket: Option<i64>,
}

/// A line held by the pointer.
struct Drag {
    key: ChartKey,
    line: String,
    part: &'static str,
    from: f64,
    price: f64,
    moved: bool,
    /// The ticket as it was, when one of its lines is held.
    before: Option<(Ticket, bool)>,
}

struct Files {
    guards: TextFile,
    day: TextFile,
    alerts: TextFile,
    display: TextFile,
    stops: TextFile,
    sizing: TextFile,
    news: TextFile,
}

pub struct Trading {
    pub feed: Feed,
    pub gate: Gate,
    router: Router,
    pub replays: Replays,
    tabs: HashMap<String, TabTrade>,
    next_tab: TabId,
    pub display: TradeDisplay,
    /// `None` when the file could not be read: every guarded order is then refused.
    pub(super) guard_store: Option<GuardStore>,
    pub day: DayTracker,
    calendar: Calendar,
    /// When the calendar is next due; 0 not decided yet.
    news_due: i64,
    /// The fetch under way, on its own thread.
    news_fetch: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    pub alerts: Alerts,
    stops: InitialStops,
    overrides: Overrides,
    /// When each override was answered: a snapshot asked later tells the truth.
    settled: HashMap<i64, i64>,
    watcher: Watcher,
    pub deals: Vec<Deal>,
    pages: Option<(DealPages, i64)>,
    deals_at: i64,
    day_pages: Option<(DealPages, DayRead)>,
    watched: BTreeSet<String>,
    inflight: BTreeMap<u64, Inflight>,
    pub status: HashMap<String, Status>,
    drag: Option<Drag>,
    asked_at: i64,
    day_saved_at: i64,
    pub fake: Option<Fake>,
    /// Replay bars already given to each tab's paper account.
    fed: HashMap<ChartKey, zentra_core::Ohlcv>,
    cursors: HashMap<String, i64>,
    chart_nums: HashMap<ChartKey, u64>,
    pub open_sections: BTreeSet<Section>,
    pub guard_typed: BTreeMap<GuardKey, String>,
    pub list_orders: bool,
    pub size_menu: bool,
    /// What is typed as a new quick size; the sizes can be removed meanwhile.
    pub size_edit: Option<String>,
    /// The typed starting balance of the replay account.
    pub custom_balance: Option<String>,
    files: Files,
    /// Replaces the clock in tests.
    pub now: Option<i64>,
}

fn read(file: &mut TextFile) -> Result<Option<String>, ()> {
    file.read().map_err(|_| ())
}

/// Loads text that a damaged file must not lose: `.bad` keeps the original.
fn load_or_keep<T: Default>(file: &mut TextFile, parse: impl Fn(Option<&str>) -> Result<T, String>) -> T {
    let text = read(file).ok().flatten();
    parse(text.as_deref()).unwrap_or_else(|_| {
        if let Some(text) = &text {
            let _ = file.keep_bad(text);
        }
        T::default()
    })
}

impl Trading {
    /// Whether an order is on the wire without an answer.
    pub(super) fn waiting(&self) -> bool {
        !self.inflight.is_empty()
    }

    /// The ticket whose lines show on a tab's chart.
    pub fn shown_ticket(&self, tab: &str) -> Option<&Ticket> {
        self.tabs.get(tab).filter(|t| t.shown()).map(|t| &t.ticket)
    }

    pub fn new(dirs: &Dirs) -> Trading {
        let file = |key| TextFile::new(dirs.platform.clone(), key);
        let shared = |key| TextFile::new(dirs.root.clone(), key);
        let mut files = Files {
            guards: file(GUARDS_KEY),
            day: file(DAY_KEY),
            news: shared(NEWS_KEY),
            alerts: file(ALERTS_KEY),
            display: shared(DISPLAY_KEY),
            stops: file(STOPS_KEY),
            sizing: file(SIZING_KEY),
        };
        let guard_store = read(&mut files.guards).ok().map(|text| GuardStore::load(text.as_deref()));
        let day = DayTracker::load(read(&mut files.day).ok().flatten().as_deref());
        let calendar = Calendar::from_cache(read(&mut files.news).ok().flatten().as_deref());
        let alerts = load_or_keep(&mut files.alerts, Alerts::load);
        let display = load_or_keep(&mut files.display, TradeDisplay::load);
        let stops = InitialStops::load(read(&mut files.stops).ok().flatten().as_deref());
        Trading {
            feed: Feed::default(),
            gate: Gate::new(),
            router: Router::default(),
            replays: Replays::default(),
            tabs: HashMap::new(),
            next_tab: 0,
            display,
            guard_store,
            day,
            calendar,
            news_due: 0,
            news_fetch: None,
            alerts,
            stops,
            overrides: Overrides::new(),
            settled: HashMap::new(),
            watcher: Watcher::default(),
            deals: Vec::new(),
            pages: None,
            deals_at: 0,
            day_pages: None,
            watched: BTreeSet::new(),
            inflight: BTreeMap::new(),
            status: HashMap::new(),
            drag: None,
            asked_at: 0,
            day_saved_at: 0,
            fake: None,
            fed: HashMap::new(),
            cursors: HashMap::new(),
            chart_nums: HashMap::new(),
            open_sections: BTreeSet::from([Section::Setup]),
            guard_typed: BTreeMap::new(),
            list_orders: false,
            size_menu: false,
            size_edit: None,
            custom_balance: None,
            files,
            now: None,
        }
    }

    /// The reference pictures stop the clock.
    pub fn fixed_clock(&self) -> bool {
        self.now.is_some()
    }

    pub fn has_fake(&self) -> bool {
        self.fake.is_some()
    }

    /// The in-process terminal's answer, in a demo run that has one.
    pub fn fake_read(&mut self, request: &Value) -> Option<Result<Value, String>> {
        self.fake.as_mut().map(|fake| fake.read(request))
    }

    pub fn use_fake(&mut self, fail: Option<FakeFail>) {
        self.fake = Some(Fake::new(fail));
    }

    /// The terminal and clock of `--demo-reference`.
    pub fn use_reference(&mut self) {
        let mut fake = Fake::new(None);
        fake.fixed = true;
        self.fake = Some(fake);
        self.now = Some(super::reference::now());
    }

    pub fn now(&self) -> i64 {
        self.now.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64))
    }

    pub(super) fn tab(&mut self, id: &str) -> &mut TabTrade {
        if !self.tabs.contains_key(id) {
            self.next_tab += 1;
            let sizing = Sizing::load(read(&mut self.files.sizing).ok().flatten().as_deref());
            let tab = TabTrade { num: self.next_tab, ticket: Ticket::new(self.next_tab, sizing), open: false, bar: OrderBar::default(), typed: BTreeMap::new() };
            self.tabs.insert(id.to_string(), tab);
        }
        self.tabs.get_mut(id).expect("just inserted")
    }

    /// The tab's ticket, once it has one.
    pub fn ticket(&self, tab: &str) -> Option<&Ticket> {
        self.tabs.get(tab).map(|t| &t.ticket)
    }

    pub fn typed(&self, tab: &str, field: Field) -> Option<&str> {
        self.tabs.get(tab)?.typed.get(&field).map(String::as_str)
    }

    pub(super) fn num(&self, tab: &str) -> TabId {
        self.tabs.get(tab).map_or(0, |t| t.num)
    }

    /// The confirmation waiting in `tab`, and how much of its time is left.
    pub fn armed(&self, tab: &str) -> Option<(&Op, f32)> {
        let now = self.now();
        self.gate.armed(self.num(tab), now).map(|(op, at)| (op, 1.0 - (now - at) as f32 / CONFIRM_MS as f32))
    }

    pub fn guards(&self, account: &str) -> Option<GuardSettings> {
        self.guard_store.as_ref()?.settings(account)
    }

    pub fn calendar_usable(&self) -> bool {
        self.calendar.usable(self.now()).is_some()
    }

    /// Fetches the calendar once an hour while the news guard is on. Never with the in-process
    /// terminal of a demo run.
    fn refresh_news(&mut self) {
        let now = self.now();
        if let Some(fetch) = &self.news_fetch {
            let Ok(body) = fetch.try_recv() else { return };
            self.news_fetch = None;
            if let Ok(cache) = self.calendar.loaded(body.as_deref().map_err(String::as_str), now) {
                let _ = self.files.news.write(&cache);
            }
            self.news_due = now + self.calendar.next_fetch_ms(now);
        }
        let account = self.feed.snapshot.as_ref().map(|s| s.account.key());
        let guarded = account.and_then(|a| self.guards(&a)).is_some_and(|g| g.news);
        if self.fake.is_some() || !guarded {
            return;
        }
        if self.news_due == 0 {
            self.news_due = now + self.calendar.next_fetch_ms(now);
        }
        if now >= self.news_due {
            let (send, receive) = std::sync::mpsc::channel();
            self.news_fetch = Some(receive);
            std::thread::spawn(move || send.send(super::curl::calendar("curl")));
        }
    }

    /// Sends `text` to the Telegram chat, if that is on. A failure is silent, like the system's
    /// notification.
    fn telegram(&self, text: String) {
        let d = &self.display;
        if !d.telegram || d.telegram_token.is_empty() || self.fake.is_some() {
            return;
        }
        let (token, chat) = (d.telegram_token.clone(), d.telegram_chat.clone());
        std::thread::spawn(move || super::curl::telegram("curl", &token, &chat, &text));
    }

    fn say(&mut self, tab: &str, text: impl Into<String>, bad: bool, keep: bool) {
        let at = self.now();
        self.status.insert(tab.to_string(), Status { text: text.into(), bad, at, keep });
    }

    /// Whether a timer has something to draw.
    pub fn ticking(&self) -> bool {
        let now = self.now();
        self.tabs.values().any(|t| self.gate.armed(t.num, now).is_some()) || self.status.values().any(|s| !s.keep)
    }
}

impl App {
    pub(super) fn trade_connected(&self) -> bool {
        self.platform.trades() && (self.feed_connected || self.trading.fake.is_some())
    }

    fn cell_of(&self, tab: &str) -> Option<&super::Cell> {
        let chart = self.doc.tab(tab)?.workspace.active().id.clone();
        self.cells.get(&(tab.to_string(), chart))
    }

    pub fn symbol_of(&self, tab: &str) -> String {
        self.cell_of(tab).map(|c| c.engine.symbol.ticker.clone()).unwrap_or_default()
    }

    fn in_replay(&self, tab: &str) -> bool {
        self.doc.tab(tab).is_some_and(|t| t.replay.is_some())
    }

    pub fn venue(&self, tab: &str) -> Venue {
        if self.in_replay(tab) {
            return Venue::Replay;
        }
        match &self.trading.feed.snapshot {
            Some(s) if s.account.mode == "demo" => Venue::Demo,
            // A contest or unnamed account may be money: never shown as demo.
            Some(_) => Venue::Real,
            None => Venue::Offline,
        }
    }

    /// The ticket's lines come with the panel, and leave with it unless the ticket was set up.
    pub(super) fn trade_panel_changed(&mut self, was: super::RightPanel) {
        let tab = self.active.0.clone();
        if self.right_panel == super::RightPanel::Trade {
            self.edit_ticket(&tab, |_, _, _| {});
        } else if was == super::RightPanel::Trade {
            self.trading.size_menu = false;
            let entry = self.trading.tab(&tab);
            if !entry.ticket.one_click && !entry.ticket.pending && entry.ticket.sl <= 0.0 && entry.ticket.tp <= 0.0 {
                entry.open = false;
            }
        }
    }

    /// Replay is open but no start bar is picked: the terminal's figures stay on screen.
    fn choosing_start(&self, tab: &str) -> bool {
        self.doc.tab(tab).and_then(|t| t.replay.as_ref()).is_some_and(|r| r.cursor().is_none())
    }

    /// What the screen shows; orders follow [`App::venue`] and [`App::market`].
    pub fn shown_venue(&self, tab: &str) -> Venue {
        if !self.choosing_start(tab) {
            return self.venue(tab);
        }
        match &self.trading.feed.snapshot {
            Some(s) if s.account.mode == "demo" => Venue::Demo,
            Some(_) => Venue::Real,
            None => Venue::Offline,
        }
    }

    pub fn shown_market(&self, tab: &str, symbol: &str) -> (Option<Snapshot>, Option<Spec>) {
        if self.choosing_start(tab) {
            return (self.trading.feed.snapshot.clone(), self.trading.feed.spec_of(symbol, self.trading.now()).cloned());
        }
        self.market(tab, symbol)
    }

    /// The account and symbol details the tab's buttons act on: the paper ones in replay.
    pub fn market(&self, tab: &str, symbol: &str) -> (Option<Snapshot>, Option<Spec>) {
        let t = &self.trading;
        let live = t.feed.spec_of(symbol, t.now()).cloned();
        if !self.in_replay(tab) {
            return (t.feed.snapshot.clone(), live);
        }
        let Some(session) = t.replays.session(t.num(tab)) else { return (None, None) };
        let snapshot = Snapshot::from(&session.account.snapshot());
        let spec = session.account.quote(symbol).and_then(|q| live.map(|s| Spec { bid: q.bid, ask: q.ask, ..s }));
        (Some(snapshot), spec)
    }

    /// Runs `f` with everything the gate judges an order by.
    fn gate_do<R>(&mut self, tab: &str, symbol: &str, f: impl FnOnce(&mut Ticket, &mut OrderBar, &mut Gate, &Context, i64) -> R) -> R {
        let (snapshot, spec) = self.market(tab, symbol);
        let replaying = self.in_replay(tab);
        self.trading.tab(tab);
        let t = &mut self.trading;
        let now = t.now();
        let account = snapshot.as_ref().map(|s| s.account.key()).unwrap_or_default();
        let guards = t.guard_store.as_ref().and_then(|g| g.settings(&account));
        let ctx = Context {
            router: &t.router,
            chart_replaying: replaying,
            snapshot: snapshot.as_ref(),
            spec: spec.as_ref(),
            guards: guards.as_ref(),
            day_ref: t.day.day(&account, now).map(|d| d.0),
            news: t.calendar.usable(now),
            zone: zentra_backend::local_time::offset_ms,
        };
        let entry = t.tabs.get_mut(tab).expect("made above");
        f(&mut entry.ticket, &mut entry.bar, &mut t.gate, &ctx, now)
    }

    /// A live strategy's target, past the same gate, router and guards as a manual order. It
    /// reads the terminal's own account, never a replay's.
    pub(super) fn strategy_order(&mut self, target: StrategyTarget, new_signal: bool) -> Result<LiveOrder, String> {
        let connected = self.trade_connected();
        let t = &mut self.trading;
        let now = t.now();
        let snapshot = t.feed.snapshot.clone().filter(|_| connected);
        let spec = t.feed.spec_of(&target.symbol, now).cloned();
        let account = snapshot.as_ref().map(|s| s.account.key()).unwrap_or_default();
        let guards = t.guard_store.as_ref().and_then(|g| g.settings(&account));
        let ctx = Context {
            router: &t.router,
            chart_replaying: false,
            snapshot: snapshot.as_ref(),
            spec: spec.as_ref(),
            guards: guards.as_ref(),
            day_ref: t.day.day(&account, now).map(|d| d.0),
            news: t.calendar.usable(now),
            zone: zentra_backend::local_time::offset_ms,
        };
        t.gate.strategy(&ctx, target, new_signal, now)
    }

    /// The one place an order leaves the app.
    fn dispatch(&mut self, tab: &str, press: Press) {
        match press {
            Press::Armed => {
                self.trading.status.remove(tab);
            }
            Press::Ignored => {}
            Press::Refused(why) => self.trading.say(tab, why, true, false),
            Press::Send(Dispatch::Paper(order)) => {
                let num = self.trading.num(tab);
                match self.trading.replays.run(num, order) {
                    Ok(_) => {
                        self.trading.say(tab, msg("trade.sent", "✓ Sent"), false, false);
                        self.after_sent(tab);
                    }
                    Err(why) => self.trading.say(tab, why, true, false),
                }
            }
            Press::Send(Dispatch::Live(order)) => self.send_live(tab, order),
        }
    }

    /// Whether an order may leave the app. Asked right before each send, whatever is on screen.
    pub fn may_trade(&self) -> bool {
        self.platform.trades() && !self.switching
    }

    pub(super) fn no_trading(&self) -> Failure {
        Failure { code: "trading-disabled".into(), message: msg("trade.platform", "Trading is not available on this platform. Nothing was sent.").into() }
    }

    fn send_live(&mut self, tab: &str, order: LiveOrder) {
        let id = order.id();
        let ticket = match order.op() {
            Op::Close { ticket } | Op::Cancel { ticket } | Op::Modify { ticket, .. } => Some(*ticket),
            // A strategy's target goes out through ZentraAlgo, never through a ticket.
            Op::Place { .. } | Op::Target(_) => None,
        };
        self.trading.inflight.insert(id, Inflight { tab: tab.to_string(), ticket });
        self.trading.say(tab, msg("trade.sending", "Sending…"), false, true);
        if !self.may_trade() {
            return self.order_result(id, Err(self.no_trading()));
        }
        // Another account signed in since the order was confirmed: nothing is sent.
        let same = self.trading.feed.snapshot.as_ref().is_some_and(|s| s.account.key() == order.account());
        let unsent = |message: &str| Err(Failure { code: "trading-disabled".into(), message: message.into() });
        if !same {
            self.order_result(id, unsent(msg("trade.account_changed", "The account changed. Nothing was sent.")));
        } else if let Some(fake) = &mut self.trading.fake {
            let result = fake.trade(order.into_request());
            self.order_result(id, result);
            self.poll_trading();
        } else if let Some(tx) = &self.feed_tx {
            if tx.send(FeedCommand::Trade(order)).is_err() {
                self.order_result(id, unsent(msg("trade.not_connected", "MetaTrader 5 is not connected. Nothing was sent.")));
            }
        } else {
            self.order_result(id, unsent(msg("trade.not_connected", "MetaTrader 5 is not connected. Nothing was sent.")));
        }
    }

    pub(super) fn order_result(&mut self, id: u64, result: Result<Value, Failure>) {
        let now = self.trading.now();
        let outcome = self.trading.gate.result(id, result.as_ref(), now);
        let Some(order) = self.trading.inflight.remove(&id) else { return };
        match outcome {
            Some(Outcome::Done { .. }) => {
                if let Some(ticket) = order.ticket {
                    self.trading.settled.insert(ticket, now);
                }
                self.trading.say(&order.tab, msg("trade.sent", "✓ Sent"), false, false);
                self.after_sent(&order.tab);
            }
            Some(Outcome::Refused(why)) => {
                // The line goes back where the broker still has it.
                if let Some(ticket) = order.ticket {
                    self.trading.overrides.remove(&ticket);
                }
                let text = format!("{}: {why}", msg("trade.rejected", "✕ Rejected"));
                self.trading.say(&order.tab, text.clone(), true, false);
                self.notice = Some(text);
            }
            Some(Outcome::Unknown(why)) => {
                if let Some(ticket) = order.ticket {
                    self.trading.overrides.remove(&ticket);
                }
                let text = format!(
                    "{}: {why} {}",
                    msg("trade.unknown", "Status unknown"),
                    msg("trade.unknown.check", "It may still have gone through: check Positions and Orders before you retry.")
                );
                self.trading.say(&order.tab, text.clone(), true, true);
                self.notice = Some(text);
            }
            None => {}
        }
    }

    /// The terminal went away: nothing on the wire will be answered.
    pub(super) fn orders_lost(&mut self) {
        let ids: Vec<u64> = self.trading.inflight.keys().copied().collect();
        for id in ids {
            let why = Failure { code: "bridge-offline".into(), message: msg("trade.lost", "The connection to MetaTrader 5 was lost.").into() };
            self.order_result(id, Err(why));
        }
        self.trading.overrides.clear();
        self.trading.feed.poll(false);
        self.trading.watched.clear();
        self.trading.pages = None;
        self.trading.day_pages = None;
    }

    /// The ticket of a sent order starts over.
    fn after_sent(&mut self, tab: &str) {
        let symbol = self.symbol_of(tab);
        let entry = self.trading.tab(tab);
        entry.open = false;
        entry.typed.clear();
        entry.ticket.fresh(&symbol);
        entry.bar.reset();
    }

    /// The price moved: bid, ask and open profit follow it, faster than the timer asks.
    /// With nobody at the computer the timer is enough.
    pub(super) fn poll_on_tick(&mut self) {
        if self.last_input.elapsed() < AWAY && self.trading.now() - self.trading.asked_at >= TICK_POLL_MS {
            self.poll_trading();
        }
    }

    pub(super) fn poll_trading(&mut self) {
        if !self.trade_connected() {
            return;
        }
        let mut symbols: BTreeSet<String> = self.visible_charts().iter().filter_map(|k| self.cells.get(k)).map(|c| c.engine.symbol.ticker.clone()).collect();
        symbols.extend(self.strategies.symbols());
        for gone in self.trading.watched.difference(&symbols) {
            self.trading.feed.unwatch(gone);
        }
        for new in symbols.difference(&self.trading.watched) {
            self.trading.feed.watch(new);
        }
        self.trading.watched = symbols;
        let shown = self.visible_charts();
        if let Some(fake) = &mut self.trading.fake {
            // One chart per symbol: the first on screen sets the price.
            let mut priced = BTreeSet::new();
            for key in shown {
                let Some(cell) = self.cells.get(&key).filter(|c| c.full.is_none()) else { continue };
                if let Some(bar) = cell.engine.series.bars().last()
                    && priced.insert(cell.engine.symbol.ticker.clone())
                {
                    fake.watch(&cell.engine.symbol.ticker, bar.time_ms, bar.close);
                }
            }
        }
        self.trading.refresh_news();
        let asked = self.trading.feed.poll(true);
        if asked.is_empty() {
            return;
        }
        let requests: Vec<Value> = asked.iter().map(|s| snapshot_request(0, s)).collect();
        self.trading.asked_at = self.trading.now();
        if let Some(fake) = &mut self.trading.fake {
            let replies: Vec<Result<Value, String>> = requests.iter().map(|r| fake.read(r)).collect();
            self.snapshot_replies(replies);
        } else {
            self.send(FeedCommand::Snapshot(requests));
        }
        self.read_deals();
    }

    pub(super) fn snapshot_replies(&mut self, replies: Vec<Result<Value, String>>) {
        let now = self.trading.now();
        let asked = self.trading.asked_at;
        let again = self.trading.feed.replies(&replies, now);
        if let Some(snapshot) = self.trading.feed.snapshot.clone() {
            for resolved in self.trading.gate.snapshot_seen(&snapshot, asked) {
                let text = if resolved.happened {
                    msg("trade.resolved.done", "The order with an unknown result went through.")
                } else {
                    msg("trade.resolved.not", "The order with an unknown result did not go through.")
                };
                self.notice = Some(text.into());
                self.trading.status.retain(|_, s| !s.keep);
            }
            // An answered change is what the broker says from the next snapshot on.
            let done: Vec<i64> = self.trading.settled.iter().filter(|(_, at)| asked >= **at).map(|(t, _)| *t).collect();
            for ticket in done {
                self.trading.settled.remove(&ticket);
                self.trading.overrides.remove(&ticket);
            }
            let (fill, notices) = self.trading.watcher.next(Some(&snapshot));
            let display = &self.trading.display;
            if !self.demo {
                if let Some(kind) = fill.filter(|_| display.sound) {
                    use zentra_trading::events::FillKind;
                    let id = match kind {
                        FillKind::Entry => &display.entry_sound,
                        FillKind::Tp => &display.tp_sound,
                        FillKind::Sl => &display.sl_sound,
                    };
                    sound::play(id, display.volume);
                }
                for n in &notices {
                    let account = zentra_trading::telegram::account_text(&snapshot.account);
                    self.trading.telegram(format!("{}\n{}\n\n{account}", n.title, n.body));
                }
                let display = &self.trading.display;
                if display.notify {
                    for n in &notices {
                        sound::notify(&n.title, &n.body);
                    }
                    self.attention |= !notices.is_empty();
                }
            }
            if fill.is_some() {
                self.trading.deals_at = 0;
            }
            if let Some(read) = self.trading.day.track(&snapshot, self.midnight(), now) {
                self.trading.day_pages = Some((DealPages::default(), read));
                let from = self.trading.day_pages.as_ref().map_or(0, |d| d.1.from);
                self.ask_deals(true, from, 0);
            }
            // Snapshots come many times a second; the disk is spared.
            if now - self.trading.day_saved_at >= POLL_MS {
                self.trading.day_saved_at = now;
                let _ = self.trading.files.day.write(&self.trading.day.save());
            }
        }
        if again {
            self.poll_trading();
        }
    }

    /// When the user's own day began, the one the Journal counts by.
    pub(crate) fn midnight(&self) -> i64 {
        const DAY: i64 = 86_400_000;
        let (now, zone) = (self.trading.now(), self.journal_zone());
        let day = (now + zone(now)).div_euclid(DAY) * DAY;
        day - zone(day - zone(now))
    }

    fn ask_deals(&mut self, day: bool, from: i64, offset: usize) {
        let request = deals_request(0, from, offset);
        if let Some(fake) = &mut self.trading.fake {
            let reply = fake.read(&request);
            self.deals_reply(day, reply);
        } else {
            self.send(FeedCommand::Deals { day, request });
        }
    }

    fn read_deals(&mut self) {
        let now = self.trading.now();
        if !self.trading.display.closed_trades || self.trading.pages.is_some() || now - self.trading.deals_at < DEALS_MS {
            return;
        }
        self.trading.deals_at = now;
        let from = server_day_start(now) - i64::from(self.trading.display.closed_trades_days - 1) * 86_400_000;
        // The demo trades are dated like the demo bars.
        let from = if self.trading.fake.is_some() { 0 } else { from };
        self.trading.pages = Some((DealPages::default(), from));
        self.ask_deals(false, from, 0);
    }

    pub(super) fn deals_reply(&mut self, day: bool, reply: Result<Value, String>) {
        let now = self.trading.now();
        if day {
            let Some((mut pages, read)) = self.trading.day_pages.take() else { return };
            match reply.and_then(|data| pages.add(&data)) {
                Ok(Some(offset)) => {
                    let from = read.from;
                    self.trading.day_pages = Some((pages, read));
                    self.ask_deals(true, from, offset);
                }
                Ok(None) => self.trading.day.read(&read, Ok(&pages.deals), now),
                Err(e) => self.trading.day.read(&read, Err(&e), now),
            }
            return;
        }
        let Some((mut pages, from)) = self.trading.pages.take() else { return };
        match reply.and_then(|data| pages.add(&data)) {
            Ok(Some(offset)) => {
                self.trading.pages = Some((pages, from));
                self.ask_deals(false, from, offset);
            }
            Ok(None) => self.trading.deals = pages.deals,
            Err(_) => {}
        }
    }

    /// Alerts watch the live price only.
    pub fn alert_tick(&mut self, symbol: &str, close: f64) {
        let fired = self.trading.alerts.tick(symbol, close, false);
        if fired.is_empty() {
            return;
        }
        for price in fired {
            let text = format!("{symbol} {} {price}", msg("alert.reached", "reached"));
            if self.trading.display.notify && !self.demo {
                sound::notify("Zentra", &text);
                self.attention = true;
            }
            if !self.demo {
                self.trading.telegram(text.clone());
            }
            self.notice = Some(text);
        }
        let _ = self.save_alerts();
    }

    pub(super) fn save_alerts(&self) -> Result<(), String> {
        self.trading.files.alerts.write(&self.trading.alerts.save())
    }

    fn replay_charts(&self, tab: &str) -> Vec<(ChartKey, ReplayChart)> {
        self.cells
            .iter()
            .filter(|(k, _)| k.0 == tab)
            .map(|(k, c)| {
                let id = self.trading.chart_nums.get(k).copied().unwrap_or(0);
                let cursor = c.full.as_ref().and_then(|_| c.engine.series.bars().last()).map(|b| b.time_ms);
                (k.clone(), ReplayChart { id, symbol: c.engine.symbol.ticker.clone(), timeframe: c.engine.timeframe.clone(), cursor })
            })
            .collect()
    }

    /// Follows each tab's replay: the router first, so that no button can reach the real
    /// account, then the paper account's bars.
    pub(super) fn sync_replay_trading(&mut self) {
        let tabs: Vec<(String, Option<Option<i64>>)> = self
            .doc
            .windows
            .iter()
            .flat_map(|w| w.tabs.iter())
            .map(|t| (t.id.clone(), t.replay.as_ref().map(|r| r.cursor())))
            .collect();
        for key in self.cells.keys() {
            let next = self.trading.chart_nums.len() as u64 + 1;
            self.trading.chart_nums.entry(key.clone()).or_insert(next);
        }
        for (tab, replay) in tabs {
            let num = self.trading.tab(&tab).num;
            let Some(Some(cursor)) = replay else {
                if self.trading.cursors.remove(&tab).is_some() {
                    self.trading.replays.ended(num, &mut self.trading.router);
                    self.trading.fed.retain(|k, _| k.0 != tab);
                    self.trading.gate.disarm(num);
                }
                continue;
            };
            let charts = self.replay_charts(&tab);
            let list: Vec<ReplayChart> = charts.iter().map(|c| c.1.clone()).collect();
            if self.trading.cursors.insert(tab.clone(), cursor).is_none() {
                self.trading.gate.disarm(num);
                let (fetches, notice) = self.trading.replays.started(num, &mut self.trading.router, &list);
                if notice.is_some() {
                    self.notice = Some(msg("trade.replay.over", "The demo account starts over from the new replay position.").into());
                }
                // Symbol details come from the live account; without them replay cannot trade.
                for chart in &list {
                    let live = self.trading.feed.spec_of(&chart.symbol, self.trading.now()).cloned();
                    self.trading.replays.spec_of(num, &chart.symbol, live.as_ref());
                }
                for fetch in fetches {
                    if let Some((key, _)) = charts.iter().find(|c| c.1.id == fetch.chart) {
                        let bars: Vec<zentra_core::Ohlcv> =
                            self.cells[key].engine.series.bars().iter().filter(|b| fetch.from.is_none_or(|f| b.time_ms >= f)).copied().collect();
                        self.trading.replays.fetched(num, &fetch, &bars);
                        if let Some(last) = bars.last() {
                            self.trading.fed.insert(key.clone(), *last);
                        }
                    }
                }
                continue;
            }
            for chart in &list {
                let live = self.trading.feed.spec_of(&chart.symbol, self.trading.now()).cloned();
                self.trading.replays.spec_of(num, &chart.symbol, live.as_ref());
            }
            for (key, chart) in &charts {
                let bars = self.cells[key].engine.series.bars();
                let seen = self.trading.fed.get(key).copied();
                let from = seen.map_or(bars.len().saturating_sub(1), |s| bars.partition_point(|b| b.time_ms < s.time_ms));
                // The newest bar as it stands, not as its glide shows it.
                let settled = self.cells[key].settled();
                let fresh = bars[from..].iter().map(|b| settled.filter(|s| s.time_ms == b.time_ms).unwrap_or(*b)).collect::<Vec<_>>();
                for bar in fresh {
                    if seen != Some(bar) {
                        self.trading.replays.bar(num, chart.id, &list, &bar);
                        self.trading.fed.insert(key.clone(), bar);
                    }
                }
            }
        }
    }

    /// A new start bar was picked: the demo account starts over.
    pub(super) fn replay_restarted(&mut self, tab: &str) {
        let num = self.trading.tab(tab).num;
        self.trading.replays.restart(num);
        self.trading.cursors.remove(tab);
        self.trading.fed.retain(|k, _| k.0 != tab);
    }

    fn save_sizing(&mut self, tab: &str) {
        let text = self.trading.tab(tab).ticket.sizing.save();
        let _ = self.trading.files.sizing.write(&text);
    }

    pub fn save_display(&mut self) {
        let _ = self.trading.files.display.write(&self.trading.display.save());
    }

    fn edit_ticket(&mut self, tab: &str, edit: impl FnOnce(&mut Ticket, Option<&Spec>, Option<&Snapshot>)) {
        let symbol = self.symbol_of(tab);
        let (snapshot, spec) = self.market(tab, &symbol);
        let entry = self.trading.tab(tab);
        let num = entry.num;
        entry.ticket.on_symbol(&symbol);
        entry.open = true;
        edit(&mut entry.ticket, spec.as_ref(), snapshot.as_ref());
        if let Some(spec) = &spec {
            entry.ticket.seed(spec);
        }
        // A changed order needs its two presses again.
        self.trading.gate.disarm(num);
        self.trading.status.remove(tab);
    }

    /// A position drawing's figures on the order ticket. Nothing is sent.
    pub(super) fn fill_ticket(&mut self, long: bool, entry: f64, stop: f64, target: f64) {
        let tab = self.active.0.clone();
        let side = if long { Side::Buy } else { Side::Sell };
        self.edit_ticket(&tab, |t, spec, _| {
            if let Some(spec) = spec {
                t.fill_from_drawing(side, entry, stop, target, spec);
            }
        });
        self.right_panel = super::RightPanel::Trade;
    }

    /// Escape takes the order bar's or a shortcut's ticket off the chart; one set up in the panel stays.
    pub(super) fn dismiss_ticket(&mut self) {
        let tab = self.active.0.clone();
        let entry = self.trading.tab(&tab);
        if entry.shown() && entry.bar.owns_ticket() {
            self.update_trade(TradeMsg::CloseTicket);
        }
    }

    pub(super) fn update_trade(&mut self, m: TradeMsg) {
        let tab = self.active.0.clone();
        let symbol = self.symbol_of(&tab);
        match m {
            TradeMsg::Poll => self.poll_trading(),
            TradeMsg::Tick => {
                let now = self.trading.now();
                self.trading.status.retain(|_, s| s.keep || now - s.at < RESULT_MS);
            }
            TradeMsg::Side(side) => self.edit_ticket(&tab, |t, spec, snapshot| t.set_side(side, spec, snapshot)),
            TradeMsg::Pending(pending) => {
                self.trading.tab(&tab).typed.remove(&Field::Price);
                self.edit_ticket(&tab, |t, _, _| t.set_pending(pending));
            }
            TradeMsg::Sizing(mode) => {
                self.trading.size_menu = false;
                self.trading.tab(&tab).typed.remove(&Field::Size);
                self.edit_ticket(&tab, |t, _, _| t.sizing.mode = mode);
                self.save_sizing(&tab);
            }
            TradeMsg::Preset(value) => {
                self.trading.tab(&tab).typed.remove(&Field::Size);
                self.edit_ticket(&tab, |t, _, _| t.set_size(value));
                self.save_sizing(&tab);
            }
            TradeMsg::SizeEdit(text) => self.trading.size_edit = text,
            TradeMsg::SaveSize => {
                let Some(text) = self.trading.size_edit.take() else { return };
                let Some(value) = text.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok() else { return };
                let mode = self.trading.tab(&tab).ticket.sizing.mode;
                if self.trading.display.add_size(mode, value) {
                    self.save_display();
                    self.update_trade(TradeMsg::Preset(value));
                }
            }
            TradeMsg::RemoveSize(value) => {
                let mode = self.trading.tab(&tab).ticket.sizing.mode;
                self.trading.display.remove_size(mode, value);
                self.save_display();
            }
            TradeMsg::Field(field, text) => {
                let value = text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
                let exit = if text.trim().is_empty() { Some(None) } else { value.map(Some) };
                self.edit_ticket(&tab, |t, spec, snapshot| match field {
                    Field::Size => t.set_size(value.unwrap_or(0.0)),
                    Field::Price => t.edit(&Edit { price: value, ..Default::default() }, spec, snapshot),
                    Field::Sl => t.edit(&Edit { sl: exit, ..Default::default() }, spec, snapshot),
                    Field::Tp => t.edit(&Edit { tp: exit, ..Default::default() }, spec, snapshot),
                });
                self.trading.tab(&tab).typed.insert(field, text);
                if field == Field::Size {
                    self.save_sizing(&tab);
                }
            }
            TradeMsg::Submit | TradeMsg::Bar(_) if self.doc.tab(&tab).and_then(|t| t.replay.as_ref()).is_some_and(|r| r.cursor().is_none()) => {
                self.trading.say(&tab, msg("replay.pick_first", "Pick a start bar first."), true, false);
            }
            TradeMsg::Submit => {
                self.trading.tab(&tab).ticket.on_symbol(&symbol);
                self.trading.tab(&tab).open = true;
                let symbol = self.trading.tab(&tab).ticket.symbol.clone();
                let press = self.gate_do(&tab, &symbol, |ticket, _, gate, ctx, now| ticket.place(gate, ctx, now, false));
                self.dispatch(&tab, press);
            }
            TradeMsg::Bar(side) => {
                let open = self.trading.tab(&tab).open;
                let press = self.gate_do(&tab, &symbol, |ticket, bar, gate, ctx, now| {
                    bar.press(side, &symbol, open, ticket, gate, ctx, now, false)
                });
                self.trading.tab(&tab).open = true;
                match press {
                    Some(press) => self.dispatch(&tab, press),
                    None => self.trading.say(&tab, msg("trade.set_sl", "Set an SL to size by risk."), true, false),
                }
            }
            TradeMsg::Lines(side) => {
                let busy = self.trading.inflight.values().any(|i| i.tab == tab);
                if busy || self.tool_of(&tab).is_some() || self.market(&tab, &symbol).1.is_none() {
                    return;
                }
                let entry = self.trading.tab(&tab);
                if entry.shown() && entry.ticket.symbol == symbol && entry.ticket.side == side {
                    return self.update_trade(TradeMsg::CloseTicket);
                }
                let num = entry.num;
                entry.bar.show(side, &symbol, &mut entry.ticket);
                entry.typed.clear();
                entry.open = true;
                self.trading.gate.disarm(num);
                self.trading.status.remove(&tab);
            }
            TradeMsg::Close(ticket) | TradeMsg::Cancel(ticket) => {
                let op = if matches!(m, TradeMsg::Close(_)) { Op::Close { ticket } } else { Op::Cancel { ticket } };
                let num = self.trading.tab(&tab).num;
                let press = self.gate_do(&tab, &symbol, |_, _, gate, ctx, now| gate.press(ctx, num, op, now, false));
                self.dispatch(&tab, press);
            }
            TradeMsg::Breakeven(ticket) => {
                let (snapshot, spec) = self.market(&tab, &symbol);
                let Some(level) = lines::trade_levels(snapshot.as_ref(), &symbol, &self.trading.overrides).into_iter().find(|l| l.ticket == ticket && l.role == Role::Entry) else { return };
                let tick = spec.map_or(0.0, |s| s.tick_size);
                let initial = self.trading.stops.get(ticket, level.side, level.entry, level.sl);
                let price = lines::breakeven_price(level.side, level.entry, initial, tick, level.digits);
                let change = lines::move_level(&level, Role::Sl, price);
                let num = self.trading.tab(&tab).num;
                let op = Op::from(&change);
                let press = self.gate_do(&tab, &symbol, |_, _, gate, ctx, now| gate.press(ctx, num, op, now, false));
                self.dispatch(&tab, press);
            }
            TradeMsg::CloseTicket => {
                let entry = self.trading.tab(&tab);
                let num = entry.num;
                entry.open = false;
                entry.typed.clear();
                entry.bar.reset();
                entry.ticket.fresh(&symbol);
                self.trading.gate.disarm(num);
                self.trading.status.remove(&tab);
            }
            TradeMsg::AddAlert(price) => {
                self.menu = None;
                let digits = Some(self.engine.symbol.price_precision);
                if self.trading.alerts.add(&symbol, round_price(price, digits)) {
                    let _ = self.save_alerts();
                }
            }
            TradeMsg::RemoveAlert(index) => {
                self.trading.alerts.remove(index);
                let _ = self.save_alerts();
            }
            TradeMsg::Guard(key, on) => self.edit_guards(|g| key.set(g, on)),
            TradeMsg::GuardValue(key, text) => {
                if let Some(v) = text.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0) {
                    self.edit_guards(|g| key.set_value(g, v));
                }
                self.trading.guard_typed.insert(key, text);
            }
            TradeMsg::Display(key, value) => self.set_display(key, value),
            TradeMsg::TelegramToken(token) => {
                self.trading.display.set_token(&token);
                self.save_display();
            }
            TradeMsg::TelegramConnect => self.connect_telegram(),
            TradeMsg::HearVolume => {
                if !self.demo {
                    sound::play(&self.trading.display.entry_sound, self.trading.display.volume);
                }
            }
            TradeMsg::ReplayBalance(balance) => {
                self.trading.custom_balance = None;
                self.replay_settings(&tab, |s| {
                    s.set_balance(balance);
                });
            }
            TradeMsg::ReplayCustom(typed) => {
                let value = typed.trim().parse::<f64>().ok();
                self.trading.custom_balance = Some(typed);
                if let Some(value) = value {
                    self.replay_settings(&tab, |s| {
                        s.set_balance(value);
                    });
                }
            }
            TradeMsg::ReplaySpread(symbol, typed) => self.replay_settings(&tab, |s| {
                let symbol = symbol.to_uppercase();
                match typed.trim().parse::<u32>() {
                    Ok(points) => {
                        s.spreads.insert(symbol, points);
                    }
                    Err(_) if typed.trim().is_empty() => {
                        s.spreads.remove(&symbol);
                    }
                    Err(_) => {}
                }
            }),
            TradeMsg::List(orders) => self.trading.list_orders = orders,
            TradeMsg::SizeMenu(open) => self.trading.size_menu = open,
            TradeMsg::ReplayProp(on) => self.replay_settings(&tab, |s| s.prop = on),
            TradeMsg::ToggleSection(section) => {
                if !self.trading.open_sections.remove(&section) {
                    self.trading.open_sections.insert(section);
                }
            }
        }
    }

    pub fn replay_session(&self, tab: &str) -> Option<&zentra_trading::replay::Session> {
        self.trading.replays.session(self.trading.num(tab))
    }

    pub fn replay_spread(&self, tab: &str, symbol: &str) -> Option<u32> {
        self.trading.replays.settings(self.trading.num(tab)).spreads.get(&symbol.to_uppercase()).copied()
    }

    /// The symbols the tab charts.
    pub fn tab_symbols(&self, tab: &str) -> Vec<String> {
        let symbols: BTreeSet<String> = self.cells.iter().filter(|(k, _)| k.0 == tab).map(|(_, c)| c.engine.symbol.ticker.to_uppercase()).collect();
        symbols.into_iter().collect()
    }

    /// Starting balance and prop rules of the tab's replay account.
    pub fn replay_settings_of(&self, tab: &str) -> (f64, bool) {
        let s = self.trading.replays.settings(self.trading.num(tab));
        (s.balance, s.prop)
    }

    fn replay_settings(&mut self, tab: &str, edit: impl FnOnce(&mut ReplaySettings)) {
        let num = self.trading.tab(tab).num;
        let mut settings = self.trading.replays.settings(num);
        edit(&mut settings);
        let list: Vec<ReplayChart> = self.replay_charts(tab).into_iter().map(|c| c.1).collect();
        self.trading.replays.set_settings(num, settings, &mut self.trading.router, &list);
        for chart in &list {
            let live = self.trading.feed.spec_of(&chart.symbol, self.trading.now()).cloned();
            self.trading.replays.spec_of(num, &chart.symbol, live.as_ref());
        }
        self.trading.fed.retain(|k, _| k.0 != tab);
    }

    fn edit_guards(&mut self, edit: impl FnOnce(&mut GuardSettings)) {
        let Some(account) = self.trading.feed.snapshot.as_ref().map(|s| s.account.key()) else { return };
        let Some(store) = &mut self.trading.guard_store else { return };
        let Some(mut settings) = store.settings(&account) else { return };
        edit(&mut settings);
        if let Some(text) = store.save(&account, &settings)
            && let Err(e) = self.trading.files.guards.write(&text)
        {
            self.last_error = Some(e);
        }
    }

    fn connect_telegram(&self) {
        let d = &self.trading.display;
        if !d.telegram || self.demo || self.trading.fake.is_some() {
            return;
        }
        let failed = msg("telegram.failed", "Telegram not connected");
        if !zentra_trading::telegram::token_ok(&d.telegram_token) {
            sound::notify(failed, msg("telegram.token", "Enter the token @BotFather gave your bot."));
            return;
        }
        let (token, chat) = (d.telegram_token.clone(), d.telegram_chat.clone());
        let hello = msg("telegram.hello", "Zentra is connected: trade and price alert notifications arrive here.");
        std::thread::spawn(move || {
            if let Err(why) = super::curl::telegram("curl", &token, &chat, hello) {
                sound::notify(failed, &why);
            }
        });
    }

    fn set_display(&mut self, key: DisplayKey, value: Value) {
        let d = &mut self.trading.display;
        let on = value.as_bool().unwrap_or(false);
        let text = value.as_str().unwrap_or_default();
        match key {
            DisplayKey::OrderBar => d.one_click = on,
            DisplayKey::LineValues => {
                d.line_values = match text {
                    "r" => LineValues::R,
                    "percent" => LineValues::Percent,
                    _ => LineValues::Money,
                }
            }
            DisplayKey::Sound => d.sound = on,
            DisplayKey::Volume => d.volume = value.as_f64().unwrap_or(d.volume).clamp(0.0, 100.0),
            DisplayKey::EntrySound if is_sound(text) => d.entry_sound = text.into(),
            DisplayKey::TpSound if is_sound(text) => d.tp_sound = text.into(),
            DisplayKey::SlSound if is_sound(text) => d.sl_sound = text.into(),
            DisplayKey::EntrySound | DisplayKey::TpSound | DisplayKey::SlSound => {}
            DisplayKey::Notify => d.notify = on,
            DisplayKey::ClosedTrades => d.closed_trades = on,
            DisplayKey::ClosedDays => d.closed_trades_days = value.as_u64().unwrap_or(7) as u32,
            DisplayKey::Telegram => d.telegram = on,
            DisplayKey::TelegramChat => d.telegram_chat = text.into(),
        }
        if matches!(key, DisplayKey::ClosedDays | DisplayKey::ClosedTrades) {
            self.trading.deals_at = 0;
        }
        if key == DisplayKey::Telegram && on {
            self.connect_telegram();
        }
        if !self.demo {
            // Hearing it is how a sound and its volume are chosen.
            if let DisplayKey::EntrySound | DisplayKey::TpSound | DisplayKey::SlSound = key {
                sound::play(text, self.trading.display.volume);
            }
        }
        self.save_display();
    }

    /// The trading lines of one chart.
    fn marks_of(&mut self, key: &ChartKey) -> Marks {
        let Some(cell) = self.cells.get(key) else { return Marks::default() };
        let p = cell.view_state.ui;
        let symbol = cell.engine.symbol.ticker.clone();
        let digits = cell.engine.symbol.price_precision;
        let replaying = self.in_replay(&key.0);
        let (snapshot, spec) = self.shown_market(&key.0, &symbol);
        let buy = self.trading.ticket(&key.0).is_none_or(|t| t.side == Side::Buy);
        let drag = self.trading.drag.as_ref().filter(|d| &d.key == key && d.moved).and_then(|d| Some((d.moving(buy)?, d.price)));
        let armed = self.trading.armed(&key.0).map(|(op, left)| (op.clone(), left));
        let part = |id: &'static str, text: String| Part { id, text, ..Part::default() };
        let filled = |text: String| Part { text, filled: true, ..Part::default() };
        let confirm = |id: &'static str, text: &str, question: &str, is: bool| {
            if is { Part { id, text: question.into(), armed: true, ..Part::default() } } else { part(id, text.into()) }
        };
        let tip_of = |price: f64| format!("{} {}", msg("trade.price", "Price"), zentra_journal::format::format_price(price, digits as usize));
        let mut marks = Marks::default();

        // What is open and waiting at the broker, or on the replay account.
        let mode = self.trading.display.line_values;
        let t = &mut self.trading;
        let mut levels: Vec<Level> = lines::trade_levels(snapshot.as_ref(), &symbol, &t.overrides);
        // The other tags of a trade count from the line that is dragged.
        if let Some((line, price)) = &drag
            && let Some((ticket, role)) = levels.iter().find(|l| *line == format!("t:{}", l.key())).map(|l| (l.ticket, l.role))
        {
            for l in levels.iter_mut().filter(|l| l.ticket == ticket) {
                match role {
                    Role::Entry => l.entry = *price,
                    Role::Sl => l.sl = *price,
                    Role::Tp => l.tp = *price,
                }
                if l.role == role {
                    l.price = *price;
                }
            }
        }
        for level in &levels {
            let line = level.key();
            let color = match level.role {
                Role::Sl => p.down_text,
                Role::Tp => p.up_text,
                Role::Entry if level.side == Side::Buy => p.order(),
                Role::Entry => p.down_text,
            };
            let price = level.price;
            let name = match level.role {
                Role::Sl => "SL",
                Role::Tp => "TP",
                Role::Entry => "",
            };
            let text = match (level.role, order_kind(&level.kind)) {
                (Role::Entry, Some(kind)) => kind.to_string(),
                _ => lines::tag_text(level, level.entry, &symbol, spec.as_ref(), mode, &mut t.stops),
            };
            let mut parts = vec![part("", text)];
            if level.role != Role::Entry {
                parts.insert(0, filled(name.into()));
            }
            if level.role == Role::Entry {
                // Side, size, then the kind of order or what the position is worth.
                parts.insert(0, part("", level.volume.to_string()));
                parts.insert(0, filled(side_word(level.side).into()));
                let missing = [(level.tp, "tp+", "TP", p.up_text), (level.sl, "sl+", "SL", p.down_text)].into_iter().filter(|m| m.0 <= 0.0);
                parts.splice(0..0, missing.map(|(_, id, label, color)| Part { solid: Some((color, color)), ..part(id, label.into()) }));
                if !level.pending {
                    let be = matches!(&armed, Some((Op::Modify { ticket, .. }, _)) if *ticket == level.ticket);
                    parts.push(confirm("be", "BE", "BE?", be));
                }
            }
            let waiting = matches!(&armed, Some((Op::Close { ticket } | Op::Cancel { ticket }, _)) if *ticket == level.ticket) && level.role == Role::Entry;
            let question = if level.pending { msg("trade.line.cancel", "Cancel?") } else { msg("trade.line.close", "Close?") };
            let question = if level.role == Role::Entry { question } else { msg("trade.line.remove", "Remove?") };
            parts.push(confirm("x", "×", question, waiting));
            let style = match (level.role, level.pending) {
                (Role::Entry, false) => LineStyle::Solid,
                (Role::Entry, true) => LineStyle::Dashed,
                _ => LineStyle::Dotted,
            };
            let drag_it = level.role != Role::Entry || level.pending;
            let tip = drag.as_ref().filter(|d| d.0 == format!("t:{line}")).map(|d| tip_of(d.1));
            let rank = match level.role {
                Role::Entry => 0,
                Role::Tp => 1,
                Role::Sl => 2,
            };
            marks.lines.push(MarkLine { key: format!("t:{line}"), price, color, style, parts, rank, drag: drag_it, tip, ..MarkLine::default() });
        }
        // A level being pulled out of an entry tag.
        if let Some((line, price)) = &drag
            && let Some(ticket) = line.strip_prefix("new:")
        {
            let (role, color, name) = if ticket.ends_with("tp") { (Role::Tp, p.up_text, "TP") } else { (Role::Sl, p.down_text, "SL") };
            let mut parts = vec![filled(name.into())];
            if let Some(level) = levels.iter().find(|l| l.role == Role::Entry && ticket.split(':').next() == Some(l.ticket.to_string().as_str())) {
                let new = Level { role, price: *price, ..level.clone() };
                parts.push(part("", lines::tag_text(&new, level.entry, &symbol, spec.as_ref(), mode, &mut t.stops)));
                parts.push(part("x", "×".into()));
            }
            marks.lines.push(MarkLine { key: line.clone(), price: *price, color, style: LineStyle::Dotted, parts, rank: 3, tip: Some(tip_of(*price)), ..MarkLine::default() });
        }

        // The order being set up, on the tab's active chart.
        let shown = t.shown_ticket(&key.0);
        let active = self.doc.tab(&key.0).is_some_and(|d| d.workspace.active().id == key.1);
        if let Some(ticket) = shown.filter(|e| active && e.symbol == symbol) {
            let read = ticket.read(snapshot.as_ref(), spec.as_ref());
            if read.entry > 0.0 {
                let lots = read.sizing.map_or(0.0, |s| s.lots);
                let side = ticket.side;
                let color = if side == Side::Buy { p.order() } else { p.down_text };
                let at = read.entry;
                let is_armed = matches!(&armed, Some((Op::Place { .. }, _)));
                let word = side_word(side);
                let send = if is_armed {
                    part("send", format!("{}?", msg("trade.confirm", "Confirm")))
                } else {
                    part("send", word.into())
                };
                let solid = if side == Side::Buy { (p.buy_bg, p.buy_fg) } else { (p.sell_bg, p.sell_fg) };
                let mut parts = vec![Part { solid: Some(solid), ..send }];
                parts.push(part("", if lots > 0.0 { lots.to_string() } else { "-".into() }));
                parts.push(part("", kind_label(ticket.kind(spec.as_ref())).into()));
                parts.push(part("x", "×".into()));
                marks.lines.push(MarkLine { key: "k:entry".into(), price: at, color, style: if ticket.pending { LineStyle::Dashed } else { LineStyle::Solid }, parts, rank: 0, grab_line: true, ticket: Some(p.bright), ..MarkLine::default() });
                for (rank, name, price, color) in [(1, "k:tp", read.tp, p.up_text), (2, "k:sl", read.sl, p.down_text)] {
                    if price > 0.0 {
                        // Without a size or a stop to count in, the distance is still a figure.
                        let worth = spec.as_ref().and_then(|s| ticket::exit_tag(mode, side, at, price, read.sl, lots, s)).unwrap_or_else(|| {
                            let unit = if ticket::in_pips(digits) { msg("trade.pips", "pips") } else { msg("trade.points", "pts") };
                            format!("{} {unit}", ticket::bar_distance(at, price, digits))
                        });
                        let size = if lots > 0.0 { lots.to_string() } else { "—".into() };
                        let parts = vec![filled(size), part("", worth), part("x", "×".into())];
                        marks.lines.push(MarkLine { key: name.into(), price, color, style: LineStyle::Dotted, parts, rank, grab_line: true, ticket: Some(p.bright), ..MarkLine::default() });
                    }
                }
            }
        }

        for (i, a) in t.alerts.0.iter().enumerate() {
            if a.symbol.eq_ignore_ascii_case(&symbol) {
                let text = format!("{} {}", msg("alert.name", "Alert"), zentra_journal::format::format_price(a.price, digits as usize));
                let parts = vec![part("", text), part("x", "×".into())];
                marks.lines.push(MarkLine { key: format!("a:{i}"), price: a.price, color: p.warning, style: LineStyle::Dashed, parts, rank: 4, at_left: true, ..MarkLine::default() });
            }
        }

        if t.display.closed_trades && !replaying {
            let (fills, links) = lines::closed_trades(&t.deals, &symbol);
            marks.arrows = fills.iter().map(|f| Arrow { time: f.time, price: f.price, buy: f.side == Side::Buy, text: lines::fill_label(f, digits) }).collect();
            marks.links = links.iter().map(|l| ((l.from.time, l.from.price), (l.to.time, l.to.price), l.profit >= 0.0)).collect();
        }
        marks
    }

    pub(super) fn draw_marks(&mut self) {
        for key in self.visible_charts() {
            let marks = self.marks_of(&key);
            let asked = self.cells.get(&key).filter(|c| c.bid_ask).map(|c| c.engine.symbol.ticker.clone());
            let spread = asked.and_then(|s| self.market(&key.0, &s).1).map(|s| s.ask - s.bid).filter(|s| s.is_finite() && *s >= 0.0);
            if let Some(cell) = self.cells.get_mut(&key) {
                cell.view_state.set_spread(spread);
                cell.view_state.set_marks(marks);
            }
        }
    }

    /// Escape lets go of a held line without changing anything.
    pub(super) fn cancel_drag(&mut self) -> bool {
        let Some(drag) = self.trading.drag.take() else { return false };
        if let Some((ticket, open)) = drag.before.filter(|_| drag.moved) {
            let entry = self.trading.tab(&drag.key.0);
            (entry.ticket, entry.open) = (ticket, open);
        }
        true
    }

    pub(super) fn mark_input(&mut self, key: ChartKey, input: MarkInput) {
        match input {
            MarkInput::Down { key: line, part, price } => {
                self.activate(key.clone());
                let from = self.cells.get(&key).and_then(|c| c.view_state.marks.lines.iter().find(|l| l.key == line)).map_or(price, |l| l.price);
                let entry = self.trading.tab(&key.0);
                let before = line.starts_with("k:").then(|| (entry.ticket.clone(), entry.open));
                self.trading.drag = Some(Drag { key, line, part, from, price: from, moved: false, before });
            }
            MarkInput::Move { price, dy, per_px } => {
                let Some(drag) = &mut self.trading.drag else { return };
                drag.moved |= dy.abs() >= DRAG_PX;
                // Held by its tag or line a level keeps its distance to the pointer; a new one sits under it.
                drag.price = if drag.part.is_empty() { drag.from - f64::from(dy) * per_px } else { price };
                // The ticket follows its line, so its size, its other tags and the typed fields do too.
                if drag.moved
                    && drag.before.is_some()
                    && let Some(drag) = self.trading.drag.take()
                {
                    self.drag_ticket(&drag, per_px);
                    self.trading.drag = Some(drag);
                }
            }
            MarkInput::Up => {
                let Some(drag) = self.trading.drag.take() else { return };
                match (drag.moved, &drag.before) {
                    (false, _) => self.pressed(drag),
                    // A ticket's line has already taken it along.
                    (true, Some(_)) => {}
                    (true, None) => self.dropped(drag),
                }
            }
        }
    }

    /// A tag pressed without a drag.
    fn pressed(&mut self, drag: Drag) {
        let tab = drag.key.0.clone();
        if let Some(index) = drag.line.strip_prefix("a:").and_then(|i| i.parse().ok()) {
            if drag.part == "x" {
                self.update_trade(TradeMsg::RemoveAlert(index));
            }
            return;
        }
        if drag.line.starts_with("k:") {
            match (drag.line.as_str(), drag.part) {
                ("k:entry", "send") => self.update_trade(TradeMsg::Submit),
                ("k:entry", "x") => self.update_trade(TradeMsg::CloseTicket),
                ("k:sl", "x") => self.edit_ticket(&tab, |t, spec, snapshot| t.edit(&Edit { sl: Some(None), ..Default::default() }, spec, snapshot)),
                ("k:tp", "x") => self.edit_ticket(&tab, |t, spec, snapshot| t.edit(&Edit { tp: Some(None), ..Default::default() }, spec, snapshot)),
                _ => {}
            }
            return;
        }
        let Some((ticket, role)) = drag.line.strip_prefix("t:").and_then(|l| l.split_once(':')) else { return };
        let Ok(ticket) = ticket.parse::<i64>() else { return };
        match (drag.part, role) {
            ("be", _) => self.update_trade(TradeMsg::Breakeven(ticket)),
            ("x", "entry") => {
                let symbol = self.symbol_of(&tab);
                let (snapshot, _) = self.market(&tab, &symbol);
                let pending = snapshot.is_some_and(|s| s.orders.iter().any(|o| o.ticket == ticket));
                self.update_trade(if pending { TradeMsg::Cancel(ticket) } else { TradeMsg::Close(ticket) });
            }
            // Removing a level is a change like any other: two presses.
            ("x", role) => {
                let symbol = self.symbol_of(&tab);
                let (snapshot, _) = self.market(&tab, &symbol);
                let role = if role == "sl" { Role::Sl } else { Role::Tp };
                let Some(level) = lines::trade_levels(snapshot.as_ref(), &symbol, &self.trading.overrides).into_iter().find(|l| l.ticket == ticket && l.role == Role::Entry) else { return };
                let op = Op::from(&lines::move_level(&level, role, 0.0));
                let num = self.trading.tab(&tab).num;
                let press = self.gate_do(&tab, &symbol, |_, _, gate, ctx, now| gate.press(ctx, num, op, now, false));
                self.dispatch(&tab, press);
            }
            _ => {}
        }
    }

    /// The ticket with the held line at its price. Each step starts from the ticket as it was, so an
    /// exit pulled across the entry leaves nothing on the side it came from.
    fn drag_ticket(&mut self, drag: &Drag, per_px: f64) {
        let tab = drag.key.0.clone();
        let Some((before, _)) = &drag.before else { return };
        self.trading.tab(&tab).ticket = before.clone();
        let Some(line) = drag.moving(before.side == Side::Buy) else { return };
        let (_, spec) = self.market(&tab, &before.symbol);
        let price = paper::round(drag.price, spec.as_ref().map_or(self.engine.symbol.price_precision, |s| s.digits));
        if !(price > 0.0) {
            return;
        }
        let field = match line.as_str() {
            "k:sl" => Field::Sl,
            "k:tp" => Field::Tp,
            _ => Field::Price,
        };
        self.trading.tab(&tab).typed.remove(&field);
        self.edit_ticket(&tab, |t, spec, snapshot| match (field, spec) {
            (Field::Price, Some(s)) => {
                let side = t.side;
                let market = if side == Side::Sell { s.bid } else { s.ask };
                // Beside the market, the entry is a market order again.
                let near = (price - market).abs() <= per_px * ticket::MARKET_SNAP_PX;
                t.edit(&ticket::entry_edit(side, price, s, near), spec, snapshot);
            }
            (Field::Sl, _) => t.edit(&Edit { sl: Some(Some(price)), ..Default::default() }, spec, snapshot),
            (Field::Tp, _) => t.edit(&Edit { tp: Some(Some(price)), ..Default::default() }, spec, snapshot),
            _ => {}
        });
    }

    /// A dragged line of an order or a position let go: it is changed.
    fn dropped(&mut self, drag: Drag) {
        let tab = drag.key.0.clone();
        let buy = self.trading.ticket(&tab).is_none_or(|t| t.side == Side::Buy);
        let Some(line) = drag.moving(buy) else { return };
        let symbol = self.symbol_of(&tab);
        let (snapshot, spec) = self.market(&tab, &symbol);
        let digits = spec.as_ref().map_or(self.engine.symbol.price_precision, |s| s.digits);
        let price = paper::round(drag.price, digits);
        let Some((ticket, role)) = line.split_once(':').and_then(|(_, rest)| rest.split_once(':')) else { return };
        let Ok(ticket) = ticket.parse::<i64>() else { return };
        let role = match role {
            "tp" => Role::Tp,
            "sl" => Role::Sl,
            _ => Role::Entry,
        };
        let Some(level) = lines::trade_levels(snapshot.as_ref(), &symbol, &self.trading.overrides).into_iter().find(|l| l.ticket == ticket && l.role == Role::Entry) else { return };
        // An open position's entry does not move.
        if role == Role::Entry && !level.pending {
            return;
        }
        let change: Change = lines::move_level(&level, role, price);
        let num = self.trading.tab(&tab).num;
        let press = self.gate_do(&tab, &symbol, |_, _, gate, ctx, now| gate.drag(ctx, num, &change, now));
        if matches!(press, Press::Send(Dispatch::Live(_))) {
            // The line stays where it was put until the broker answers.
            self.trading.overrides.insert(ticket, change);
        }
        self.dispatch(&tab, press);
    }
}

fn side_word(side: Side) -> &'static str {
    if side == Side::Buy { msg("trade.buy", "Buy") } else { msg("trade.sell", "Sell") }
}

/// The kind of a waiting order (`buy_limit`, …); none for a position.
fn order_kind(kind: &str) -> Option<&'static str> {
    Some(match kind.split_once('_')?.1 {
        "limit" => msg("trade.limit", "Limit"),
        "stop" => msg("trade.stop", "Stop"),
        "stop_limit" => msg("trade.stop_limit", "Stop limit"),
        _ => return None,
    })
}

/// Kept for the ticket form.
pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Market => msg("trade.market", "Market"),
        Kind::Limit => msg("trade.limit", "Limit"),
        Kind::Stop => msg("trade.stop", "Stop"),
    }
}
