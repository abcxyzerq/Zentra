//! Trade lines on the chart: their levels, what their tags read, break-even and tag stacking.

use std::collections::{BTreeMap, HashMap};

use zentra_journal::format::format_price;

use crate::feed::{Deal, Snapshot, Spec};
use crate::paper::{Side, round, to_fixed};
use crate::settings::LineValues;
use crate::ticket::exit_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Entry,
    Sl,
    Tp,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub ticket: i64,
    pub role: Role,
    /// A pending order rather than a position.
    pub pending: bool,
    pub side: Side,
    /// `buy`, `sell`, `buy_limit`, …
    pub kind: String,
    pub price: f64,
    pub digits: u32,
    pub volume: f64,
    pub entry: f64,
    pub sl: f64,
    pub tp: f64,
    /// Floating profit, positions only.
    pub profit: Option<f64>,
}

impl Level {
    pub fn key(&self) -> String {
        format!("{}:{}", self.ticket, match self.role { Role::Entry => "entry", Role::Sl => "sl", Role::Tp => "tp" })
    }
}

/// A position's or order's new levels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    pub ticket: i64,
    pub pending: bool,
    pub price: f64,
    pub sl: f64,
    pub tp: f64,
}

/// In-flight changes per ticket, shown until the snapshot catches up.
pub type Overrides = HashMap<i64, Change>;

fn side_of(word: &str) -> Side {
    if word.starts_with("sell") { Side::Sell } else { Side::Buy }
}

/// The levels of `symbol`'s positions and pending orders.
pub fn trade_levels(snapshot: Option<&Snapshot>, symbol: &str, overrides: &Overrides) -> Vec<Level> {
    let mut out = Vec::new();
    let Some(s) = snapshot else { return out };
    let mut push = |mut base: Level| {
        if let Some(o) = overrides.get(&base.ticket) {
            (base.entry, base.sl, base.tp) = (o.price, o.sl, o.tp);
        }
        for (role, price) in [(Role::Entry, base.entry), (Role::Sl, base.sl), (Role::Tp, base.tp)] {
            if role == Role::Entry || price > 0.0 {
                out.push(Level { role, price, ..base.clone() });
            }
        }
    };
    for p in s.positions.iter().filter(|p| p.symbol.eq_ignore_ascii_case(symbol)) {
        push(Level { ticket: p.ticket, role: Role::Entry, pending: false, side: side_of(&p.side), kind: p.side.clone(), price: p.price, digits: p.digits, volume: p.volume, entry: p.price, sl: p.sl, tp: p.tp, profit: Some(p.profit + p.swap) });
    }
    for o in s.orders.iter().filter(|o| o.symbol.eq_ignore_ascii_case(symbol)) {
        push(Level { ticket: o.ticket, role: Role::Entry, pending: true, side: side_of(&o.kind), kind: o.kind.clone(), price: o.price, digits: o.digits, volume: o.volume, entry: o.price, sl: o.sl, tp: o.tp, profit: None });
    }
    out
}

/// What a stop or target tag shows: the estimated money if the trade exits there.
pub fn exit_worth(level: &Level, entry: f64, spec: Option<&Spec>, symbol: &str) -> Option<String> {
    let spec = spec.filter(|s| level.role != Role::Entry && s.symbol.eq_ignore_ascii_case(symbol))?;
    exit_text(level.side, entry, level.price, level.volume, spec)
}

/// The change that puts `role` at `price` (0 removes). A position's entry never moves; a pending
/// order's stop and target stay where they are.
pub fn move_level(level: &Level, role: Role, price: f64) -> Change {
    let mut c = Change { ticket: level.ticket, pending: level.pending, price: level.entry, sl: level.sl, tp: level.tp };
    match role {
        Role::Sl => c.sl = price,
        Role::Tp => c.tp = price,
        Role::Entry if level.pending => c.price = price,
        Role::Entry => {}
    }
    c
}

/// The buffer break-even leaves past the entry, in R: enough to cover the spread and fees.
pub const BREAKEVEN_R: f64 = 0.1;

pub fn breakeven_price(side: Side, entry: f64, initial_sl: f64, tick_size: f64, digits: u32) -> f64 {
    let dir = if side == Side::Buy { 1.0 } else { -1.0 };
    let risk = if initial_sl > 0.0 { (entry - initial_sl) * dir } else { 0.0 };
    let ticks = if risk > 0.0 && tick_size > 0.0 { (risk * BREAKEVEN_R / tick_size).round() } else { 0.0 };
    round(entry + dir * ticks * tick_size, digits)
}

fn sign(v: f64) -> &'static str {
    if v >= 0.0 { "+" } else { "−" }
}

/// A stop or target in R or percent; none for the money estimate.
pub fn exit_value(mode: LineValues, side: Side, entry: f64, exit: f64, sl: f64) -> Option<String> {
    if mode == LineValues::Money || !(entry > 0.0) || !(exit > 0.0) {
        return None;
    }
    let dir = if side == Side::Buy { 1.0 } else { -1.0 };
    let gain = (exit - entry) * dir;
    if mode == LineValues::Percent {
        return Some(format!("{}{}%", sign(gain), to_fixed((gain / entry * 100.0).abs(), 2)));
    }
    let risk = if sl > 0.0 { (entry - sl) * dir } else { 0.0 };
    (risk > 0.0).then(|| format!("{}{}R", sign(gain), to_fixed((gain / risk).abs(), 2)))
}

