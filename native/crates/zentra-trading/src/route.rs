//! The only way from a press to a request. The gate picks the account from the tab itself, asks
//! for two presses, applies the guards to new orders, and holds back a request whose result did
//! not arrive. A [`LiveOrder`] cannot be built anywhere else:
//!
//! ```compile_fail
//! use zentra_trading::route::{LiveOrder, Op};
//! let _ = LiveOrder { id: 1, account: String::new(), op: Op::Close { ticket: 1 } };
//! ```
//!
//! and a replay's demo account only runs a [`PaperOrder`], which has no request to send:
//!
//! ```compile_fail
//! # fn f(order: zentra_trading::route::PaperOrder) {
//! let _ = order.into_request();
//! # }
//! ```

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use zentra_journal::time::Zone;

use crate::feed::{Snapshot, Spec};
use crate::guard::{GuardOrder, GuardSettings, GuardState, guard_check};
use crate::lines::Change;
use crate::news::NewsEvent;
use crate::paper::{self, OrderRequest, OrderType, PaperAccount, Side, TradeResult};
use crate::sizing;

/// How long a first press waits for its confirming press.
pub const CONFIRM_MS: i64 = 5_000;
/// A second press sooner than this after the last one is a double click and never sends.
pub const DOUBLE_CLICK_MS: i64 = 400;
/// An unknown order not seen in the feed is free again after a snapshot asked for this long after.
pub const UNKNOWN_SETTLE_MS: i64 = 5_000;
pub const COMMENT: &str = "Zentra";

/// A workspace tab.
pub type TabId = u64;

/// The strategy runner's place in the gate: no workspace tab has it, so no replay ever does.
pub const STRATEGY_TAB: TabId = 0;

/// What a running strategy wants its magic number to hold on a symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct StrategyTarget {
    pub magic: i64,
    pub symbol: String,
    /// `None`: flat.
    pub side: Option<Side>,
    pub volume: f64,
    pub pyramiding: u32,
    pub sl: f64,
    pub tp: f64,
    /// The bar time of the signal, 0 before any.
    pub entry: i64,
    pub comment: String,
}

impl StrategyTarget {
    /// Lots held for this strategy on the wanted side.
    pub fn held(&self, s: &Snapshot) -> f64 {
        let Some(side) = self.side else { return 0.0 };
        let side = if side == Side::Buy { "buy" } else { "sell" };
        s.positions.iter().filter(|p| p.magic == self.magic && p.symbol.eq_ignore_ascii_case(&self.symbol) && p.side == side).map(|p| p.volume).sum()
    }

    /// Whether the Expert Advisor could open or add for it. A resent signal never adds, and a
    /// position already held at its size only has its stops moved.
    pub fn opens(&self, s: &Snapshot, new_signal: bool) -> bool {
        if self.side.is_none() {
            return false;
        }
        let held = self.held(s);
        let layers = f64::from(self.pyramiding.max(1));
        held <= 0.0 || (held + 1e-9 < self.volume * layers && (self.pyramiding <= 1 || new_signal))
    }
}

/// Which tabs replay, and on which demo session.
#[derive(Debug, Default)]
pub struct Router {
    replaying: BTreeMap<TabId, u64>,
}

impl Router {
    pub fn set_replay(&mut self, tab: TabId, session: Option<u64>) {
        match session {
            Some(s) => self.replaying.insert(tab, s),
            None => self.replaying.remove(&tab),
        };
    }

