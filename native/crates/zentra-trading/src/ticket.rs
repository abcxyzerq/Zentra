//! The order ticket the Trade panel, the chart's ticket lines and the order bar share.

use zentra_journal::format::money;

use crate::feed::{Snapshot, Spec};
use crate::lines::exit_value;
use crate::paper::{OrderType, Side, round, to_fixed};
use crate::route::{Context, Gate, Op, Press, TabId, pending_type};
use crate::settings::LineValues;
use crate::sizing::{Mode, Problem, Sized, Sizing, position_size};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Market,
    Limit,
    Stop,
}

fn word(side: Side) -> &'static str {
    if side == Side::Buy { "buy" } else { "sell" }
}

/// What a distance from the entry is worth: ticks × tick value × lots.
pub fn estimate(distance: f64, lots: f64, tick_size: f64, tick_value: f64) -> f64 {
    if tick_size > 0.0 && lots > 0.0 { distance.abs() / tick_size * tick_value * lots } else { 0.0 }
}

/// What leaving at `exit` is worth, signed by the side of the entry the price is on. None at the
/// entry, or when nothing sizes the trade.
pub fn exit_text(side: Side, entry: f64, exit: f64, lots: f64, spec: &Spec) -> Option<String> {
    let gain = (exit - entry) * if side == Side::Buy { 1.0 } else { -1.0 };
    let amount = estimate(gain, lots, spec.tick_size, if gain > 0.0 { spec.tick_value_profit } else { spec.tick_value_loss });
    (amount > 0.0).then(|| format!("{}{}", if gain > 0.0 { "+" } else { "−" }, money(amount)))
}

/// The tag of a ticket's stop or target: what `mode` asks for, else the money, which needs a size.
pub fn exit_tag(mode: LineValues, side: Side, entry: f64, exit: f64, sl: f64, lots: f64, spec: &Spec) -> Option<String> {
    exit_value(mode, side, entry, exit, sl).or_else(|| exit_text(side, entry, exit, lots, spec))
}

pub fn kind_for(side: Side, price: f64, spec: &Spec) -> Kind {
    match pending_type(side, price, spec) {
        OrderType::BuyLimit | OrderType::SellLimit => Kind::Limit,
        _ => Kind::Stop,
    }
}

/// A change a ticket line asks for. `Some(None)` removes a stop or target.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edit {
    pub side: Option<Side>,
    pub kind: Option<Kind>,
    pub price: Option<f64>,
    pub sl: Option<Option<f64>>,
    pub tp: Option<Option<f64>>,
}

/// A dragged entry line: an order waiting at `price`, or, let go `near` the market, a market one.
pub fn entry_edit(side: Side, price: f64, spec: &Spec, near: bool) -> Edit {
    if near { Edit { kind: Some(Kind::Market), ..Default::default() } } else { Edit { price: Some(price), kind: Some(kind_for(side, price, spec)), ..Default::default() } }
}

/// A stop or target carried across the entry at its distance, when the ticket changes direction.
pub fn mirror_exit(exit: f64, from: f64, to: f64, digits: u32) -> f64 {
    round(to - (exit - from), digits)
}

/// Where a pending order starts: a limit, a touch inside the market. 0 without a quote.
pub fn pending_seed(side: Side, spec: &Spec) -> f64 {
    let market = if side == Side::Buy { spec.ask } else { spec.bid };
    if !(market > 0.0) {
        return 0.0;
    }
    let away = (spec.tick_size * 50.0).max(market * 0.001);
    round(if side == Side::Buy { market - away } else { market + away }, spec.digits)
}

/// The exit at `price`: in the trade's direction a take profit, behind it a stop loss.
pub fn is_target(side: Side, entry: f64, price: f64) -> bool {
    (price > entry) == (side == Side::Buy)
}

/// A dragged entry this close to the market (px) becomes a market order.
pub const MARKET_SNAP_PX: f64 = 10.0;
/// The Buy / Sell box pulled less than this (px) sets no exit.
pub const PULL_PX: f64 = 10.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub kind: OrderType,
    pub entry: f64,
    pub sl: f64,
    pub tp: f64,
    pub sizing: Option<Sized>,
    /// Why it cannot be sent, or empty.
    pub error: String,
}

