/**
 * Backtest a strategy's targets on a demo account. Each bar is replayed in two steps: first its
 * open alone, where the wish read at the previous bar's close is traded, then the whole bar,
 * where the account hits stop losses and take profits (the stop wins when both are inside the
 * bar). A decision can only use bars that have closed, as it does live.
 */
import type { OHLCV, StrategyState, StrategyTrade, TradeExecution } from '../../src/plugin';
import { PaperAccount, type ClosedTrade, type PaperSpec, type PaperStats } from '../replay/paper';
import type { ScriptTarget } from '../indicators/script/runtime';
import { commissionOf, DEFAULT_PROPS, orderVolume, pointOf, type StrategyProps } from './properties';
import { plan, spent, wantAt, type Holding, type Want } from './reconcile';
import type { RunFigures } from './sweep';

export interface BacktestOptions {
    spec: PaperSpec;
    /** The account and costs (default {@link DEFAULT_PROPS}, the target's own volume). */
    props?: StrategyProps;
    /** The first bar time to trade: earlier bars only warm the script's values up, and a wish
     *  they made is not traded (the strategy waits for its next signal). Equity starts here. */
    start?: number;
    /** The out-of-sample split: trades opened from this time on are scored apart from the earlier ones. */
    split?: number;
}

export interface TradeExcursion {
    mfe: number;
    mae: number;
    bars: number;
    commission: number;
    reason: string;
}

export interface BacktestResult {
    stats: PaperStats;
    state: StrategyState;
    /** Entry and exit marks for the chart. */
    executions: TradeExecution[];
    trades: StrategyTrade[];
    /** Equity after each bar from the start. */
    equity: number[];
    /** The bar time of each {@link equity} value. */
    equityTime: number[];
    /** Trades the account refused (a stop on the wrong side, not enough margin), with the bar time. */
    refused: Array<{ time: number; reason: string }>;
    /** Commission paid by the closed trades. */
    costs: number;
    /** Per closed trade (`trade.id`): MFE, MAE, bar duration, commission, and exit reason. */
    tradeMeta?: Record<string, TradeExcursion>;
    /** In-sample and out-of-sample figures, when {@link BacktestOptions.split} is set. */
    split?: RunFigures['split'];
}

const sideOf = (t: { side: 'buy' | 'sell' }): 'long' | 'short' => (t.side === 'buy' ? 'long' : 'short');

function tradeOf(t: ClosedTrade): StrategyTrade {
    return {
        id: String(t.ticket),
        side: sideOf(t),
        qty: t.volume,
        entry: { id: `${t.ticket}-in`, time: t.openTime, price: t.entry },
        exit: { id: `${t.ticket}-out`, time: t.closeTime, price: t.exit, comment: t.reason },
        open: false,
        pnl: t.profit,
    };
}

const EMPTY_POSITIONS: ReadonlyArray<PaperAccount['positions'][number]> = [];