/// An open position's entry tag in `mode` at `price`; none for the floating profit.
pub fn entry_value(mode: LineValues, side: Side, entry: f64, price: f64, sl: f64, tp: f64) -> Option<String> {
    if mode == LineValues::Money || !(entry > 0.0) || !(price > 0.0) {
        return None;
    }
    let dir = if side == Side::Buy { 1.0 } else { -1.0 };
    let gain = (price - entry) * dir;
    if mode == LineValues::R {
        let risk = if sl > 0.0 { (entry - sl) * dir } else { 0.0 };
        return (risk > 0.0).then(|| format!("{}{}R", sign(gain), to_fixed((gain / risk).abs(), 2)));
    }
    let target = if tp > 0.0 { (tp - entry) * dir } else { 0.0 };
    (target > 0.0).then(|| format!("{}% to TP", (gain / target * 100.0).round() as i64))
}

/// How many positions' first stops are kept; the oldest tickets go first.
const STOPS_KEPT: usize = 200;

/// The stop each position started with, which stays its 1R after the stop moves.
#[derive(Debug, Default)]
pub struct InitialStops(BTreeMap<i64, f64>);

impl InitialStops {
    pub fn load(text: Option<&str>) -> InitialStops {
        InitialStops(text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default())
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }

    /// Before the position has had a stop on the losing side, its current one.
    pub fn get(&mut self, ticket: i64, side: Side, entry: f64, sl: f64) -> f64 {
        if let Some(&known) = self.0.get(&ticket).filter(|k| **k > 0.0) {
            return known;
        }
        let dir = if side == Side::Buy { 1.0 } else { -1.0 };
        if !(sl > 0.0) || (entry - sl) * dir <= 0.0 {
            return sl;
        }
        self.0.insert(ticket, sl);
        while self.0.len() > STOPS_KEPT {
            self.0.pop_first();
        }
        sl
    }
}

/// The text of a level's tag. `entry` is the trade's entry as shown now.
pub fn tag_text(level: &Level, entry: f64, symbol: &str, spec: Option<&Spec>, mode: LineValues, stops: &mut InitialStops) -> String {
    let now = spec.map_or(0.0, |s| if level.side == Side::Buy { s.bid } else { s.ask });
    let one_r = if level.pending { level.sl } else { stops.get(level.ticket, level.side, entry, level.sl) };
    match level.role {
        Role::Sl | Role::Tp => exit_value(mode, level.side, entry, level.price, one_r)
            .or_else(|| exit_worth(level, entry, spec, symbol))
            .unwrap_or_else(|| format_price(level.price, level.digits as usize)),
        Role::Entry if !level.pending => entry_value(mode, level.side, level.entry, now, one_r, level.tp).unwrap_or_else(|| {
            let profit = level.profit.unwrap_or(0.0);
            format!("{}{}", if profit >= 0.0 { "+" } else { "" }, to_fixed(profit, 2))
        }),
        Role::Entry => {
            let text = level.kind.replacen('_', " ", 1);
            let mut chars = text.chars();
            chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
        }
    }
}

const TAG_ROW_PX: f64 = 22.0;
const TAG_GAP_PX: f64 = 3.0;

/// One line's tag strip: its y, its rank (lower keeps the right edge) and its width.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub y: f64,
    pub rank: u8,
    pub width: f64,
}

/// The distance from the right edge for each row that is stacked; none keeps its place.
pub fn stack_tags(rows: &[Row], base_right: f64) -> Vec<Option<f64>> {
    let mut out = vec![None; rows.len()];
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| rows[a].y.total_cmp(&rows[b].y));
    let mut i = 0;
    while i < order.len() {
        let mut j = i + 1;
        while j < order.len() && rows[order[j]].y - rows[order[j - 1]].y < TAG_ROW_PX {
            j += 1;
        }
        if j - i > 1 {
            let mut stack = order[i..j].to_vec();
            stack.sort_by_key(|&k| rows[k].rank);
            let mut right = base_right;
            for k in stack {
                out[k] = Some(right);
                right += rows[k].width + TAG_GAP_PX;
            }
        }
        i = j;
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub time: i64,
    pub price: f64,
    pub side: Side,
    pub volume: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub from: Fill,
    pub to: Fill,
    pub profit: f64,
}

/// `symbol`'s fills, and a link from each position's first entry to each of its exits.
pub fn closed_trades(deals: &[Deal], symbol: &str) -> (Vec<Fill>, Vec<Link>) {
    let mut fills = Vec::new();
    let mut links = Vec::new();
    let mut entries: HashMap<i64, Fill> = HashMap::new();
    for d in deals.iter().filter(|d| (d.kind == "buy" || d.kind == "sell") && d.symbol.eq_ignore_ascii_case(symbol)) {
        let fill = Fill { time: d.time, price: d.price, side: side_of(&d.kind), volume: d.volume };
        if d.entry == "in" {
            entries.entry(d.position).or_insert_with(|| fill.clone());
        } else if let Some(from) = entries.get(&d.position) {
            links.push(Link { from: from.clone(), to: fill.clone(), profit: d.net() });
        }
        fills.push(fill);
    }
    (fills, links)
}

/// A fill's label: its lots signed by side, and its price.
pub fn fill_label(f: &Fill, digits: u32) -> String {
    format!("{}{} @ {}", if f.side == Side::Buy { '+' } else { '-' }, f.volume, format_price(f.price, digits as usize))
}