/// The order the form describes and why it cannot be sent yet, if it cannot.
#[allow(clippy::too_many_arguments)]
pub fn read_ticket(side: Side, kind: Kind, price: f64, sl: f64, tp: f64, mode: Mode, size: f64, snapshot: Option<&Snapshot>, spec: Option<&Spec>) -> Read {
    let buy = side == Side::Buy;
    let order = match (kind, buy) {
        (Kind::Market, true) => OrderType::Buy,
        (Kind::Market, false) => OrderType::Sell,
        (Kind::Limit, true) => OrderType::BuyLimit,
        (Kind::Limit, false) => OrderType::SellLimit,
        (Kind::Stop, true) => OrderType::BuyStop,
        (Kind::Stop, false) => OrderType::SellStop,
    };
    let mut t = Read { kind: order, entry: 0.0, sl, tp, sizing: None, error: String::new() };
    let fail = |mut t: Read, why: String| {
        t.error = why;
        t
    };
    let (Some(snapshot), Some(spec)) = (snapshot, spec) else { return fail(t, "MetaTrader 5 is not connected.".into()) };
    t.entry = match kind {
        Kind::Market => if buy { spec.ask } else { spec.bid },
        _ => price,
    };
    let entry = t.entry;
    let fmt = |v: f64| to_fixed(v, spec.digits);
    if !(entry > 0.0) {
        return fail(t, "Enter the order price.".into());
    }
    let market = if buy { spec.ask } else { spec.bid };
    let below = entry < market;
    if kind == Kind::Limit && below != buy {
        return fail(t, format!("A {} limit must be {} the market ({}).", word(side), if buy { "below" } else { "above" }, fmt(market)));
    }
    if kind == Kind::Stop && below == buy {
        return fail(t, format!("A {} stop must be {} the market ({}).", word(side), if buy { "above" } else { "below" }, fmt(market)));
    }
    if sl > 0.0 && (sl < entry) != buy {
        return fail(t, format!("SL must be {} the entry.", if buy { "below" } else { "above" }));
    }
    if tp > 0.0 && (tp > entry) != buy {
        return fail(t, format!("TP must be {} the entry.", if buy { "above" } else { "below" }));
    }
    let sized = position_size(mode, size, snapshot.account.balance, entry, sl, spec);
    t.sizing = Some(sized);
    match sized.problem {
        Some(Problem::NoStop) => fail(t, "Set an SL to size by risk.".into()),
        Some(Problem::BelowMin) => fail(t, format!("The size is under the minimum of {} lots.", spec.volume_min)),
        Some(Problem::NoTickValue) => fail(t, "The tick value or volume limits are missing.".into()),
        Some(Problem::NoSize) => fail(t, "Set a size.".into()),
        _ if !snapshot.account.trade_allowed => fail(t, format!("{}.", snapshot.account.trade_blocked)),
        _ => t,
    }
}

/// What the lines draw.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub open: bool,
    pub symbol: String,
    pub side: Side,
    pub kind: Kind,
    pub entry: f64,
    pub sl: f64,
    pub tp: f64,
    pub lots: f64,
    pub armed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    pub kind: &'static str,
    pub lots: String,
    pub profit: Option<String>,
    pub loss: Option<String>,
}

pub fn describe(view: &View, spec: &Spec) -> Description {
    let worth = |exit: f64| (exit > 0.0).then(|| exit_text(view.side, view.entry, exit, view.lots, spec).unwrap_or_else(|| money(0.0)));
    Description {
        kind: match view.kind {
            Kind::Market => "Market",
            Kind::Limit => "Limit",
            Kind::Stop => "Stop",
        },
        lots: if view.lots > 0.0 { view.lots.to_string() } else { "—".into() },
        profit: worth(view.tp),
        loss: worth(view.sl),
    }
}

/// The form's state. Prices of 0 are empty fields.
#[derive(Debug, Clone)]
pub struct Ticket {
    pub tab: TabId,
    pub symbol: String,
    pub side: Side,
    /// Waits at a price rather than entering at the market.
    pub pending: bool,
    pub price: f64,
    pub sl: f64,
    pub tp: f64,
    pub sizing: Sizing,
    /// Shown on the chart without the panel: the order bar opened it.
    pub one_click: bool,
}

