//! A demo account that trades on replayed bars: market and pending orders fill, and stops and
//! targets trigger, as the bars pass through their prices. Bars carry bid prices; a buy fills at
//! the ask, the bid plus the symbol's spread. It has no connection to a terminal.

// Comparisons are negated on purpose: a NaN must fail the check.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};
use zentra_core::Ohlcv;

/// What filling and valuing orders on one symbol needs; the spread is in price units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperSpec {
    pub symbol: String,
    pub digits: u32,
    pub tick_size: f64,
    pub tick_value_profit: f64,
    pub tick_value_loss: f64,
    pub volume_min: f64,
    pub volume_max: f64,
    pub volume_step: f64,
    pub currency_profit: String,
    pub spread: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderType {
    Buy,
    Sell,
    BuyLimit,
    SellLimit,
    BuyStop,
    SellStop,
}

impl OrderType {
    pub fn side(self) -> Side {
        match self {
            Self::Buy | Self::BuyLimit | Self::BuyStop => Side::Buy,
            _ => Side::Sell,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
            Self::BuyLimit => "buy limit",
            Self::SellLimit => "sell limit",
            Self::BuyStop => "buy stop",
            Self::SellStop => "sell stop",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderRequest {
    pub symbol: String,
    #[serde(rename = "type")]
    pub kind: OrderType,
    pub volume: f64,
    #[serde(default)]
    pub price: Option<f64>,
    #[serde(default)]
    pub sl: f64,
    #[serde(default)]
    pub tp: f64,
    #[serde(default)]
    pub comment: String,
}

impl OrderRequest {
    pub fn new(symbol: impl Into<String>, kind: OrderType, volume: f64) -> Self {
        Self { symbol: symbol.into(), kind, volume, price: None, sl: 0.0, tp: 0.0, comment: String::new() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TradeResult {
    pub retcode: u32,
    pub order: i64,
    pub deal: i64,
    pub price: f64,
    pub volume: f64,
}

/// Prices of 0 for `sl` and `tp` mean none.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Position {
    pub ticket: i64,
    pub symbol: String,
    pub side: Side,
    pub volume: f64,
    pub price: f64,
    pub sl: f64,
    pub tp: f64,
    pub digits: u32,
    pub current: f64,
    pub profit: f64,
    pub swap: f64,
    pub time: i64,
    pub magic: i64,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PendingOrder {
    pub ticket: i64,
    pub symbol: String,
    pub digits: u32,
    #[serde(rename = "type")]
    pub kind: OrderType,
    pub volume: f64,
    pub price: f64,
    pub sl: f64,
    pub tp: f64,
    pub time: i64,
    pub magic: i64,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfo {
    pub login: i64,
    pub server: String,
    pub currency: String,
    pub mode: String,
    pub balance: f64,
    pub equity: f64,
    pub margin: f64,
    pub free_margin: f64,
    pub profit: f64,
    pub leverage: f64,
    pub trade_allowed: bool,
    pub trade_blocked: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    pub account: AccountInfo,
    pub positions: Vec<Position>,
    pub orders: Vec<PendingOrder>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExitReason {
    Close,
    Sl,
    Tp,
    Limit,
}

impl ExitReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Sl => "sl",
            Self::Tp => "tp",
            Self::Limit => "limit",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedTrade {
    pub ticket: i64,
    pub symbol: String,
    pub side: Side,
    pub volume: f64,
    pub entry: f64,
    pub exit: f64,
    pub sl: f64,
    pub tp: f64,
    pub open_time: i64,
    pub close_time: i64,
    /// Net of `commission`.
    pub profit: f64,
    /// Commission paid on the entry and the exit (0 when none).
    pub commission: f64,
    /// Largest favorable unrealized excursion while open (account currency, >= 0).
    pub mfe: f64,
    /// Largest adverse unrealized excursion while open (account currency, <= 0).
    pub mae: f64,
    /// Bars elapsed while the position was held (>= 1).
    pub bars: u32,
    pub reason: ExitReason,
    pub digits: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperStats {
    pub trades: usize,
    pub wins: usize,
    pub losses: usize,
    /// Percent of closed trades that made money; `None` before the first.
    pub win_rate: Option<f64>,
    /// Gross profit over gross loss; `None` without a losing trade.
    pub profit_factor: Option<f64>,
    pub expectancy: Option<f64>,
    pub average_win: Option<f64>,
    pub average_loss: Option<f64>,
    pub net_profit: f64,
    /// Largest fall of the closed-trade balance from its peak, in money and percent of that peak.
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Warning {
    pub time: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PropStatus {
    /// The day's equity floor: 5% under the higher of balance and equity at the last day's end.
    pub daily_floor: f64,
    /// The fixed floor 10% under the starting balance.
    pub overall_floor: f64,
    /// Why the account was closed, once a limit is reached.
    pub terminated: Option<String>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Copy)]
pub struct Quote {
    pub bid: f64,
    pub ask: f64,
}

/// One fill, as the commission function sees it.
#[derive(Debug, Clone, Copy)]
pub struct Fill<'a> {
    pub symbol: &'a str,
    pub volume: f64,
    pub price: f64,
}

pub type Commission = Box<dyn Fn(Fill) -> f64 + Send>;

pub struct PaperOptions {
    pub balance: f64,
    /// Apply the prop firm rules: daily and overall loss limits, and the conduct checks.
    pub prop: bool,
    pub leverage: f64,
    /// Price units a market fill, a close and a stop loss fill worse than their price.
    pub slippage: f64,
    /// The commission of one fill; a position pays it for entry and exit when it closes.
    pub commission: Option<Commission>,
}

impl Default for PaperOptions {
    fn default() -> Self {
        Self { balance: 10_000.0, prop: false, leverage: 100.0, slippage: 0.0, commission: None }
    }
}

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

/// Year, month and day of a count of days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Days since 1970-01-01 of a calendar date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The day of the `n`th Sunday (from 1) of a month, as days since 1970.
fn sunday(y: i64, m: u32, n: i64) -> i64 {
    let first = days_from_civil(y, m, 1);
    // 1970-01-01 was a Thursday.
    first + (7 - (first + 4).rem_euclid(7)) % 7 + 7 * (n - 1)
}

/// New York's offset from UTC at `time`, by the US daylight-saving rules of 1987 onwards.
fn new_york_offset(time: i64) -> i64 {
    let year = civil_from_days(time.div_euclid(DAY_MS)).0;
    let (start, end) = if year >= 2007 {
        (sunday(year, 3, 2), sunday(year, 11, 1))
    } else {
        // First Sunday of April to the last Sunday of October.
        (sunday(year, 4, 1), sunday(year, 11, 1) - 7)
    };
    let dst = time >= start * DAY_MS + 7 * HOUR_MS && time < end * DAY_MS + 6 * HOUR_MS;
    if dst { -4 * HOUR_MS } else { -5 * HOUR_MS }
}

fn server_day_number(time: i64) -> i64 {
    let shifted = time.saturating_add(7 * HOUR_MS);
    shifted.saturating_add(new_york_offset(shifted)).div_euclid(DAY_MS)
}

/// Where the prop firm's day turns: 00:00 server time, which is 17:00 in New York on brokers that
/// follow US daylight saving.
pub fn server_day(time: i64) -> String {
    let (y, m, d) = civil_from_days(server_day_number(time));
    format!("{y:04}-{m:02}-{d:02}")
}

/// A number written with `digits` decimals, halves of the exact binary value rounding away from
/// zero, so that saved and shown figures match the ones written before.
pub fn to_fixed(v: f64, digits: u32) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let v = if v == 0.0 { 0.0 } else { v };
    if v.abs() >= 1e21 {
        return format!("{v:e}").replace('e', "e+");
    }
    // An exact half needs v * 2^(digits + 1) to be an odd integer; the formatter would round it to even.
    let y = v.abs() * 2f64.powi(digits as i32 + 1);
    if !(y.fract() == 0.0 && y % 2.0 == 1.0) {
        return format!("{v:.prec$}", prec = digits as usize);
    }
    // Such a value has exactly one decimal more, a 5: drop it and carry one up.
    let mut s = format!("{v:.prec$}", prec = digits as usize + 1).into_bytes();
    s.pop();
    if s.last() == Some(&b'.') {
        s.pop();
    }
    let first = usize::from(v < 0.0);
    let mut i = s.len();
    loop {
        if i == first {
            s.insert(first, b'1');
            break;
        }
        i -= 1;
        match s[i] {
            b'9' => s[i] = b'0',
            b'.' => {}
            _ => {
                s[i] += 1;
                break;
            }
        }
    }
    String::from_utf8_lossy(&s).into_owned()
}

/// `v` rounded to `digits` decimals, without a string on the common path: it runs on every bar.
pub fn round(v: f64, digits: u32) -> f64 {
    let f = 10f64.powi(digits as i32);
    let x = v.abs() * f;
    // A product within float error of a half can round either way, so the decimal rounding settles it.
    if !(x < 1e15) || (x - x.floor() - 0.5).abs() <= x * 1e-15 + 1e-12 {
        return to_fixed(v, digits).parse().unwrap_or(v);
    }
    let r = x.round() / f;
    if v < 0.0 { -r } else { r }
}

const DAILY_LOSS: f64 = 0.05;
const OVERALL_LOSS: f64 = 0.1;
const SHORT_HOLD_MS: i64 = 60_000;
const BURST_WINDOW_MS: i64 = 60_000;
const BURST_LIMIT: usize = 5;
const LOT_SPIKE: f64 = 3.0;
const MARGIN_SHARE: f64 = 0.5;
/// Tickets far above a live terminal's, so a demo ticket never matches a real one.
const FIRST_TICKET: i64 = 900_000_001;
const DONE: u32 = 10_009;

struct Market {
    symbol: String,
    spec: Option<PaperSpec>,
    /// The newest bar, so an update to it only adds what is new. Its close is the bid.
    bar: Option<Ohlcv>,
    bars: u32,
}

struct Track {
    mfe: f64,
    mae: f64,
    open_bar: u32,
}

pub struct PaperAccount {
    pub start_balance: f64,
    pub prop: bool,
    pub leverage: f64,
    slip: f64,
    fee: Option<Commission>,
    pub balance: f64,
    pub positions: Vec<Position>,
    pub orders: Vec<PendingOrder>,
    pub history: Vec<ClosedTrade>,
    /// Replay time of the newest bar processed (epoch ms).
    pub time: i64,
    markets: Vec<Market>,
    open_track: HashMap<i64, Track>,
    next_ticket: i64,
    day: Option<i64>,
    day_ref: f64,
    terminated: Option<String>,
    warnings: Vec<Warning>,
    actions: VecDeque<i64>,
}

fn profit_at(spec: Option<&PaperSpec>, p: &Position, price: f64) -> f64 {
    let Some(spec) = spec.filter(|s| s.tick_size > 0.0) else { return 0.0 };
    let diff = if p.side == Side::Buy { price - p.price } else { p.price - price };
    let ticks = diff / spec.tick_size;
    ticks * if ticks >= 0.0 { spec.tick_value_profit } else { spec.tick_value_loss } * p.volume
}

impl PaperAccount {
    pub fn new(opts: PaperOptions) -> Self {
        Self {
            start_balance: opts.balance,
            prop: opts.prop,
            leverage: opts.leverage,
            slip: opts.slippage,
            fee: opts.commission,
            balance: opts.balance,
            positions: Vec::new(),
            orders: Vec::new(),
            history: Vec::new(),
            time: 0,
            markets: Vec::new(),
            open_track: HashMap::new(),
            next_ticket: FIRST_TICKET,
            day: None,
            day_ref: opts.balance,
            terminated: None,
            warnings: Vec::new(),
            actions: VecDeque::new(),
        }
    }

    fn index(&self, symbol: &str) -> Option<usize> {
        self.markets.iter().position(|m| m.symbol.eq_ignore_ascii_case(symbol))
    }

    fn market(&mut self, symbol: &str) -> usize {
        self.index(symbol).unwrap_or_else(|| {
            self.markets.push(Market { symbol: symbol.to_string(), spec: None, bar: None, bars: 0 });
            self.markets.len() - 1
        })
    }

    pub fn set_spec(&mut self, spec: PaperSpec) {
        let i = self.market(&spec.symbol);
        self.markets[i].spec = Some(spec);
    }

    pub fn spec_of(&self, symbol: &str) -> Option<&PaperSpec> {
        self.markets[self.index(symbol)?].spec.as_ref()
    }

    pub fn quote(&self, symbol: &str) -> Option<Quote> {
        let m = &self.markets[self.index(symbol)?];
        let bid = m.bar?.close;
        // The spread known now: a price can arrive before the symbol's details do.
        Some(Quote { bid, ask: bid + m.spec.as_ref().map_or(0.0, |s| s.spread) })
    }

    /// Open time of the newest bar of `symbol` the account has seen.
    pub fn last_bar_time(&self, symbol: &str) -> Option<i64> {
        self.markets[self.index(symbol)?].bar.map(|b| b.time_ms)
    }

    /// The open positions valued at the latest quotes, plus the balance.
    pub fn equity(&self) -> f64 {
        self.balance + self.positions.iter().map(|p| p.profit).sum::<f64>()
    }

    /// Margin the open positions hold at the account's leverage.
    pub fn margin(&self) -> f64 {
        self.positions.iter().map(|p| self.margin_of(&p.symbol, p.volume, p.price)).sum()
    }

    pub fn trade_blocked(&self) -> &str {
        self.terminated.as_deref().unwrap_or("")
    }

    pub fn prop_status(&self) -> PropStatus {
        PropStatus {
            daily_floor: self.day_ref * (1.0 - DAILY_LOSS),
            overall_floor: self.start_balance * (1.0 - OVERALL_LOSS),
            terminated: self.terminated.clone(),
            warnings: self.warnings.clone(),
        }
    }

    /// A replayed bar of `symbol`: a new one, or an update to the newest one (a tick), whose high
    /// and low cover the whole bar so far. Fills pending orders, then closes positions at their
    /// stop or target, then revalues everything at the close.
    pub fn bar(&mut self, symbol: &str, bar: &Ohlcv) {
        let mi = self.market(symbol);
        let market = &mut self.markets[mi];
        let prev = market.bar;
        if prev.is_some_and(|p| bar.time_ms < p.time_ms) {
            return; // time only moves forward
        }
        let mut span = *bar;
        match prev {
            // An update to the bar already seen adds only the prices traded since: from its last
            // close to the new close, and any new extreme.
            Some(p) if bar.time_ms <= p.time_ms => {
                span.open = p.close;
                span.high = if bar.high > p.high { bar.high } else { p.close.max(bar.close) };
                span.low = if bar.low < p.low { bar.low } else { p.close.min(bar.close) };
            }
            _ => market.bars += 1,
        }
        market.bar = Some(*bar);
        let spread = market.spec.as_ref().map_or(0.0, |s| s.spread);
        let has_spec = market.spec.is_some();
        let advanced = bar.time_ms > self.time;
        if advanced {
            self.time = bar.time_ms;
        }
        if self.prop && (advanced || self.day.is_none()) {
            self.roll_day();
        }
        if !has_spec || self.terminated.is_some() {
            self.revalue();
            return;
        }
        let opened = if self.orders.is_empty() { HashSet::new() } else { self.fill_orders(mi, &span, spread) };
        if !self.positions.is_empty() {
            self.track_excursions(mi, &span, spread, &opened);
            self.exit_positions(mi, &span, spread, &opened);
            self.revalue();
        }
        if self.prop {
            self.check_limits(mi, &span, spread);
        }
    }

    pub fn place(&mut self, req: &OrderRequest) -> Result<TradeResult, String> {
        self.not_terminated()?;
        let (symbol, digits) = match self.spec_of(&req.symbol) {
            Some(s) => (s.symbol.clone(), s.digits),
            None => return Err(format!("The details of {} are not loaded yet. Connect MetaTrader 5 to trade it in replay.", req.symbol)),
        };
        let quote = self.quote(&req.symbol).ok_or_else(|| format!("No replay price for {} yet.", req.symbol))?;
        if !(req.volume > 0.0) {
            return Err("The volume must be above zero.".into());
        }
        let market = matches!(req.kind, OrderType::Buy | OrderType::Sell);
        let side = req.kind.side();
        let price = match (market, side) {
            (true, Side::Buy) => quote.ask + self.slip,
            (true, Side::Sell) => quote.bid - self.slip,
            (false, _) => req.price.unwrap_or(0.0),
        };
        if !(price > 0.0) {
            return Err("A pending order needs a price.".into());
        }
        check_stops(side, price, req.sl, req.tp)?;
        if market {
            self.check_margin(&req.symbol, req.volume, price)?;
        } else {
            check_pending_side(req.kind, price, quote)?;
        }
        self.conduct(Some(req.volume));
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        if market {
            self.open(ticket, symbol, side, req.volume, price, req.sl, req.tp);
            self.revalue();
            return Ok(TradeResult { retcode: DONE, order: ticket, deal: ticket, price, volume: req.volume });
        }
        self.orders.push(PendingOrder {
            ticket,
            symbol: symbol.clone(),
            digits,
            kind: req.kind,
            volume: req.volume,
            price,
            sl: req.sl,
            tp: req.tp,
            time: self.time,
            magic: 0,
            comment: req.comment.clone(),
        });
        self.bracket_check(&symbol);
        Ok(TradeResult { retcode: DONE, order: ticket, deal: 0, price, volume: req.volume })
    }

    fn position(&self, ticket: i64) -> Result<usize, String> {
        self.positions.iter().position(|p| p.ticket == ticket).ok_or_else(|| format!("Position #{ticket} is not open."))
    }

    fn order(&self, ticket: i64) -> Result<usize, String> {
        self.orders.iter().position(|o| o.ticket == ticket).ok_or_else(|| format!("Order #{ticket} is not pending."))
    }

    pub fn close_position(&mut self, ticket: i64) -> Result<TradeResult, String> {
        self.not_terminated()?;
        let i = self.position(ticket)?;
        let p = &self.positions[i];
        let q = self.quote(&p.symbol).ok_or("No replay price for this position.")?;
        let price = if p.side == Side::Buy { q.bid - self.slip } else { q.ask + self.slip };
        let volume = p.volume;
        self.conduct(None);
        self.exit(i, price, ExitReason::Close);
        self.revalue();
        Ok(TradeResult { retcode: DONE, order: ticket, deal: ticket, price, volume })
    }

    pub fn cancel_order(&mut self, ticket: i64) -> Result<TradeResult, String> {
        self.not_terminated()?;
        let i = self.order(ticket)?;
        self.conduct(None);
        let o = self.orders.remove(i);
        Ok(TradeResult { retcode: DONE, order: ticket, deal: 0, price: o.price, volume: o.volume })
    }

    pub fn modify_position(&mut self, ticket: i64, sl: f64, tp: f64) -> Result<TradeResult, String> {
        self.not_terminated()?;
        let i = self.position(ticket)?;
        let p = &self.positions[i];
        let q = self.quote(&p.symbol).ok_or("No replay price for this position.")?;
        check_stops(p.side, if p.side == Side::Buy { q.bid } else { q.ask }, sl, tp)?;
        self.conduct(None);
        let p = &mut self.positions[i];
        p.sl = sl;
        p.tp = tp;
        Ok(TradeResult { retcode: DONE, order: ticket, deal: 0, price: p.price, volume: p.volume })
    }

    pub fn modify_order(&mut self, ticket: i64, price: f64, sl: f64, tp: f64) -> Result<TradeResult, String> {
        self.not_terminated()?;
        let i = self.order(ticket)?;
        check_stops(self.orders[i].kind.side(), price, sl, tp)?;
        self.conduct(None);
        let o = &mut self.orders[i];
        o.price = price;
        o.sl = sl;
        o.tp = tp;
        Ok(TradeResult { retcode: DONE, order: ticket, deal: 0, price, volume: o.volume })
    }

    pub fn snapshot(&self) -> Snapshot {
        let equity = self.equity();
        let margin = self.margin();
        Snapshot {
            account: AccountInfo {
                login: 0,
                server: "Replay".into(),
                currency: "USD".into(),
                mode: "demo".into(),
                balance: self.balance,
                equity,
                margin,
                free_margin: equity - margin,
                profit: equity - self.balance,
                leverage: self.leverage,
                trade_allowed: self.terminated.is_none(),
                trade_blocked: self.trade_blocked().into(),
            },
            positions: self.positions.clone(),
            orders: self.orders.clone(),
        }
    }

    pub fn stats(&self) -> PaperStats {
        let (mut wins, mut losses, mut gross_win, mut gross_loss, mut sum) = (0usize, 0usize, 0.0, 0.0, 0.0);
        let (mut peak, mut running) = (self.start_balance, self.start_balance);
        let (mut max_drawdown, mut max_drawdown_pct) = (0.0, 0.0);
        for t in &self.history {
            let r = t.profit;
            sum += r;
            if r > 0.0 {
                wins += 1;
                gross_win += r;
            } else if r < 0.0 {
                losses += 1;
                gross_loss -= r;
            }
            running += r;
            peak = f64::max(peak, running);
            if peak - running > max_drawdown {
                max_drawdown = peak - running;
                max_drawdown_pct = (peak - running) / peak * 100.0;
            }
        }
        let trades = self.history.len();
        let per = |n: usize, v: f64| (n > 0).then(|| v / n as f64);
        PaperStats {
            trades,
            wins,
            losses,
            win_rate: per(trades, wins as f64 * 100.0),
            profit_factor: (gross_loss > 0.0).then(|| gross_win / gross_loss),
            expectancy: per(trades, sum),
            average_win: per(wins, gross_win),
            average_loss: per(losses, -gross_loss),
            net_profit: self.balance - self.start_balance,
            max_drawdown,
            max_drawdown_pct,
        }
    }

    fn not_terminated(&self) -> Result<(), String> {
        match &self.terminated {
            Some(why) => Err(format!("The account is closed: {why}")),
            None => Ok(()),
        }
    }

    fn margin_of(&self, symbol: &str, volume: f64, price: f64) -> f64 {
        match self.spec_of(symbol) {
            // The position's worth in the account currency, at the tick value of the moment.
            Some(s) if s.tick_size > 0.0 => price / s.tick_size * s.tick_value_profit * volume / self.leverage,
            _ => 0.0,
        }
    }

    /// Why a market order of `volume` at `price` would be refused for margin, if it would.
    pub fn margin_refusal(&self, symbol: &str, volume: f64, price: f64) -> Option<String> {
        let need = self.margin_of(symbol, volume, price);
        let free = self.equity() - self.margin();
        (need > free).then(|| format!("Not enough free margin: {} USD needed at 1:{}, {} USD free.", to_fixed(need, 2), self.leverage, to_fixed(free, 2)))
    }

    fn check_margin(&mut self, symbol: &str, volume: f64, price: f64) -> Result<(), String> {
        if let Some(refusal) = self.margin_refusal(symbol, volume, price) {
            return Err(refusal);
        }
        let need = self.margin_of(symbol, volume, price);
        if self.prop && self.margin() + need > MARGIN_SHARE * self.equity() {
            self.warn(format!("Overleveraging: the open positions hold more than {}% of the equity as margin.", MARGIN_SHARE * 100.0));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn open(&mut self, ticket: i64, symbol: String, side: Side, volume: f64, price: f64, sl: f64, tp: f64) {
        let m = self.index(&symbol).map(|i| &self.markets[i]);
        let digits = m.and_then(|m| m.spec.as_ref()).map_or(0, |s| s.digits);
        let open_bar = m.map_or(0, |m| m.bars);
        self.positions.push(Position { ticket, symbol, side, volume, price, sl, tp, digits, current: price, profit: 0.0, swap: 0.0, time: self.time, magic: 0, comment: String::new() });
        self.open_track.insert(ticket, Track { mfe: 0.0, mae: 0.0, open_bar });
    }

    fn track_excursions(&mut self, mi: usize, bar: &Ohlcv, spread: f64, opened: &HashSet<i64>) {
        let market = &self.markets[mi];
        for p in &self.positions {
            if !p.symbol.eq_ignore_ascii_case(&market.symbol) {
                continue;
            }
            let Some(track) = self.open_track.get_mut(&p.ticket) else { continue };
            let buy = p.side == Side::Buy;
            let low = if buy { bar.low } else { bar.low + spread };
            let high = if buy { bar.high } else { bar.high + spread };
            // Clamp excursions to stop/target when this bar hits them so MFE/MAE never look past the exit.
            let (floor, cap) = if buy { (p.sl, p.tp) } else { (p.tp, p.sl) };
            let eff_low = if floor > 0.0 && low < floor { floor } else { low };
            let eff_high = if cap > 0.0 && high > cap { cap } else { high };
            let fresh = opened.contains(&p.ticket);
            let (fav, adv) = if buy {
                (if fresh { p.price.max(eff_high) } else { eff_high }, if fresh { p.price.min(eff_low) } else { eff_low })
            } else {
                (if fresh { p.price.min(eff_low) } else { eff_low }, if fresh { p.price.max(eff_high) } else { eff_high })
            };
            track.mfe = track.mfe.max(profit_at(market.spec.as_ref(), p, fav));
            track.mae = track.mae.min(profit_at(market.spec.as_ref(), p, adv));
        }
    }

    fn exit(&mut self, index: usize, price: f64, reason: ExitReason) {
        let p = self.positions.remove(index);
        let commission = self.fee.as_ref().map_or(0.0, |fee| {
            fee(Fill { symbol: &p.symbol, volume: p.volume, price: p.price }) + fee(Fill { symbol: &p.symbol, volume: p.volume, price })
        });
        let market = self.index(&p.symbol).map(|i| &self.markets[i]);
        let raw = profit_at(market.and_then(|m| m.spec.as_ref()), &p, price);
        let cur_bars = market.map_or(0, |m| m.bars);
        let profit = round(raw - commission, 2);
        self.balance = round(self.balance + profit, 2);
        let track = self.open_track.remove(&p.ticket);
        let mfe = round(track.as_ref().map_or(0.0, |t| t.mfe).max(raw).max(0.0), 2);
        let mae = round(track.as_ref().map_or(0.0, |t| t.mae).min(raw).min(0.0), 2);
        let bars = cur_bars.saturating_sub(track.map_or(cur_bars, |t| t.open_bar)).max(1);
        let ticket = p.ticket;
        let held = self.time - p.time;
        self.history.push(ClosedTrade {
            ticket,
            symbol: p.symbol,
            side: p.side,
            volume: p.volume,
            entry: p.price,
            exit: price,
            sl: p.sl,
            tp: p.tp,
            open_time: p.time,
            close_time: self.time,
            profit,
            commission: if commission == 0.0 { 0.0 } else { round(commission, 2) },
            mfe,
            mae,
            bars,
            reason,
            digits: p.digits,
        });
        if self.prop && reason != ExitReason::Limit && held < SHORT_HOLD_MS {
            self.warn(format!("Tick scalping: #{ticket} was held under a minute."));
        }
    }

    /// Fills the pending orders the bar reaches; returns the tickets it opened.
    fn fill_orders(&mut self, mi: usize, bar: &Ohlcv, spread: f64) -> HashSet<i64> {
        let mut opened = HashSet::new();
        let mut i = 0;
        while i < self.orders.len() {
            let o = &self.orders[i];
            let fill = if !o.symbol.eq_ignore_ascii_case(&self.markets[mi].symbol) {
                None
            } else {
                match o.kind {
                    OrderType::BuyLimit if bar.low + spread <= o.price => Some(o.price.min(bar.open + spread)),
                    OrderType::BuyStop if bar.high + spread >= o.price => Some(o.price.max(bar.open + spread)),
                    OrderType::SellLimit if bar.high >= o.price => Some(o.price.max(bar.open)),
                    OrderType::SellStop if bar.low <= o.price => Some(o.price.min(bar.open)),
                    _ => None,
                }
            };
            let Some(fill) = fill else {
                i += 1;
                continue;
            };
            let o = self.orders.remove(i);
            opened.insert(o.ticket);
            self.open(o.ticket, o.symbol, o.kind.side(), o.volume, fill, o.sl, o.tp);
        }
        opened
    }

    /// A stop or target inside the bar's range closes the position there; with both inside, the
    /// stop is taken (the bar alone cannot say which came first).
    fn exit_positions(&mut self, mi: usize, bar: &Ohlcv, spread: f64, opened: &HashSet<i64>) {
        let mut i = 0;
        while i < self.positions.len() {
            let p = &self.positions[i];
            if !p.symbol.eq_ignore_ascii_case(&self.markets[mi].symbol) {
                i += 1;
                continue;
            }
            let buy = p.side == Side::Buy;
            let low = if buy { bar.low } else { bar.low + spread };
            let high = if buy { bar.high } else { bar.high + spread };
            let bar_open = if buy { bar.open } else { bar.open + spread };
            // A position this bar opened was not there at the bar's open: it can only gap from its entry.
            let open = match (opened.contains(&p.ticket), buy) {
                (false, _) => bar_open,
                (true, true) => p.price - spread,
                (true, false) => p.price + spread,
            };
            let sl_hit = p.sl > 0.0 && if buy { low <= p.sl } else { high >= p.sl };
            let tp_hit = p.tp > 0.0 && if buy { high >= p.tp } else { low <= p.tp };
            if sl_hit {
                let price = if buy { p.sl.min(open) - self.slip } else { p.sl.max(open) + self.slip };
                self.exit(i, price, ExitReason::Sl);
            } else if tp_hit {
                let price = if buy { p.tp.max(open) } else { p.tp.min(open) };
                self.exit(i, price, ExitReason::Tp);
            } else {
                i += 1;
            }
        }
    }

    fn revalue(&mut self) {
        for p in &mut self.positions {
            let Some(m) = self.markets.iter().find(|m| m.symbol.eq_ignore_ascii_case(&p.symbol)) else { continue };
            let Some(bar) = m.bar else { continue };
            let spread = m.spec.as_ref().map_or(0.0, |s| s.spread);
            p.current = if p.side == Side::Buy { bar.close } else { bar.close + spread };
            p.profit = round(profit_at(m.spec.as_ref(), p, p.current), 2);
        }
    }

    fn roll_day(&mut self) {
        let day = server_day_number(self.time);
        if self.day == Some(day) {
            return;
        }
        // The day's limit counts from the higher of the balance and equity at the day's end.
        if self.day.is_some() {
            self.day_ref = self.balance.max(self.equity());
        }
        self.day = Some(day);
    }

    /// Floating losses count: the equity is held against both floors at the bar's low and at its
    /// high, every position on this market valued at the same price (a hedge loses at one end only).
    /// Reaching a floor closes the account there.
    fn check_limits(&mut self, mi: usize, bar: &Ohlcv, spread: f64) {
        let market = &self.markets[mi];
        let on = |p: &Position| p.symbol.eq_ignore_ascii_case(&market.symbol);
        let exit_at = |p: &Position, bid: f64| if !on(p) { p.current } else if p.side == Side::Buy { bid } else { bid + spread };
        let equity_at = |bid: f64| {
            self.balance + self.positions.iter().map(|p| if on(p) { profit_at(market.spec.as_ref(), p, exit_at(p, bid)) } else { p.profit }).sum::<f64>()
        };
        let (low, high) = (equity_at(bar.low), equity_at(bar.high));
        let worst_bid = if low <= high { bar.low } else { bar.high };
        let worst = low.min(high);
        let status = self.prop_status();
        let hit = if worst <= status.overall_floor {
            format!("the maximum overall loss ({}%) was reached", OVERALL_LOSS * 100.0)
        } else if worst <= status.daily_floor {
            format!("the maximum daily loss ({}%) was reached", DAILY_LOSS * 100.0)
        } else {
            return;
        };
        let prices: Vec<f64> = self.positions.iter().map(|p| exit_at(p, worst_bid)).collect();
        for price in prices {
            self.exit(0, price, ExitReason::Limit);
        }
        self.orders.clear();
        self.warnings.push(Warning { time: self.time, text: format!("Account closed: {hit}.") });
        self.terminated = Some(hit);
    }

    fn warn(&mut self, text: String) {
        if self.warnings.iter().any(|w| w.text == text && self.time - w.time < BURST_WINDOW_MS) {
            return;
        }
        self.warnings.push(Warning { time: self.time, text });
    }

    /// The conduct checks a prop firm reviews: bursts of requests and lot sizes far from the usual.
    /// `placing` is the volume of a new order.
    fn conduct(&mut self, placing: Option<f64>) {
        if !self.prop {
            return;
        }
        self.actions.push_back(self.time);
        while self.actions.front().is_some_and(|&t| self.time - t > BURST_WINDOW_MS) {
            self.actions.pop_front();
        }
        if self.actions.len() > BURST_LIMIT {
            self.warn(format!("Request spam: more than {BURST_LIMIT} orders, changes or closes within a minute."));
        }
        let Some(volume) = placing else { return };
        let mut lots: Vec<f64> = self.history.iter().map(|t| t.volume).collect();
        lots.sort_by(f64::total_cmp);
        if lots.len() >= 3 {
            let median = lots[lots.len() / 2];
            if volume > LOT_SPIKE * median {
                self.warn(format!("Unusual lot size: {volume} lots against a usual {median}."));
            }
        }
    }

    /// A buy stop and a sell stop waiting on one symbol at once is a news bracket.
    fn bracket_check(&mut self, symbol: &str) {
        if !self.prop {
            return;
        }
        let has = |kind| self.orders.iter().any(|o| o.symbol == symbol && o.kind == kind);
        if has(OrderType::BuyStop) && has(OrderType::SellStop) {
            self.warn(format!("News bracketing: a buy stop and a sell stop wait on {symbol} together."));
        }
    }
}

fn check_stops(side: Side, price: f64, sl: f64, tp: f64) -> Result<(), String> {
    let buy = side == Side::Buy;
    let up = if buy { 1.0 } else { -1.0 };
    if sl > 0.0 && (sl - price) * up >= 0.0 {
        return Err(format!("The stop loss must sit {} the entry.", if buy { "below" } else { "above" }));
    }
    if tp > 0.0 && (tp - price) * up <= 0.0 {
        return Err(format!("The take profit must sit {} the entry.", if buy { "above" } else { "below" }));
    }
    Ok(())
}

fn check_pending_side(kind: OrderType, price: f64, q: Quote) -> Result<(), String> {
    let ok = match kind {
        OrderType::BuyLimit => price < q.ask,
        OrderType::BuyStop => price > q.ask,
        OrderType::SellLimit => price > q.bid,
        _ => price < q.bid,
    };
    if ok { Ok(()) } else { Err(format!("A {} at {price} would fill at once; send a market order instead.", kind.words())) }
}
