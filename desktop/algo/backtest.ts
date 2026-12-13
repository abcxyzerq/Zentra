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

export interface BacktestOptions {
    spec: PaperSpec;
    /** The account and costs (default {@link DEFAULT_PROPS}, the target's own volume). */
    props?: StrategyProps;
    /** The first bar time to trade: earlier bars only warm the script's values up, and a wish
     *  they made is not traded (the strategy waits for its next signal). Equity starts here. */
    start?: number;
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

export function runBacktest(bars: readonly OHLCV[], target: ScriptTarget, opts: BacktestOptions): BacktestResult {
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
    const sizeOf = (side: 'long' | 'short', fallback: number, sl: number): number => {
        if (!opts.props || target.sized !== false) return fallback;
        const q = account.quote(symbol)!;
        return orderVolume(props, spec, account.equity(), side === 'long' ? q.ask : q.bid, sl);
    };
    const equity: number[] = [];
    const equityTime: number[] = [];
    const start = opts.start ?? -Infinity;
    let warm = true;
    const refused: BacktestResult['refused'] = [];
    let want: Want | null = null;
    let filled: number | null = null;

    for (let i = 0; i < bars.length; i += 1) {
        const bar = bars[i]!;
        if (bar.time < start) {
            if (i > 0) want = wantAt(target, i - 1, want);
            continue;
        }
        if (i > 0) {
            account.bar(symbol, { time: bar.time, open: bar.open, high: bar.open, low: bar.open, close: bar.open, volume: 0 });
            want = wantAt(target, i - 1, want);
            // The first traded bar: what the warm-up wished for is already spent.
            if (warm) filled = want.since;
            const held = account.positions.filter((p) => p.symbol === symbol);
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
        equity.push(account.equity());
        equityTime.push(bar.time);
    }

    const trades = account.history.filter((t) => t.symbol === symbol).map(tradeOf);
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
    return { stats, state, executions, trades, equity, equityTime, refused, costs };
}