impl Ticket {
    pub fn new(tab: TabId, sizing: Sizing) -> Ticket {
        Ticket { tab, symbol: String::new(), side: Side::Buy, pending: false, price: 0.0, sl: 0.0, tp: 0.0, sizing, one_click: false }
    }

    pub fn kind(&self, spec: Option<&Spec>) -> Kind {
        match spec {
            _ if !self.pending => Kind::Market,
            Some(s) if self.price > 0.0 => kind_for(self.side, self.price, s),
            _ => Kind::Limit,
        }
    }

    pub fn read(&self, snapshot: Option<&Snapshot>, spec: Option<&Spec>) -> Read {
        read_ticket(self.side, self.kind(spec), self.price, self.sl, self.tp, self.sizing.mode, self.sizing.value(), snapshot, spec)
    }

    pub fn view(&self, open: bool, snapshot: Option<&Snapshot>, spec: &Spec, armed: bool) -> View {
        let t = self.read(snapshot, Some(spec));
        let lots = t.sizing.map_or(0.0, |s| s.lots);
        View { open: open || self.one_click, symbol: self.symbol.clone(), side: self.side, kind: self.kind(Some(spec)), entry: t.entry, sl: t.sl, tp: t.tp, lots, armed }
    }

    /// The order a press would send now, or why there is none.
    pub fn op(&self, snapshot: Option<&Snapshot>, spec: Option<&Spec>) -> Result<Op, String> {
        let t = self.read(snapshot, spec);
        let lots = t.sizing.map_or(0.0, |s| s.lots);
        if !t.error.is_empty() || !(lots > 0.0) {
            return Err(t.error);
        }
        Ok(Op::Place {
            symbol: self.symbol.clone(),
            kind: t.kind,
            volume: lots,
            price: self.pending.then_some(t.entry),
            sl: (t.sl > 0.0).then_some(t.sl),
            tp: (t.tp > 0.0).then_some(t.tp),
        })
    }

    /// The submit button, the entry line's Buy / Sell and the order bar all end here.
    /// `ctx.snapshot` and `ctx.spec` are of this ticket's symbol.
    pub fn place(&self, gate: &mut Gate, ctx: &Context, now: i64, repeat: bool) -> Press {
        match self.op(ctx.snapshot, ctx.spec) {
            Ok(op) => gate.press(ctx, self.tab, op, now, repeat),
            Err(why) => Press::Refused(why),
        }
    }

    /// Switching to a pending order starts it at a price to drag.
    pub fn seed(&mut self, spec: &Spec) {
        if self.pending && !(self.price > 0.0) {
            self.price = pending_seed(self.side, spec);
        }
    }

    pub fn set_side(&mut self, side: Side, spec: Option<&Spec>, snapshot: Option<&Snapshot>) {
        if side == self.side {
            return;
        }
        let from = self.read(snapshot, spec).entry;
        self.side = side;
        let to = self.read(snapshot, spec).entry;
        if let Some(s) = spec.filter(|_| from > 0.0 && to > 0.0) {
            for exit in [&mut self.sl, &mut self.tp] {
                if *exit > 0.0 {
                    *exit = mirror_exit(*exit, from, to, s.digits);
                }
            }
        }
    }

    pub fn set_pending(&mut self, pending: bool) {
        self.pending = pending;
        if !pending {
            self.price = 0.0;
        }
    }

    pub fn edit(&mut self, change: &Edit, spec: Option<&Spec>, snapshot: Option<&Snapshot>) {
        let digits = spec.map_or(5, |s| s.digits);
        if let Some(side) = change.side {
            self.set_side(side, spec, snapshot);
        }
        if let Some(kind) = change.kind {
            self.pending = kind != Kind::Market;
        }
        if let Some(price) = change.price {
            self.price = round(price, digits);
        }
        if let Some(sl) = change.sl {
            self.sl = sl.map_or(0.0, |v| round(v, digits));
        }
        if let Some(tp) = change.tp {
            self.tp = tp.map_or(0.0, |v| round(v, digits));
        }
    }

    pub fn set_size(&mut self, value: f64) {
        if value > 0.0 && value.is_finite() {
            self.sizing.set_value(value);
        }
    }

