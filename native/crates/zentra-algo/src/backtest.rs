//! Backtest a strategy's targets on a demo account. Each bar is replayed in two steps: first its
//! open alone, where the wish read at the previous bar's close is traded, then the whole bar, where
//! the account hits stop losses and take profits. A decision can only use bars that have closed.

use std::collections::HashMap;

use serde::Serialize;
use zentra_core::Ohlcv;
use zentra_trading::paper::{ClosedTrade, OrderRequest, OrderType, PaperAccount, PaperOptions, PaperSpec, PaperStats, Position, Side};

use crate::properties::{StrategyProps, commission_of, order_volume, point_of};
use crate::reconcile::{Action, Direction, Holding, Want, plan, spent, want_at};
use crate::script::ScriptTarget;
use crate::sweep::{RunFigures, Split};

#[derive(Debug, Clone)]
pub struct BacktestOptions {
    pub spec: PaperSpec,
    /// The account and costs; `None` is the default account with the target's own volume.
    pub props: Option<StrategyProps>,
    /// The first bar time to trade: earlier bars only warm the script's values up.
    pub start: Option<i64>,
    /// The out-of-sample split: trades opened from this time on are scored apart.
    pub split: Option<i64>,
}

impl BacktestOptions {
    pub fn new(spec: PaperSpec) -> Self {
        Self { spec, props: None, start: None, split: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TradeExcursion {
    pub mfe: f64,
    pub mae: f64,
    pub bars: u32,
    pub commission: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Fill {
    pub time: i64,
    pub price: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StrategyTrade {
    pub id: String,
    pub side: Direction,
    pub qty: f64,
    pub entry: Fill,
    /// `None` while the trade is open.
    pub exit: Option<Fill>,
    /// Why it closed (`tp`, `sl`, `close`), empty while open.
    pub comment: String,
    pub pnl: f64,
}

/// An entry or exit mark for the chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Execution {
    pub time: i64,
    pub price: f64,
    pub side: Side,
    pub entry: bool,
    pub label: String,
    pub qty: f64,
    pub trade_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyState {
    pub position: f64,
    pub avg_price: f64,
    pub equity: f64,
    pub open_pnl: f64,
    pub net_pnl: f64,
    pub gross_profit: f64,
    pub gross_loss: f64,
    pub wins: usize,
    pub losses: usize,
    pub even: usize,
    pub max_drawdown: f64,
    pub max_runup: f64,
    pub initial_capital: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refused {
    pub time: i64,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct BacktestResult {
    pub stats: PaperStats,
    pub state: StrategyState,
    pub executions: Vec<Execution>,
    pub trades: Vec<StrategyTrade>,
    /// Equity after each bar from the start, and that bar's time.
    pub equity: Vec<f64>,
    pub equity_time: Vec<i64>,
    /// Trades the account refused (a stop on the wrong side, not enough margin).
    pub refused: Vec<Refused>,
    /// Commission paid by the closed trades.
    pub costs: f64,
    /// Per closed trade id.
    pub trade_meta: HashMap<String, TradeExcursion>,
    pub split: Option<Split>,
}

fn direction(side: Side) -> Direction {
    if side == Side::Buy { Direction::Long } else { Direction::Short }
}

struct Simulation {
    account: PaperAccount,
    equity: Vec<f64>,
    equity_time: Vec<i64>,
    max_drawdown: f64,
    refused: Vec<Refused>,
    split: Option<Split>,
}

fn simulate(bars: &[Ohlcv], target: &ScriptTarget, opts: &BacktestOptions, record_curve: bool) -> Simulation {
    let props = opts.props.clone().unwrap_or_default();
    let point = point_of(&opts.spec);
    let mut spec = opts.spec.clone();
    if let Some(spread) = props.spread {
        spec.spread = spread * point;
    }
    let symbol = spec.symbol.clone();
    let slip = props.slippage * point;
    let (fee_props, fee_spec) = (props.clone(), spec.clone());
    let mut account = PaperAccount::new(PaperOptions {
        balance: props.capital,
        prop: false,
        leverage: props.leverage,
        slippage: slip,
        commission: Some(Box::new(move |f| commission_of(&fee_props, &fee_spec, f.volume, f.price))),
    });
    account.set_spec(spec.clone());
    let mut equity = Vec::new();
    let mut equity_time = Vec::new();
    let start = opts.start.unwrap_or(i64::MIN);
    let split = opts.split.unwrap_or(i64::MAX);
    let mut warm = true;
    let mut refused: Vec<Refused> = Vec::new();
    let mut want: Option<Want> = None;
    let mut filled: Option<Option<usize>> = None;
    let mut peak = props.capital;
    let (mut max_drawdown, mut split_drawdown, mut oos_drawdown) = (0.0, 0.0, 0.0);
    let mut oos_peak = f64::NEG_INFINITY;

    for (i, bar) in bars.iter().enumerate() {
        if bar.time_ms < start {
            if i > 0 {
                want = Some(want_at(target, i - 1, want));
            }
            continue;
        }
        if i > 0 {
            account.bar(&symbol, &Ohlcv { high: bar.open, low: bar.open, close: bar.open, volume: 0.0, ..*bar });
            let w = want_at(target, i - 1, want);
            want = Some(w);
            // The first traded bar: what the warm-up wished for is already spent.
            if warm {
                filled = Some(w.since);
            }
            let held = || account.positions.iter().filter(|p| p.symbol == symbol);
            let holding = held().next().map(|p: &Position| Holding { side: direction(p.side), volume: p.volume, sl: p.sl, tp: p.tp });
            let tickets: Vec<i64> = held().map(|p| p.ticket).collect();
            let mut actions = if spent(holding, w, filled) { Vec::new() } else { plan(holding, w, spec.tick_size) };
            // Pyramiding: a new signal on the side already held adds a position while there is room.
            if let Some(h) = holding
                && w.side.direction() == Some(h.side)
                && filled != Some(w.since)
                && tickets.len() < props.pyramiding as usize
            {
                actions.push(Action::Open { side: h.side, volume: w.volume, sl: w.sl, tp: w.tp });
            }
            for action in actions {
                let result: Result<(), String> = match action {
                    Action::Close => tickets.iter().try_for_each(|&t| account.close_position(t).map(drop)),
                    Action::Modify { sl, tp } => tickets.iter().try_for_each(|&t| account.modify_position(t, sl, tp).map(drop)),
                    Action::Open { side, volume, sl, tp } => (|| {
                        let q = account.quote(&symbol).ok_or("No replay price yet.")?;
                        let fill = if side == Direction::Long { q.ask + slip } else { q.bid - slip };
                        // A script that sized its own positions keeps its volume.
                        let volume = if opts.props.is_some() && target.sized == Some(false) {
                            order_volume(&props, &spec, account.equity(), fill, sl)?
                        } else {
                            volume
                        };
                        if let Some(why) = account.margin_refusal(&symbol, volume, fill) {
                            return Err(why);
                        }
                        let kind = if side == Direction::Long { OrderType::Buy } else { OrderType::Sell };
                        account.place(&OrderRequest { sl, tp, ..OrderRequest::new(symbol.as_str(), kind, volume) })?;
                        filled = Some(w.since);
                        Ok(())
                    })(),
                };
                if let Err(reason) = result {
                    refused.push(Refused { time: bar.time_ms, reason });
                    break;
                }
            }
        }
        warm = false;
        account.bar(&symbol, bar);
        let eq = account.equity();
        if eq > peak {
            peak = eq;
        }
        max_drawdown = f64::max(max_drawdown, peak - eq);
        // Each side of the split measures its own drawdown: the out-of-sample one from the split's equity.
        if bar.time_ms < split {
            split_drawdown = max_drawdown;
        } else {
            oos_peak = oos_peak.max(eq);
            oos_drawdown = f64::max(oos_drawdown, oos_peak - eq);
        }
        if record_curve {
            equity.push(eq);
            equity_time.push(bar.time_ms);
        }
    }
    let split = opts.split.map(|split| Split {
        is: Box::new(figures_of(&account.history, split_drawdown, i64::MIN, split)),
        oos: Box::new(figures_of(&account.history, oos_drawdown, split, i64::MAX)),
    });
    Simulation { account, equity, equity_time, max_drawdown, refused, split }
}

/// The figures of the trades opened in `[from, to)`.
fn figures_of(history: &[ClosedTrade], max_drawdown: f64, from: i64, to: i64) -> RunFigures {
    let (mut trades, mut wins, mut gross_win, mut gross_loss) = (0u32, 0u32, 0.0, 0.0);
    for t in history.iter().filter(|t| t.open_time >= from && t.open_time < to) {
        trades += 1;
        if t.profit > 0.0 {
            wins += 1;
            gross_win += t.profit;
        } else if t.profit < 0.0 {
            gross_loss -= t.profit;
        }
    }
    RunFigures {
        net: gross_win - gross_loss,
        profit_factor: (gross_loss > 0.0).then(|| gross_win / gross_loss),
        win_rate: (trades > 0).then(|| f64::from(wins) / f64::from(trades)),
        max_drawdown,
        trades,
        split: None,
    }
}

/// Only the ranking figures, without per-bar series or trade objects.
pub fn run_backtest_figures(bars: &[Ohlcv], target: &ScriptTarget, opts: &BacktestOptions) -> RunFigures {
    let s = simulate(bars, target, opts, false);
    RunFigures { split: s.split, ..figures_of(&s.account.history, s.max_drawdown, i64::MIN, i64::MAX) }
}

/// Net P&L of the closed trades, given as `(close time, profit)` in closing order, at `steps`
/// evenly spaced times from `from` to `to`. The last point counts every trade.
pub fn closed_pnl_curve(history: impl IntoIterator<Item = (i64, f64)>, from: i64, to: i64, steps: usize) -> Vec<f64> {
    let mut history = history.into_iter().peekable();
    let mut sum = 0.0;
    (0..steps)
        .map(|i| {
            let t = if i + 1 == steps { f64::INFINITY } else { from as f64 + (to - from) as f64 * i as f64 / (steps - 1).max(1) as f64 };
            while let Some((_, profit)) = history.next_if(|&(close, _)| close as f64 <= t) {
                sum += profit;
            }
            sum
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct SweepRunFigures {
    pub figures: RunFigures,
    pub curve: Vec<f64>,
    pub max_loss_streak: u32,
}

/// [`run_backtest_figures`] plus the run's closed P&L curve and longest losing streak.
pub fn run_backtest_sweep_run(bars: &[Ohlcv], target: &ScriptTarget, opts: &BacktestOptions, steps: usize) -> SweepRunFigures {
    let s = simulate(bars, target, opts, false);
    let history = &s.account.history;
    let (mut streak, mut max_loss_streak) = (0, 0);
    for t in history {
        if t.profit < 0.0 {
            streak += 1;
            max_loss_streak = max_loss_streak.max(streak);
        } else if t.profit > 0.0 {
            streak = 0;
        }
    }
    let first = bars.first().map_or(0, |b| b.time_ms);
    let from = opts.start.map_or(first, |s| s.max(first));
    let to = bars.last().map_or(from, |b| b.time_ms);
    SweepRunFigures {
        curve: closed_pnl_curve(history.iter().map(|t| (t.close_time, t.profit)), from, to, steps),
        figures: RunFigures { split: s.split, ..figures_of(history, s.max_drawdown, i64::MIN, i64::MAX) },
        max_loss_streak,
    }
}

pub fn run_backtest(bars: &[Ohlcv], target: &ScriptTarget, opts: &BacktestOptions) -> BacktestResult {
    let s = simulate(bars, target, opts, true);
    let account = &s.account;
    let mut trades: Vec<StrategyTrade> = Vec::with_capacity(account.history.len());
    let mut trade_meta = HashMap::new();
    let mut executions = Vec::new();
    for t in &account.history {
        let id = t.ticket.to_string();
        let entry = Fill { time: t.open_time, price: t.entry };
        let exit = Fill { time: t.close_time, price: t.exit };
        trades.push(StrategyTrade { id: id.clone(), side: direction(t.side), qty: t.volume, entry, exit: Some(exit), comment: t.reason.as_str().into(), pnl: t.profit });
        trade_meta.insert(id.clone(), TradeExcursion { mfe: t.mfe, mae: t.mae, bars: t.bars, commission: t.commission, reason: t.reason.as_str().into() });
        let label = if t.side == Side::Buy { "Long" } else { "Short" };
        let back = if t.side == Side::Buy { Side::Sell } else { Side::Buy };
        executions.push(Execution { time: t.open_time, price: t.entry, side: t.side, entry: true, label: label.into(), qty: t.volume, trade_id: id.clone() });
        executions.push(Execution { time: t.close_time, price: t.exit, side: back, entry: false, label: t.reason.as_str().to_uppercase(), qty: t.volume, trade_id: id });
    }
    let (gross_profit, gross_loss) = trades.iter().fold((0.0, 0.0), |(win, loss), t| (win + f64::max(0.0, t.pnl), loss + f64::max(0.0, -t.pnl)));
    let opens = &account.positions;
    for o in opens {
        let id = o.ticket.to_string();
        let label = if o.side == Side::Buy { "Long" } else { "Short" };
        executions.push(Execution { time: o.time, price: o.price, side: o.side, entry: true, label: label.into(), qty: o.volume, trade_id: id.clone() });
        trades.push(StrategyTrade { id, side: direction(o.side), qty: o.volume, entry: Fill { time: o.time, price: o.price }, exit: None, comment: String::new(), pnl: o.profit });
    }
    let lots: f64 = opens.iter().map(|o| if o.side == Side::Buy { o.volume } else { -o.volume }).sum();
    let stats = account.stats();
    let state = StrategyState {
        position: lots,
        avg_price: if lots != 0.0 { opens.iter().map(|o| o.price * o.volume).sum::<f64>() / lots.abs() } else { 0.0 },
        equity: account.equity(),
        open_pnl: opens.iter().map(|o| o.profit).sum(),
        net_pnl: stats.net_profit,
        gross_profit,
        gross_loss,
        wins: stats.wins,
        losses: stats.losses,
        even: stats.trades - stats.wins - stats.losses,
        max_drawdown: stats.max_drawdown,
        max_runup: 0.0,
        initial_capital: account.start_balance,
    };
    let costs = account.history.iter().map(|t| t.commission).sum();
    BacktestResult { stats, state, executions, trades, equity: s.equity, equity_time: s.equity_time, refused: s.refused, costs, trade_meta, split: s.split }
}