    pub fn session(&self, tab: TabId) -> Option<u64> {
        self.replaying.get(&tab).copied()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Place { symbol: String, kind: OrderType, volume: f64, price: Option<f64>, sl: Option<f64>, tp: Option<f64> },
    Close { ticket: i64 },
    Cancel { ticket: i64 },
    /// A stop or target of none removes it; `price` moves a pending order.
    Modify { ticket: i64, price: Option<f64>, sl: Option<f64>, tp: Option<f64> },
    /// Only through [`Gate::strategy`]; ZentraAlgo trades the difference.
    Target(StrategyTarget),
}

/// A trade line's new levels, where 0 is "none".
impl From<&Change> for Op {
    fn from(c: &Change) -> Op {
        let set = |v: f64| (v != 0.0).then_some(v);
        Op::Modify { ticket: c.ticket, price: set(c.price).filter(|_| c.pending), sl: set(c.sl), tp: set(c.tp) }
    }
}

impl Op {
    /// The same order as far as a confirming press goes: the size may follow the quote.
    fn confirms(&self, armed: &Op) -> bool {
        match (self, armed) {
            (Op::Place { symbol: a, kind: k, price: p, sl: s, tp: t, .. }, Op::Place { symbol, kind, price, sl, tp, .. }) => (a, k, p, s, t) == (symbol, kind, price, sl, tp),
            _ => self == armed,
        }
    }

    /// What an unknown result blocks.
    fn block_key(&self) -> String {
        match self {
            Op::Place { symbol, kind, .. } => format!("place {} {kind:?}", symbol.to_uppercase()),
            Op::Close { ticket } => format!("close {ticket}"),
            Op::Cancel { ticket } => format!("cancel {ticket}"),
            Op::Modify { ticket, .. } => format!("modify {ticket}"),
            Op::Target(t) => format!("target {}", t.magic),
        }
    }

    fn request(&self, id: u64) -> Value {
        match self {
            Op::Place { symbol, kind, volume, price, sl, tp } => {
                let mut v = json!({"op": "order", "id": id, "symbol": symbol, "type": kind, "volume": volume, "comment": COMMENT});
                for (key, value) in [("price", price), ("sl", sl), ("tp", tp)] {
                    if let Some(x) = value {
                        v[key] = json!(x);
                    }
                }
                v
            }
            Op::Close { ticket } => json!({"op": "close", "id": id, "ticket": ticket}),
            Op::Cancel { ticket } => json!({"op": "cancel", "id": id, "ticket": ticket}),
            // The Expert Advisor reads a missing stop as "remove", so both are always written.
            Op::Modify { ticket, price, sl, tp } => {
                let mut v = json!({"op": "modify", "id": id, "ticket": ticket, "sl": sl.unwrap_or(0.0), "tp": tp.unwrap_or(0.0)});
                if let Some(p) = price {
                    v["price"] = json!(p);
                }
                v
            }
            Op::Target(t) => json!({
                "op": "target", "id": id, "magic": t.magic, "symbol": t.symbol,
                "side": match t.side { None => "flat", Some(Side::Buy) => "long", Some(Side::Sell) => "short" },
                "volume": t.volume, "pyramiding": t.pyramiding, "sl": t.sl, "tp": t.tp, "entry": t.entry, "comment": t.comment,
            }),
        }
    }
}

/// A request for the terminal. Sent once: reading it consumes it.
#[derive(Debug)]
pub struct LiveOrder {
    id: u64,
    account: String,
    op: Op,
}

impl LiveOrder {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// `login@server` of the account the user confirmed for.
    pub fn account(&self) -> &str {
        &self.account
    }

    pub fn op(&self) -> &Op {
        &self.op
    }

