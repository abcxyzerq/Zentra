//! The figures and series of one run. Closed trades take the journal's trade shape, so the
//! journal's statistics and breakdowns read them as they read real trades.

use std::collections::{BTreeMap, HashSet};

use zentra_journal::time::Zone;
use zentra_journal::{BreakdownRow, Dimension, JournalStats, JournalTrade, breakdown, journal_stats};
use zentra_trading::paper::{civil_from_days, to_fixed};

use crate::backtest::BacktestResult;
use crate::compare::Point;
use crate::monte_carlo::McTrade;
use crate::reconcile::Direction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Profit,
    Loss,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReturnBucket {
    /// The lower edge, in % of the starting balance.
    pub label: String,
    pub value: u32,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TradeDetailRow {
    pub key: String,
    pub num: usize,
    pub side: Direction,
    pub opened_at: i64,
    pub closed_at: i64,
    pub entry: f64,
    pub exit: f64,
    pub volume: f64,
    pub net: f64,
    pub mfe: f64,
    pub mae: f64,
    pub bars: u32,
    pub cum_net: f64,
    pub reason: String,
    pub commission: f64,
}

impl TradeDetailRow {
    pub fn mc(&self) -> McTrade {
        McTrade { net: self.net, mae: self.mae }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DailyPnl {
    pub day: String,
    pub label: String,
    pub net: f64,
    pub trades: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeekdayPnl {
    pub day_index: usize,
    pub label: &'static str,
    pub net: f64,
    pub trades: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PnlBin {
    pub min: f64,
    pub max: f64,
    pub label: String,
    pub count: u32,
    pub neg: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PnlMarkers {
    pub avg_win: Option<f64>,
    pub avg_loss: Option<f64>,
    pub avg_trade: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PerfSide {
    pub net_profit: f64,
    pub cagr: Option<f64>,
    pub gross_profit: f64,
    pub gross_loss: f64,
    pub profit_factor: Option<f64>,
    pub avg_pnl_per_day: f64,
    pub avg_pnl_per_week: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub calmar: f64,
    pub sharpe: f64,
    pub sortino: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TradeSide {
    pub closed: usize,
    pub wins: usize,
    pub losses: usize,
    pub breakeven: usize,
    pub win_rate: Option<f64>,
    pub avg_pnl: Option<f64>,
    pub avg_win: Option<f64>,
    pub avg_loss: Option<f64>,
    pub largest_win: Option<f64>,
    pub largest_loss: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DurationSide {
    pub avg_duration_bars: f64,
    pub avg_win_duration_bars: f64,
    pub avg_loss_duration_bars: f64,
    pub avg_trades_per_day: f64,
    pub avg_trades_per_week: f64,
    pub longest_trade_bars: u32,
    pub shortest_trade_bars: u32,
    pub longest_win_streak_bars: u32,
    pub longest_loss_streak_bars: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sides<T> {
    pub all: T,
    pub long: T,
    pub short: T,
}

#[derive(Debug, Clone)]
pub struct Analytics {
    pub capital: f64,
    pub trade_details: Vec<TradeDetailRow>,
    pub daily_pnl: Vec<DailyPnl>,
    pub weekday_pnl: Vec<WeekdayPnl>,
    pub pnl_bins: Vec<PnlBin>,
    pub pnl_markers: PnlMarkers,
    pub performance: Sides<PerfSide>,
    pub trades_analysis: Sides<TradeSide>,
    pub duration: Sides<DurationSide>,
}

#[derive(Debug, Clone)]
pub struct BacktestReport {
    pub trades: Vec<JournalTrade>,
    pub stats: JournalStats,
    /// Net P&L over the starting balance.
    pub net_pct: f64,
    pub gross_profit: f64,
    pub gross_loss: f64,
    /// The deepest fall of equity from its high, open trades included, and over that high.
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    /// Equity minus the starting balance, per bar.
    pub equity: Vec<Point>,
    /// Equity minus its running high (0 or below).
    pub drawdown: Vec<Point>,
    pub returns: Vec<ReturnBucket>,
    /// The average loss and win on the `returns` axis (0: the first bucket's start).
    pub return_markers: Vec<(f64, Tone)>,
    pub sides: Vec<BreakdownRow>,
    pub analytics: Analytics,
}

/// A round bucket width for about six buckets a side: 1, 2 or 5 times a power of ten.
fn nice_step(span: f64) -> f64 {
    let raw = if span / 6.0 == 0.0 { 1.0 } else { span / 6.0 };
    let mag = 10f64.powi(raw.log10().floor() as i32);
    let n = raw / mag;
    (if n <= 1.0 { 1.0 } else if n <= 2.0 { 2.0 } else if n <= 5.0 { 5.0 } else { 10.0 }) * mag
}

/// A loss falls in a bucket under zero, a win or flat trade in one from zero up.
fn bucket(v: f64, step: f64) -> i64 {
    if v < 0.0 { -((-v / step).ceil() as i64) } else { (v / step).floor() as i64 }
}

const DAY_MS: i64 = 86_400_000;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn utc_day(t: i64) -> i64 {
    t.div_euclid(DAY_MS)
}

fn day_key(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

fn perf_side(rows: &[&TradeDetailRow], balance: f64, span_days: f64, dd: Option<(f64, f64)>, daily: Option<&[f64]>) -> PerfSide {
    let mut s = PerfSide::default();
    let mut by_day: BTreeMap<i64, f64> = BTreeMap::new();
    // The order days first appear in, as the sums of their returns are taken.
    let mut days: Vec<i64> = Vec::new();
    let (mut peak, mut running, mut max_dd, mut max_dd_pct) = (balance, balance, 0.0, 0.0);
    for r in rows {
        s.net_profit += r.net;
        if r.net > 0.0 {
            s.gross_profit += r.net;
        } else if r.net < 0.0 {
            s.gross_loss -= r.net;
        }
        let day = utc_day(r.closed_at);
        *by_day.entry(day).or_insert_with(|| {
            days.push(day);
            0.0
        }) += r.net;
        running += r.net;
        if running > peak {
            peak = running;
        }
        let fall = peak - running;
        max_dd = f64::max(max_dd, fall);
        if peak > 0.0 && fall / peak > max_dd_pct {
            max_dd_pct = fall / peak;
        }
    }
    (s.max_drawdown, s.max_drawdown_pct) = dd.unwrap_or((max_dd, max_dd_pct));
    let end = balance + s.net_profit;
    if balance > 0.0 && span_days >= 1.0 {
        s.cagr = if end <= 0.0 { Some(-1.0) } else { Some((end / balance).powf(1.0 / (span_days / 365.25)) - 1.0).filter(|v| v.is_finite()) };
    }
    let own: Vec<f64> = if balance > 0.0 { days.iter().map(|d| by_day[d] / balance).collect() } else { Vec::new() };
    let rets = daily.unwrap_or(&own);
    if rets.len() >= 2 {
        let n = rets.len() as f64;
        let mean = rets.iter().sum::<f64>() / n;
        let std = (rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
        if std > 1e-12 {
            s.sharpe = mean / std * 252f64.sqrt();
        }
        let down = (rets.iter().map(|&r| if r < 0.0 { r * r } else { 0.0 }).sum::<f64>() / n).sqrt();
        if down > 1e-12 {
            s.sortino = mean / down * 252f64.sqrt();
        }
    }
    s.calmar = match s.cagr {
        Some(c) if s.max_drawdown_pct > 1e-9 => c / s.max_drawdown_pct,
        _ => 0.0,
    };
    for v in [&mut s.calmar, &mut s.sharpe, &mut s.sortino] {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    s.profit_factor = (s.gross_loss > 0.0).then(|| s.gross_profit / s.gross_loss);
    if !rows.is_empty() {
        s.avg_pnl_per_day = s.net_profit / by_day.len().max(1) as f64;
        s.avg_pnl_per_week = s.net_profit / (span_days / 7.0).max(1.0);
    }
    s
}

fn trade_side(rows: &[&TradeDetailRow]) -> TradeSide {
    let mut s = TradeSide { closed: rows.len(), ..TradeSide::default() };
    let (mut all, mut win, mut loss) = (0.0, 0.0, 0.0);
    for r in rows {
        all += r.net;
        if r.net > 0.0 {
            s.wins += 1;
            win += r.net;
            s.largest_win = Some(s.largest_win.map_or(r.net, |v| v.max(r.net)));
        } else if r.net < 0.0 {
            s.losses += 1;
            loss += r.net;
            s.largest_loss = Some(s.largest_loss.map_or(r.net, |v| v.min(r.net)));
        } else {
            s.breakeven += 1;
        }
    }
    let per = |n: usize, v: f64| (n > 0).then(|| v / n as f64);
    s.win_rate = per(s.closed, s.wins as f64);
    s.avg_pnl = per(s.closed, all);
    s.avg_win = per(s.wins, win);
    s.avg_loss = per(s.losses, loss);
    s
}

fn duration_side(rows: &[&TradeDetailRow], span_days: f64) -> DurationSide {
    let mut s = DurationSide::default();
    if rows.is_empty() {
        return s;
    }
    let (mut total, mut win_bars, mut wins, mut loss_bars, mut losses, mut win_run, mut loss_run) = (0u64, 0u64, 0u32, 0u64, 0u32, 0u32, 0u32);
    let mut shortest = u32::MAX;
    let mut days = HashSet::new();
    for r in rows {
        let bars = r.bars.max(1);
        total += u64::from(bars);
        s.longest_trade_bars = s.longest_trade_bars.max(bars);
        shortest = shortest.min(bars);
        days.insert(utc_day(r.closed_at));
        if r.net > 0.0 {
            win_bars += u64::from(bars);
            wins += 1;
            win_run += bars;
            loss_run = 0;
            s.longest_win_streak_bars = s.longest_win_streak_bars.max(win_run);
        } else if r.net < 0.0 {
            loss_bars += u64::from(bars);
            losses += 1;
            loss_run += bars;
            win_run = 0;
            s.longest_loss_streak_bars = s.longest_loss_streak_bars.max(loss_run);
        } else {
            win_run = 0;
            loss_run = 0;
        }
    }
    let n = rows.len() as f64;
    let per = |count: u32, v: u64| if count > 0 { v as f64 / f64::from(count) } else { 0.0 };
    s.avg_duration_bars = total as f64 / n;
    s.avg_win_duration_bars = per(wins, win_bars);
    s.avg_loss_duration_bars = per(losses, loss_bars);
    s.avg_trades_per_day = n / days.len().max(1) as f64;
    s.avg_trades_per_week = n / (span_days / 7.0).max(1.0);
    s.shortest_trade_bars = shortest;
    s
}

fn analytics(result: &BacktestResult, trades: &[JournalTrade], balance: f64, max_drawdown: f64, max_drawdown_pct: f64) -> Analytics {
    let mut ordered: Vec<&JournalTrade> = trades.iter().collect();
    ordered.sort_by_key(|t| (t.opened_at, t.closed_at));
    let mut cum_net = 0.0;
    let details: Vec<TradeDetailRow> = ordered
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let id = t.key.strip_prefix("backtest#").unwrap_or(&t.key);
            let m = result.trade_meta.get(id);
            cum_net += t.net;
            TradeDetailRow {
                key: t.key.clone(),
                num: i + 1,
                side: if t.direction == zentra_journal::Direction::Long { Direction::Long } else { Direction::Short },
                opened_at: t.opened_at,
                closed_at: t.closed_at,
                entry: t.entry,
                exit: t.exit,
                volume: t.volume,
                net: t.net,
                mfe: m.map_or(t.net.max(0.0), |m| m.mfe),
                mae: m.map_or(t.net.min(0.0), |m| m.mae),
                bars: m.map_or(1, |m| m.bars),
                cum_net,
                reason: m.map_or_else(|| result.trades.iter().find(|r| r.id == id).map_or_else(String::new, |r| r.comment.clone()), |m| m.reason.clone()),
                commission: m.map_or(0.0, |m| m.commission),
            }
        })
        .collect();

    let mut daily: BTreeMap<i64, (f64, u32)> = BTreeMap::new();
    let mut weekday_pnl: Vec<WeekdayPnl> = WEEKDAYS.iter().enumerate().map(|(day_index, label)| WeekdayPnl { day_index, label, net: 0.0, trades: 0 }).collect();
    for r in &details {
        let day = utc_day(r.closed_at);
        let d = daily.entry(day).or_default();
        d.0 += r.net;
        d.1 += 1;
        // 1970-01-01 was a Thursday.
        let w = &mut weekday_pnl[(day + 4).rem_euclid(7) as usize];
        w.net += r.net;
        w.trades += 1;
    }
    let daily_pnl = daily
        .into_iter()
        .map(|(day, (net, trades))| {
            let (_, m, d) = civil_from_days(day);
            DailyPnl { day: day_key(day), label: format!("{} {d}", MONTHS[m as usize - 1]), net, trades }
        })
        .collect();

    let mut pnl_bins = Vec::new();
    if !details.is_empty() {
        let max_abs = details.iter().map(|r| r.net.abs()).fold(0.0, f64::max);
        let step = nice_step(if max_abs == 0.0 { 10.0 } else { max_abs });
        let lo = details.iter().map(|r| bucket(r.net, step)).min().unwrap_or(0).min(-1);
        let hi = details.iter().map(|r| bucket(r.net, step)).max().unwrap_or(0).max(0);
        let decimals = if step >= 10.0 { 0 } else if step >= 1.0 { 1 } else { 2 };
        for k in lo..=hi {
            let min = k as f64 * step;
            pnl_bins.push(PnlBin { min, max: (k + 1) as f64 * step, label: to_fixed(min, decimals), count: 0, neg: k < 0 });
        }
        for r in &details {
            if let Some(bin) = pnl_bins.get_mut((bucket(r.net, step) - lo) as usize) {
                bin.count += 1;
            }
        }
    }

    // The equity's span in days and its daily returns, for Sharpe and Sortino.
    let first = result.equity_time.first().copied().or_else(|| details.first().map(|r| r.opened_at)).unwrap_or(0);
    let last = result.equity_time.last().copied().or_else(|| details.last().map(|r| r.closed_at)).unwrap_or(first);
    let span_days = ((last - first) as f64 / DAY_MS as f64).max(1.0);
    let by_day: BTreeMap<i64, f64> = result.equity_time.iter().zip(&result.equity).map(|(&t, &e)| (utc_day(t), e)).collect();
    let mut returns = Vec::new();
    let mut prev = balance;
    for eq in by_day.into_values() {
        if prev > 0.0 {
            returns.push((eq - prev) / prev);
        }
        prev = eq;
    }

    let all: Vec<&TradeDetailRow> = details.iter().collect();
    let longs: Vec<&TradeDetailRow> = details.iter().filter(|t| t.side == Direction::Long).collect();
    let shorts: Vec<&TradeDetailRow> = details.iter().filter(|t| t.side == Direction::Short).collect();
    let all_stats = trade_side(&all);
    let performance = Sides {
        all: perf_side(&all, balance, span_days, Some((max_drawdown, max_drawdown_pct)), (returns.len() >= 2).then_some(returns.as_slice())),
        long: perf_side(&longs, balance, span_days, None, None),
        short: perf_side(&shorts, balance, span_days, None, None),
    };
    let trades_analysis = Sides { all: all_stats, long: trade_side(&longs), short: trade_side(&shorts) };
    let duration = Sides { all: duration_side(&all, span_days), long: duration_side(&longs, span_days), short: duration_side(&shorts, span_days) };
    Analytics {
        capital: balance,
        trade_details: details,
        daily_pnl,
        weekday_pnl,
        pnl_bins,
        pnl_markers: PnlMarkers { avg_win: all_stats.avg_win, avg_loss: all_stats.avg_loss, avg_trade: all_stats.avg_pnl },
        performance,
        trades_analysis,
        duration,
    }
}

/// The report of a run. The equity curve is thinned to about `max_points`; `zone` is the local
/// time zone of the best and worst day.
pub fn backtest_report(result: &BacktestResult, balance: f64, symbol: &str, max_points: Option<usize>, zone: Zone) -> BacktestReport {
    let trades: Vec<JournalTrade> = result
        .trades
        .iter()
        .filter_map(|t| {
            let exit = t.exit?;
            Some(JournalTrade {
                key: format!("backtest#{}", t.id),
                account: "backtest".into(),
                position: t.id.parse().unwrap_or(0),
                symbol: symbol.into(),
                direction: if t.side == Direction::Long { zentra_journal::Direction::Long } else { zentra_journal::Direction::Short },
                opened_at: t.entry.time,
                closed_at: exit.time,
                volume: t.qty,
                entry: t.entry.price,
                exit: exit.price,
                net: t.pnl,
                ..JournalTrade::default()
            })
        })
        .collect();
    let stats = journal_stats(&trades, zone);

    let (mut equity, mut drawdown) = (Vec::new(), Vec::new());
    let total = result.equity.len();
    let stride = match max_points {
        Some(max) if max > 0 && total > max => total.div_ceil(max),
        _ => 1,
    };
    let (mut peak, mut max_drawdown, mut max_drawdown_pct) = (balance, 0.0, 0.0);
    for (i, &value) in result.equity.iter().enumerate() {
        let x = result.equity_time.get(i).copied().unwrap_or(0) as f64;
        peak = f64::max(peak, value);
        let fall = peak - value;
        // The deepest fall in percent can differ from the largest in money once equity compounds.
        max_drawdown = f64::max(max_drawdown, fall);
        if peak > 0.0 && fall / peak > max_drawdown_pct {
            max_drawdown_pct = fall / peak;
        }
        if stride == 1 || i % stride == 0 || i == total - 1 {
            equity.push(Point { x, y: value - balance });
            drawdown.push(Point { x, y: if fall > 0.0 { -fall } else { 0.0 } });
        }
    }

    let pcts: Vec<f64> = trades.iter().map(|t| if balance > 0.0 { t.net / balance * 100.0 } else { 0.0 }).collect();
    let mut returns: Vec<ReturnBucket> = Vec::new();
    let mut return_markers = Vec::new();
    if !pcts.is_empty() {
        let step = nice_step(pcts.iter().map(|p| p.abs()).fold(0.0, f64::max));
        let lo = pcts.iter().map(|&p| bucket(p, step)).min().unwrap_or(0);
        let hi = pcts.iter().map(|&p| bucket(p, step)).max().unwrap_or(0);
        let decimals = (-step.log10().floor()).max(0.0) as u32;
        for k in lo..=hi {
            returns.push(ReturnBucket { label: format!("{}%", to_fixed(k as f64 * step, decimals)), value: 0, tone: if k < 0 { Tone::Loss } else { Tone::Profit } });
        }
        for &p in &pcts {
            returns[(bucket(p, step) - lo) as usize].value += 1;
        }
        for (tone, sign) in [(Tone::Loss, -1.0), (Tone::Profit, 1.0)] {
            let side: Vec<f64> = pcts.iter().copied().filter(|p| p * sign > 0.0).collect();
            if !side.is_empty() {
                return_markers.push((side.iter().sum::<f64>() / side.len() as f64 / step - lo as f64, tone));
            }
        }
    }

    BacktestReport {
        net_pct: if balance > 0.0 { stats.net / balance } else { 0.0 },
        gross_profit: trades.iter().map(|t| t.net.max(0.0)).fold(0.0, |a, b| a + b),
        gross_loss: trades.iter().map(|t| (-t.net).max(0.0)).fold(0.0, |a, b| a + b),
        sides: breakdown(&trades, Dimension::Direction, zone),
        analytics: analytics(result, &trades, balance, max_drawdown, max_drawdown_pct),
        stats,
        trades,
        max_drawdown,
        max_drawdown_pct,
        equity,
        drawdown,
        returns,
        return_markers,
    }
}