    /// A long or short position drawing's entry, stop and target.
    pub fn fill_from_drawing(&mut self, side: Side, entry: f64, stop: f64, target: f64, spec: &Spec) {
        self.side = side;
        let market = if side == Side::Buy { spec.ask } else { spec.bid };
        self.pending = (entry - market).abs() > spec.tick_size / 2.0;
        self.price = round(entry, spec.digits);
        self.sl = round(stop, spec.digits);
        self.tp = round(target, spec.digits);
    }

    fn set_up(&self) -> bool {
        self.one_click || self.pending || self.sl > 0.0 || self.tp > 0.0
    }

    fn clear(&mut self) {
        self.price = 0.0;
        self.sl = 0.0;
        self.tp = 0.0;
        self.one_click = false;
    }

    /// The chart in front shows `symbol`. A ticket set up elsewhere stays until cancelled or sent.
    pub fn on_symbol(&mut self, symbol: &str) {
        if symbol == self.symbol || (!self.symbol.is_empty() && self.set_up()) {
            return;
        }
        self.symbol = symbol.to_string();
        self.clear();
    }

    /// A clean market ticket on the active chart's symbol (after a send, a close or an opening).
    pub fn fresh(&mut self, symbol: &str) {
        self.pending = false;
        self.clear();
        self.symbol = symbol.to_string();
    }

    /// Opening the panel keeps a ticket that is set up.
    pub fn open(&mut self, symbol: &str) {
        if !self.set_up() {
            self.fresh(symbol);
        }
    }

    /// The order bar's Buy or Sell: a fresh market ticket on the chart.
    pub fn start(&mut self, side: Side, symbol: &str) {
        self.fresh(symbol);
        self.side = side;
        self.one_click = true;
    }
}

/// The order bar: the first press puts a ticket on the chart and arms it once it has a size.
#[derive(Debug, Default)]
pub struct OrderBar {
    /// Side and symbol of the ticket the bar put on the chart, until it is sent or closed.
    own: Option<(Side, String)>,
}

impl OrderBar {
    /// Returns what the press did; none when it only put the ticket on the chart.
    /// `open` is whether the panel or the bar already shows the ticket.
    #[allow(clippy::too_many_arguments)]
    pub fn press(&mut self, side: Side, symbol: &str, open: bool, ticket: &mut Ticket, gate: &mut Gate, ctx: &Context, now: i64, repeat: bool) -> Option<Press> {
        if repeat {
            return Some(Press::Ignored);
        }
        let mine = (open || ticket.one_click) && ticket.symbol == symbol && ticket.side == side;
        if !mine {
            gate.disarm(ticket.tab);
            ticket.start(side, symbol);
        }
        let key = (side, symbol.to_string());
        let t = ticket.read(ctx.snapshot, ctx.spec);
        // The press that puts the ticket on the chart does not complain that it has no SL to size by yet.
        let waits = self.own.as_ref() != Some(&key) && !(t.sizing.is_some_and(|s| s.lots > 0.0)) && !(ticket.sl > 0.0);
        self.own = Some(key);
        (!waits).then(|| ticket.place(gate, ctx, now, repeat))
    }

    /// Puts a fresh ticket's lines on the chart, unarmed: this alone never sends anything.
    pub fn show(&mut self, side: Side, symbol: &str, ticket: &mut Ticket) {
        ticket.start(side, symbol);
        self.own = Some((side, symbol.to_string()));
    }

    pub fn reset(&mut self) {
        self.own = None;
    }

    pub fn owns_ticket(&self) -> bool {
        self.own.is_some()
    }
}

pub fn in_pips(digits: u32) -> bool {
    digits == 3 || digits == 5
}

/// A distance as the order bar reads it: pips on a pair quoted in 3 or 5 digits, else the price.
pub fn bar_distance(entry: f64, exit: f64, digits: u32) -> String {
    let away = (exit - entry).abs();
    if in_pips(digits) {
        zentra_journal::format::format_price(away * 10f64.powi(digits as i32 - 1), 1)
    } else {
        zentra_journal::format::format_price(away, digits as usize)
    }
}

/// Reward for each unit of risk, to one decimal; none without both exits.
pub fn reward_ratio(entry: f64, sl: f64, tp: f64) -> Option<f64> {
    (entry > 0.0 && sl > 0.0 && tp > 0.0 && sl != entry).then(|| round((tp - entry).abs() / (entry - sl).abs(), 1))
}