    pub fn into_request(self) -> Value {
        self.op.request(self.id)
    }
}

/// An order for a replay session's demo account.
#[derive(Debug)]
pub struct PaperOrder {
    session: u64,
    op: Op,
}

impl PaperOrder {
    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn run(self, account: &mut PaperAccount) -> Result<TradeResult, String> {
        match self.op {
            Op::Place { symbol, kind, volume, price, sl, tp } => account.place(&OrderRequest { symbol, kind, volume, price, sl: sl.unwrap_or(0.0), tp: tp.unwrap_or(0.0), comment: COMMENT.into() }),
            Op::Close { ticket } => account.close_position(ticket),
            Op::Cancel { ticket } => account.cancel_order(ticket),
            Op::Modify { ticket, price, sl, tp } => {
                let (sl, tp) = (sl.unwrap_or(0.0), tp.unwrap_or(0.0));
                if account.orders.iter().any(|o| o.ticket == ticket) {
                    let price = price.or_else(|| account.orders.iter().find(|o| o.ticket == ticket).map(|o| o.price)).unwrap_or(0.0);
                    account.modify_order(ticket, price, sl, tp)
                } else {
                    account.modify_position(ticket, sl, tp)
                }
            }
            Op::Target(_) => Err("A strategy does not trade on a demo account.".into()),
        }
    }
}

#[derive(Debug)]
pub enum Dispatch {
    Live(LiveOrder),
    Paper(PaperOrder),
}

#[derive(Debug)]
pub enum Press {
    Armed,
    /// A double click or a held key.
    Ignored,
    Refused(String),
    Send(Dispatch),
}

/// What the gate reads at the moment of a press.
pub struct Context<'a> {
    pub router: &'a Router,
    /// The chart of the press shows a replay.
    pub chart_replaying: bool,
    /// The snapshot of the tab's account: the terminal's, or the demo account's while it replays.
    pub snapshot: Option<&'a Snapshot>,
    /// The fresh spec of the order's symbol, for a new order.
    pub spec: Option<&'a Spec>,
    /// The terminal account's guards; none when they cannot be read.
    pub guards: Option<&'a GuardSettings>,
    pub day_ref: Option<f64>,
    pub news: Option<&'a [NewsEvent]>,
    pub zone: Zone,
}

#[derive(Debug, Clone, PartialEq)]
enum Target {
    Live(String),
    Paper(u64),
}

struct Armed {
    op: Op,
    target: Target,
    at: i64,
}

struct Pending {
    id: u64,
    account: String,
    op: Op,
    /// Tickets open when it was sent.
    before: BTreeSet<i64>,
    unknown_at: Option<i64>,
}

/// An answer to a live request that did not succeed.
#[derive(Debug, Clone)]
pub struct Failure {
    /// The Expert Advisor's `error`, or `timeout`, `bridge-offline`, `terminal-offline`, …
    pub code: String,
    pub message: String,
}

/// Only these answers say for certain that nothing was done; any other is unknown.
fn refused(f: &Failure) -> bool {
    match f.code.as_str() {
        // 10011: request processing error; 10012: timed out at the broker; 10031: no connection to it.
        // Each may have executed.
        "trade-rejected" => !(f.message.ends_with("(10011)") || f.message.ends_with("(10012)") || f.message.ends_with("(10031)")),
        "trading-disabled" | "unknown-symbol" | "unknown-ticket" | "invalid-volume" | "invalid-price" | "invalid-type" | "unknown-op" => true,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Done { retcode: u64, order: i64, price: f64, volume: f64 },
    Refused(String),
    /// It may have gone through. It is not sent again, and the same order waits for the feed.
    Unknown(String),
}

/// An unknown request the feed has now answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub op: Op,
    pub happened: bool,
}

#[derive(Default)]
pub struct Gate {
    armed: BTreeMap<TabId, Armed>,
    last_press: i64,
    pending: Vec<Pending>,
    /// Send times of new orders on the terminal, for the rate guard.
    sent: Vec<i64>,
    next_id: u64,
}

impl Gate {
    pub fn new() -> Gate {
        Gate { next_id: 1, ..Default::default() }
    }

    pub fn sent(&self) -> &[i64] {
        &self.sent
    }

    /// The order waiting for its confirming press on `tab`, and when it was armed.
    pub fn armed(&self, tab: TabId, now: i64) -> Option<(&Op, i64)> {
        self.armed.get(&tab).filter(|a| now - a.at < CONFIRM_MS).map(|a| (&a.op, a.at))
    }