function simulate(bars: readonly OHLCV[], target: ScriptTarget, opts: BacktestOptions, recordCurve: boolean) {
    const props = opts.props ?? DEFAULT_PROPS;
    const point = pointOf(opts.spec);
    const spec = props.spread === null ? opts.spec : { ...opts.spec, spread: props.spread * point };
    const symbol = spec.symbol;
    const account = new PaperAccount({
        balance: props.capital,
        prop: false,
        leverage: props.leverage,
        slippage: props.slippage * point,
        commission: (fill) => commissionOf(props, spec, fill.volume, fill.price),
    });
    account.setSpec(spec);
    // A script that sized its own positions keeps its volume; otherwise the order size property sizes them.
    const slip = props.slippage * point;
    const sizeOf = (side: 'long' | 'short', fallback: number, sl: number): number => {
        if (!opts.props || target.sized !== false) return fallback;
        const q = account.quote(symbol)!;
        const fill = side === 'long' ? q.ask + slip : q.bid - slip;
        return orderVolume(props, spec, account.equity(), fill, sl);
    };
    const equity: number[] = [];
    const equityTime: number[] = [];
    const start = opts.start ?? -Infinity;
    let warm = true;
    const refused: BacktestResult['refused'] = [];
    let want: Want | null = null;
    let filled: number | null = null;
    let peak = props.capital;
    let maxDrawdown = 0;
    const split = opts.split ?? Infinity;
    let splitDrawdown = 0;
    let oosPeak = -Infinity;
    let oosDrawdown = 0;
    const openBar: OHLCV = { time: 0, open: 0, high: 0, low: 0, close: 0, volume: 0 };

    for (let i = 0; i < bars.length; i += 1) {
        const bar = bars[i]!;
        if (bar.time < start) {
            if (i > 0) want = wantAt(target, i - 1, want);
            continue;
        }
        if (i > 0) {
            openBar.time = bar.time;
            openBar.open = bar.open;
            openBar.high = bar.open;
            openBar.low = bar.open;
            openBar.close = bar.open;
            account.bar(symbol, openBar);
            want = wantAt(target, i - 1, want);
            // The first traded bar: what the warm-up wished for is already spent.
            if (warm) filled = want.since;
            const held = account.positions.length ? account.positions.filter((p) => p.symbol === symbol) : EMPTY_POSITIONS;
            const pos = held[0];
            const holding: Holding | null = pos ? { side: sideOf(pos), volume: pos.volume, sl: pos.sl, tp: pos.tp } : null;
            const actions = spent(holding, want, filled) ? [] : plan(holding, want, spec.tickSize);
            // Pyramiding: a new signal on the side already held adds a position while there is room.
            if (holding && want.side === holding.side && want.since !== filled && held.length < props.pyramiding) actions.push({ kind: 'open', side: holding.side, volume: want.volume, sl: want.sl, tp: want.tp });
            for (const action of actions) {
                try {
                    if (action.kind === 'close') {
                        for (const p of held) account.closePosition(p.ticket);
                    } else if (action.kind === 'open') {
                        const volume = sizeOf(action.side, action.volume, action.sl);
                        // An account short of margin refuses on every bar; checking first spares a thrown error each time.
                        const q = account.quote(symbol)!;
                        const refusal = account.marginRefusal(symbol, volume, action.side === 'long' ? q.ask + slip : q.bid - slip);
                        if (refusal) {
                            refused.push({ time: bar.time, reason: refusal });
                            break;
                        }
                        account.place({ symbol, type: action.side === 'long' ? 'buy' : 'sell', volume, sl: action.sl, tp: action.tp });
                        filled = want.since;
                    } else {
                        for (const p of held) account.modifyPosition(p.ticket, action.sl, action.tp);
                    }
                } catch (err) {
                    refused.push({ time: bar.time, reason: err instanceof Error ? err.message : String(err) });
                    break;
                }
            }
        }
        warm = false;
        account.bar(symbol, bar);
        const eq = account.equity();
        if (eq > peak) peak = eq;
        const fall = peak - eq;
        if (fall > maxDrawdown) maxDrawdown = fall;
        // Each side of the split measures its own drawdown: the out-of-sample one from the split's equity.
        if (bar.time < split) splitDrawdown = maxDrawdown;
        else {
            if (eq > oosPeak) oosPeak = eq;
            if (oosPeak - eq > oosDrawdown) oosDrawdown = oosPeak - eq;
        }
        if (recordCurve) {
            equity.push(eq);
            equityTime.push(bar.time);
        }
    }
    const splitFigures: RunFigures['split'] =
        opts.split === undefined
            ? undefined
            : { is: figuresOf(account.history, splitDrawdown, -Infinity, split), oos: figuresOf(account.history, oosDrawdown, split, Infinity) };
    return { account, symbol, equity, equityTime, maxDrawdown, refused, splitFigures };
}

/**
 * Run a backtest and return only its ranking figures, without allocating per-bar equity series or
 * trade objects. Matches {@link backtestReport}'s figures for every combination of a sweep.
 */
export function runBacktestFigures(bars: readonly OHLCV[], target: ScriptTarget, opts: BacktestOptions): RunFigures {
    const { account, maxDrawdown, splitFigures } = simulate(bars, target, opts, false);
    return withSplit(figuresOf(account.history, maxDrawdown), splitFigures);
}

const withSplit = (f: RunFigures, split: RunFigures['split']): RunFigures => (split ? { ...f, split } : f);

/**
 * Net P&L of the closed trades at `steps` evenly spaced times from `from` to `to`: a step curve
 * that moves as trades close. `history` is in closing order; the last point counts every trade.
 */
export function closedPnlCurve(history: ReadonlyArray<{ closeTime: number; profit: number }>, from: number, to: number, steps: number): number[] {
    const out = new Array<number>(steps);
    let k = 0;
    let sum = 0;
    for (let i = 0; i < steps; i += 1) {
        const t = i === steps - 1 ? Infinity : from + ((to - from) * i) / Math.max(1, steps - 1);
        while (k < history.length && history[k]!.closeTime <= t) sum += history[k++]!.profit;
        out[i] = sum;
    }
    return out;
}