    /// An edit, a symbol change or a closed ticket takes the confirmation back.
    pub fn disarm(&mut self, tab: TabId) {
        self.armed.remove(&tab);
    }

    /// Whether the same order is out or unknown on the account `account`.
    pub fn blocked(&self, account: &str, op: &Op) -> bool {
        self.pending.iter().any(|p| p.account == account && p.op.block_key() == op.block_key())
    }

    fn target(ctx: &Context, tab: TabId) -> Result<Target, String> {
        if let Some(session) = ctx.router.session(tab) {
            return Ok(Target::Paper(session));
        }
        if ctx.chart_replaying {
            return Err("The chart is in replay: it trades on the demo account only.".into());
        }
        ctx.snapshot.map(|s| Target::Live(s.account.key())).ok_or_else(|| "MetaTrader 5 is not connected.".into())
    }

    /// Why `op` may not go out now; guards apply to new orders on the terminal only.
    pub fn refusal(&self, ctx: &Context, tab: TabId, op: &Op, now: i64) -> Option<String> {
        let target = match Self::target(ctx, tab) {
            Ok(t) => t,
            Err(e) => return Some(e),
        };
        let Some(snapshot) = ctx.snapshot else { return Some("MetaTrader 5 is not connected.".into()) };
        if let Target::Live(account) = &target
            && self.blocked(account, op) {
                return Some("The result of this order is not known yet: check Positions and Orders.".into());
            }
        let held = |ticket: &i64| snapshot.positions.iter().any(|p| p.ticket == *ticket);
        let waiting = |ticket: &i64| snapshot.orders.iter().any(|o| o.ticket == *ticket);
        let level = |v: &Option<f64>| v.is_none_or(sizing::usable);
        match op {
            Op::Close { ticket } => (!held(ticket)).then(|| format!("Position #{ticket} is not open.")),
            Op::Cancel { ticket } => (!waiting(ticket)).then(|| format!("Order #{ticket} is not pending.")),
            Op::Modify { ticket, price, sl, tp } => {
                if !(level(price) && level(sl) && level(tp)) {
                    return Some("A price must be above zero.".into());
                }
                (!held(ticket) && !waiting(ticket)).then(|| format!("Ticket #{ticket} is not open."))
            }
            Op::Target(_) => Some("A strategy's target goes out from its runner only.".into()),
            Op::Place { symbol, kind, volume, price, sl, tp } => self.place_refusal(ctx, &target, snapshot, symbol, *kind, *volume, *price, *sl, *tp, now),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_refusal(&self, ctx: &Context, target: &Target, snapshot: &Snapshot, symbol: &str, kind: OrderType, volume: f64, price: Option<f64>, sl: Option<f64>, tp: Option<f64>, now: i64) -> Option<String> {
        if !snapshot.account.trade_allowed {
            return Some(format!("{}.", snapshot.account.trade_blocked));
        }
        let Some(spec) = ctx.spec.filter(|s| s.symbol.eq_ignore_ascii_case(symbol)) else { return Some(format!("No fresh quote for {symbol}.")) };
        if !sizing::spec_ok(spec) || !(sizing::usable(spec.bid) && spec.ask >= spec.bid) {
            return Some(format!("The tick value or volume limits of {symbol} are missing."));
        }
        if !sizing::usable(volume) || (sizing::floor_to_step(volume, spec.volume_step) - volume).abs() > 1e-8 || volume < spec.volume_min - 1e-9 || volume > spec.volume_max + 1e-9 {
            return Some("The volume is outside the symbol's steps and limits.".into());
        }
        let buy = kind.side() == Side::Buy;
        let market = matches!(kind, OrderType::Buy | OrderType::Sell);
        let quote = if buy { spec.ask } else { spec.bid };
        let entry = if market { quote } else { price.unwrap_or(0.0) };
        if !sizing::usable(entry) {
            return Some("Enter the order price.".into());
        }
        if !market {
            let limit = matches!(kind, OrderType::BuyLimit | OrderType::SellLimit);
            if (entry < quote) != (limit == buy) {
                return Some("The order price is on the wrong side of the market.".into());
            }
        }
        if sl.is_some_and(|sl| !sizing::usable(sl) || (sl < entry) != buy) {
            return Some(format!("SL must be {} the entry.", if buy { "below" } else { "above" }));
        }
        if tp.is_some_and(|tp| !sizing::usable(tp) || (tp > entry) != buy) {
            return Some(format!("TP must be {} the entry.", if buy { "above" } else { "below" }));
        }
        if matches!(target, Target::Paper(_)) {
            return None;
        }
        let Some(guards) = ctx.guards else { return Some("The account guards could not be read.".into()) };
        let order = GuardOrder { symbol, kind, risk: sl.map(|sl| sizing::risk_of(spec, entry - sl, volume)), currency_profit: &spec.currency_profit };
        guard_check(guards, &order, &GuardState { snapshot, day_ref: ctx.day_ref, news: ctx.news, sent: &self.sent, now, zone: ctx.zone })
    }

    /// A running strategy's wish. It was confirmed when the strategy was started, so it needs no
    /// second press, but it passes the same account, unknown-result and guard rules. Always for
    /// the terminal's account: a replaying context is refused.
    pub fn strategy(&mut self, ctx: &Context, target: StrategyTarget, new_signal: bool, now: i64) -> Result<LiveOrder, String> {
        if ctx.chart_replaying || ctx.router.session(STRATEGY_TAB).is_some() {
            return Err("A strategy never trades a replay.".into());
        }
        let Some(snapshot) = ctx.snapshot else { return Err("MetaTrader 5 is not connected.".into()) };
        let opens = target.opens(snapshot, new_signal);
        if self.blocked(&snapshot.account.key(), &Op::Target(target.clone())) {
            return Err("The result of this strategy's last order is not known yet.".into());
        }
        if opens && let Some(why) = self.target_refusal(ctx, snapshot, &target, now) {
            return Err(why);
        }
        let account = Target::Live(snapshot.account.key());
        match self.dispatch(ctx, account, Op::Target(target), now) {
            Dispatch::Live(order) => {
                if opens {
                    self.note_sent(now);
                }
                Ok(order)
            }
            Dispatch::Paper(_) => Err("A strategy never trades a replay.".into()),
        }
    }

    /// Why a target that opens or adds may not go out.
    fn target_refusal(&self, ctx: &Context, snapshot: &Snapshot, t: &StrategyTarget, now: i64) -> Option<String> {
        if !snapshot.account.trade_allowed {
            return Some(format!("{}.", snapshot.account.trade_blocked));
        }
        let side = t.side?;
        let Some(spec) = ctx.spec.filter(|s| s.symbol.eq_ignore_ascii_case(&t.symbol)) else { return Some(format!("No fresh quote for {}.", t.symbol)) };
        let entry = if side == Side::Buy { spec.ask } else { spec.bid };
        if !sizing::spec_ok(spec) || !sizing::usable(entry) {
            return Some(format!("The tick value or volume limits of {} are missing.", t.symbol));
        }
        if !sizing::usable(t.volume) {
            return Some("The volume is outside the symbol's steps and limits.".into());
        }
        let Some(guards) = ctx.guards else { return Some("The account guards could not be read.".into()) };
        // Its own positions are what it replaces or adds to: the guards judge the rest.
        let mut others = snapshot.clone();
        others.positions.retain(|p| !(p.magic == t.magic && p.symbol.eq_ignore_ascii_case(&t.symbol)));
        let kind = if side == Side::Buy { OrderType::Buy } else { OrderType::Sell };
        let risk = sizing::usable(t.sl).then(|| sizing::risk_of(spec, entry - t.sl, t.volume));
        let order = GuardOrder { symbol: &t.symbol, kind, risk, currency_profit: &spec.currency_profit };
        guard_check(guards, &order, &GuardState { snapshot: &others, day_ref: ctx.day_ref, news: ctx.news, sent: &self.sent, now, zone: ctx.zone })
    }

    fn note_sent(&mut self, now: i64) {
        self.sent.push(now);
        let extra = self.sent.len().saturating_sub(100);
        self.sent.drain(..extra);
    }

    /// A press on a button that sends `op`. `repeat` marks a held key's repeats.
    pub fn press(&mut self, ctx: &Context, tab: TabId, op: Op, now: i64, repeat: bool) -> Press {
        if repeat {
            return Press::Ignored;
        }
        let early = now - self.last_press < DOUBLE_CLICK_MS;
        self.last_press = now;
        if let Some(why) = self.refusal(ctx, tab, &op, now) {
            self.armed.remove(&tab);
            return Press::Refused(why);
        }
        let Ok(target) = Self::target(ctx, tab) else { return Press::Ignored };
        // The confirming press must reach the account the first press armed.
        let confirms = self.armed.get(&tab).is_some_and(|a| now - a.at < CONFIRM_MS && a.target == target && op.confirms(&a.op));
        if !confirms {
            self.armed.insert(tab, Armed { op, target, at: now });
            return Press::Armed;
        }
        if early {
            return Press::Ignored;
        }
        self.armed.remove(&tab);
        Press::Send(self.dispatch(ctx, target, op, now))
    }

    /// A dragged stop, target or pending price, let go: it sends without a second press.
    /// Nothing but a change of an existing trade goes this way.
    pub fn drag(&mut self, ctx: &Context, tab: TabId, change: &Change, now: i64) -> Press {
        let op = Op::from(change);
        if let Some(why) = self.refusal(ctx, tab, &op, now) {
            return Press::Refused(why);
        }
        match Self::target(ctx, tab) {
            Ok(target) => {
                self.armed.remove(&tab);
                Press::Send(self.dispatch(ctx, target, op, now))
            }
            Err(e) => Press::Refused(e),
        }
    }

    fn dispatch(&mut self, ctx: &Context, target: Target, op: Op, now: i64) -> Dispatch {
        match target {
            Target::Paper(session) => Dispatch::Paper(PaperOrder { session, op }),
            Target::Live(account) => {
                let id = self.next_id;
                self.next_id += 1;
                let before = ctx.snapshot.map(|s| s.positions.iter().map(|p| p.ticket).chain(s.orders.iter().map(|o| o.ticket)).collect()).unwrap_or_default();
                if matches!(op, Op::Place { .. }) {
                    self.note_sent(now);
                }
                self.pending.push(Pending { id, account: account.clone(), op: op.clone(), before, unknown_at: None });
                Dispatch::Live(LiveOrder { id, account, op })
            }
        }
    }

    /// The terminal's answer to the live request `id`: its `data`, or why it failed.
    pub fn result(&mut self, id: u64, reply: Result<&Value, &Failure>, now: i64) -> Option<Outcome> {
        let i = self.pending.iter().position(|p| p.id == id && p.unknown_at.is_none())?;
        let target = matches!(self.pending[i].op, Op::Target(_));
        let outcome = match reply {
            // A target's answer has no return code: the terminal answers once it is in place.
            Ok(_) if target => Outcome::Done { retcode: 0, order: 0, price: 0.0, volume: 0.0 },
            Ok(data) => match data.get("retcode").and_then(Value::as_u64) {
                Some(retcode) => Outcome::Done { retcode, order: data["order"].as_i64().unwrap_or(0), price: data["price"].as_f64().unwrap_or(0.0), volume: data["volume"].as_f64().unwrap_or(0.0) },
                None => Outcome::Unknown("The terminal's answer could not be read".into()),
            },
            Err(f) if refused(f) || (target && matches!(f.code.as_str(), "bad-magic" | "too-large" | "trading-off" | "symbol-busy" | "bad-side" | "bad-volume")) => Outcome::Refused(f.message.clone()),
            Err(f) => Outcome::Unknown(f.message.clone()),
        };
        if matches!(outcome, Outcome::Unknown(_)) {
            self.pending[i].unknown_at = Some(now);
        } else {
            self.pending.remove(i);
        }
        Some(outcome)
    }

    /// A snapshot of the terminal, asked for at `requested_at`. It frees the unknown orders it
    /// answers: at once when it shows the effect, and after a settle time when it does not.
    pub fn snapshot_seen(&mut self, snapshot: &Snapshot, requested_at: i64) -> Vec<Resolved> {
        let account = snapshot.account.key();
        let mut out = Vec::new();
        self.pending.retain(|p| {
            let Some(failed) = p.unknown_at.filter(|at| p.account == account && requested_at > *at) else { return true };
            let happened = shows(snapshot, p);
            if !happened && requested_at - failed < UNKNOWN_SETTLE_MS {
                return true;
            }
            out.push(Resolved { op: p.op.clone(), happened });
            false
        });
        out
    }
}

fn shows(s: &Snapshot, p: &Pending) -> bool {
    let near = |a: f64, b: Option<f64>| (a - b.unwrap_or(0.0)).abs() <= 1e-6 * a.abs().max(1.0);
    match &p.op {
        Op::Place { symbol, .. } => {
            let new = |ticket: i64, name: &str| !p.before.contains(&ticket) && name.eq_ignore_ascii_case(symbol);
            s.positions.iter().any(|x| new(x.ticket, &x.symbol)) || s.orders.iter().any(|x| new(x.ticket, &x.symbol))
        }
        Op::Close { ticket } => !s.positions.iter().any(|x| x.ticket == *ticket),
        Op::Cancel { ticket } => !s.orders.iter().any(|x| x.ticket == *ticket),
        Op::Modify { ticket, sl, tp, .. } => {
            let levels = s.positions.iter().map(|x| (x.ticket, x.sl, x.tp)).chain(s.orders.iter().map(|x| (x.ticket, x.sl, x.tp)));
            levels.into_iter().any(|(t, a, b)| t == *ticket && near(a, *sl) && near(b, *tp))
        }
        Op::Target(t) => match t.side {
            None => !s.positions.iter().any(|x| x.magic == t.magic),
            Some(_) => t.held(s) > 0.0,
        },
    }
}

/// Which pending type a price makes: a buy below the ask is a limit, above it a stop.
pub fn pending_type(side: Side, price: f64, spec: &Spec) -> OrderType {
    match side {
        Side::Buy => if price < spec.ask { OrderType::BuyLimit } else { OrderType::BuyStop },
        Side::Sell => if price > spec.bid { OrderType::SellLimit } else { OrderType::SellStop },
    }
}

/// `price` at `digits`, for a level taken from the chart.
pub fn at_digits(price: f64, digits: u32) -> f64 {
    paper::round(price, digits)
}

#[cfg(test)]
mod strategy_tests {
    use super::*;
    use crate::feed::{Account, Position};

    fn snapshot() -> Snapshot {
        Snapshot { account: Account { login: 7, server: "S".into(), balance: 10_000.0, equity: 10_000.0, trade_allowed: true, ..Default::default() }, positions: Vec::new(), orders: Vec::new() }
    }

    fn spec() -> Spec {
        Spec { symbol: "EURUSD".into(), digits: 5, tick_size: 0.00001, tick_value_profit: 1.0, tick_value_loss: 1.0, volume_min: 0.01, volume_max: 100.0, volume_step: 0.01, bid: 1.1, ask: 1.1001, ..Default::default() }
    }

    fn target(side: Option<Side>) -> StrategyTarget {
        StrategyTarget { magic: 770_000, symbol: "EURUSD".into(), side, volume: 0.1, pyramiding: 1, sl: 0.0, tp: 0.0, entry: 5, comment: "x".into() }
    }

    fn held() -> Position {
        Position { ticket: 1, symbol: "EURUSD".into(), side: "buy".into(), volume: 0.1, magic: 770_000, ..Default::default() }
    }

    fn ctx<'a>(router: &'a Router, s: &'a Snapshot, spec: &'a Spec, guards: Option<&'a GuardSettings>) -> Context<'a> {
        Context { router, chart_replaying: false, snapshot: Some(s), spec: Some(spec), guards, day_ref: None, news: None, zone: |_| 0 }
    }

    #[test]
    fn a_target_passes_the_guards_unless_it_only_holds_or_closes() {
        let (router, mut s, spec) = (Router::default(), snapshot(), spec());
        let guards = GuardSettings { stop_loss: true, ..Default::default() };
        let mut gate = Gate::new();
        let c = ctx(&router, &s, &spec, Some(&guards));
        assert!(gate.strategy(&c, target(Some(Side::Buy)), true, 0).unwrap_err().contains("Stop loss guard"));
        assert!(gate.strategy(&ctx(&router, &s, &spec, None), target(Some(Side::Buy)), true, 0).unwrap_err().contains("could not be read"));
        assert!(gate.sent().is_empty());
        // Flat goes through any guard, and so does a resend of the position held.
        assert!(gate.strategy(&ctx(&router, &s, &spec, None), target(None), true, 0).is_ok());
        s.positions = vec![held()];
        let mut other = Gate::new();
        assert!(other.strategy(&ctx(&router, &s, &spec, Some(&guards)), target(Some(Side::Buy)), false, 0).is_ok());
    }

    #[test]
    fn a_strategy_never_trades_a_replay() {
        let (mut router, s, spec) = (Router::default(), snapshot(), spec());
        let guards = GuardSettings::default();
        let mut gate = Gate::new();
        let mut c = ctx(&router, &s, &spec, Some(&guards));
        c.chart_replaying = true;
        assert!(gate.strategy(&c, target(None), true, 0).is_err());
        router.set_replay(STRATEGY_TAB, Some(1));
        assert!(gate.strategy(&ctx(&router, &s, &spec, Some(&guards)), target(None), true, 0).is_err());
        // A replaying tab changes nothing: the strategy's order is for the terminal.
        router.set_replay(STRATEGY_TAB, None);
        router.set_replay(3, Some(9));
        let order = gate.strategy(&ctx(&router, &s, &spec, Some(&guards)), target(Some(Side::Buy)), true, 0).unwrap();
        assert_eq!(order.account(), "7@S");
        assert_eq!(order.into_request()["op"], "target");
    }

    #[test]
    fn an_unanswered_target_blocks_until_the_terminal_shows_it() {
        let (router, mut s, spec) = (Router::default(), snapshot(), spec());
        let guards = GuardSettings::default();
        let mut gate = Gate::new();
        let order = gate.strategy(&ctx(&router, &s, &spec, Some(&guards)), target(Some(Side::Buy)), true, 0).unwrap();
        let timeout = Failure { code: "timeout".into(), message: "no answer".into() };
        assert!(matches!(gate.result(order.id(), Err(&timeout), 1), Some(Outcome::Unknown(_))));
        assert!(gate.strategy(&ctx(&router, &s, &spec, Some(&guards)), target(None), true, 2).is_err());
        s.positions = vec![held()];
        assert!(gate.snapshot_seen(&s, 3)[0].happened);
        let next = gate.strategy(&ctx(&router, &s, &spec, Some(&guards)), target(None), true, 4).unwrap();
        // A target's answer carries no return code.
        assert!(matches!(gate.result(next.id(), Ok(&json!({"position": null})), 5), Some(Outcome::Done { .. })));
    }
}