/** {@link runBacktestFigures} plus the run's {@link closedPnlCurve} and longest losing streak, at no extra simulation. */
export function runBacktestSweepRun(
    bars: readonly OHLCV[],
    target: ScriptTarget,
    opts: BacktestOptions,
    steps: number,
): { figures: RunFigures; curve: number[]; maxLossStreak: number } {
    const { account, maxDrawdown, splitFigures } = simulate(bars, target, opts, false);
    const history = account.history;
    let streak = 0;
    let maxLossStreak = 0;
    for (const t of history) {
        if (t.profit < 0) maxLossStreak = Math.max(maxLossStreak, (streak += 1));
        else if (t.profit > 0) streak = 0;
    }
    const from = Math.max(opts.start ?? -Infinity, bars[0]?.time ?? 0);
    const to = bars[bars.length - 1]?.time ?? from;
    return { figures: withSplit(figuresOf(history, maxDrawdown), splitFigures), curve: closedPnlCurve(history, from, to, steps), maxLossStreak };
}

/** The figures of the trades opened in `[from, to)`. */
function figuresOf(history: PaperAccount['history'], maxDrawdown: number, from = -Infinity, to = Infinity): RunFigures {
    let trades = 0;
    let wins = 0;
    let grossWin = 0;
    let grossLoss = 0;
    for (const t of history) {
        if (t.openTime < from || t.openTime >= to) continue;
        trades += 1;
        if (t.profit > 0) {
            wins += 1;
            grossWin += t.profit;
        } else if (t.profit < 0) {
            grossLoss -= t.profit;
        }
    }
    return {
        net: grossWin - grossLoss,
        profitFactor: grossLoss > 0 ? grossWin / grossLoss : null,
        winRate: trades > 0 ? wins / trades : null,
        maxDrawdown,
        trades,
    };
}

export function runBacktest(bars: readonly OHLCV[], target: ScriptTarget, opts: BacktestOptions): BacktestResult {
    const { account, symbol, equity, equityTime, refused, splitFigures } = simulate(bars, target, opts, true);

    const symbolHistory = account.history.filter((t) => t.symbol === symbol);
    const trades = symbolHistory.map(tradeOf);
    const tradeMeta: Record<string, TradeExcursion> = {};
    for (const t of symbolHistory) {
        tradeMeta[String(t.ticket)] = {
            mfe: t.mfe ?? Math.max(0, t.profit),
            mae: t.mae ?? Math.min(0, t.profit),
            bars: t.bars ?? 1,
            commission: t.commission ?? 0,
            reason: t.reason,
        };
    }
    const executions: TradeExecution[] = [];
    for (const t of account.history) {
        const label = t.side === 'buy' ? 'Long' : 'Short';
        executions.push({ time: t.openTime, price: t.entry, side: t.side, kind: 'entry', label, qty: t.volume, tradeId: String(t.ticket) });
        executions.push({ time: t.closeTime, price: t.exit, side: t.side === 'buy' ? 'sell' : 'buy', kind: 'exit', label: t.reason.toUpperCase(), qty: t.volume, tradeId: String(t.ticket) });
    }
    const opens = account.positions.filter((p) => p.symbol === symbol);
    for (const o of opens) {
        executions.push({ time: o.time, price: o.price, side: o.side, kind: 'entry', label: o.side === 'buy' ? 'Long' : 'Short', qty: o.volume, tradeId: String(o.ticket) });
        trades.push({ id: String(o.ticket), side: sideOf(o), qty: o.volume, entry: { id: `${o.ticket}-in`, time: o.time, price: o.price }, open: true, pnl: o.profit });
    }
    const open = opens[0];
    const lots = opens.reduce((sum, o) => sum + (o.side === 'buy' ? o.volume : -o.volume), 0);

    const stats = account.stats();
    const closed = trades.filter((t) => !t.open);
    const state: StrategyState = {
        position: lots,
        avgPrice: open && lots ? opens.reduce((sum, o) => sum + o.price * o.volume, 0) / Math.abs(lots) : 0,
        equity: account.equity(),
        openPnl: opens.reduce((sum, o) => sum + o.profit, 0),
        netPnl: stats.netProfit,
        grossProfit: closed.reduce((s, t) => s + Math.max(0, t.pnl ?? 0), 0),
        grossLoss: closed.reduce((s, t) => s + Math.max(0, -(t.pnl ?? 0)), 0),
        wins: stats.wins,
        losses: stats.losses,
        even: stats.trades - stats.wins - stats.losses,
        maxDrawdown: stats.maxDrawdown,
        maxRunup: 0,
        initialCapital: account.startBalance,
    };
    const costs = account.history.reduce((sum, t) => sum + (t.commission ?? 0), 0);
    return { stats, state, executions, trades, equity, equityTime, refused, costs, tradeMeta, ...(splitFigures ? { split: splitFigures } : {}) };
}
