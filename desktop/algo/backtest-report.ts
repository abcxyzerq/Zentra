/**
 * The figures and series the Backtest panel draws from one run. Closed trades take the journal's
 * trade shape, so the journal's statistics and breakdowns read them as they read real trades.
 */
import { breakdown, journalStats, type BreakdownRow, type JournalStats, type JournalTrade } from '../journal/model';
import type { BacktestResult } from './backtest';

export interface ReturnBucket {
    /** The bucket's lower edge, in % of the starting balance. */
    label: string;
    /** Trades in the bucket. */
    value: number;
    tone: 'profit' | 'loss';
}

export interface BacktestReport {
    trades: JournalTrade[];
    stats: JournalStats;
    /** Net P&L over the starting balance (0.005 = 0.5%). */
    netPct: number;
    grossProfit: number;
    grossLoss: number;
    /** The deepest fall of equity from its high, open trades included. */
    maxDrawdown: number;
    /** That fall over the high it fell from. */
    maxDrawdownPct: number;
    /** Equity minus the starting balance, per bar. */
    equity: Array<{ x: number; y: number }>;
    /** Equity minus its running high, per bar (0 or below). */
    drawdown: Array<{ x: number; y: number }>;
    /** Closed trades by their return, from the worst bucket to the best. */
    returns: ReturnBucket[];
    /** The average loss and the average win on the {@link returns} axis (0: the first bucket's start). */
    returnMarkers: Array<{ at: number; tone: 'profit' | 'loss' }>;
    /** Long and short trades, best net first. */
    sides: BreakdownRow[];
}

/** A round bucket width for about six buckets a side: 1, 2 or 5 times a power of ten. */
function niceStep(span: number): number {
    const raw = span / 6 || 1;
    const mag = 10 ** Math.floor(Math.log10(raw));
    const n = raw / mag;
    return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * mag;
}

export function backtestReport(result: BacktestResult, balance: number, symbol: string): BacktestReport {
    const trades: JournalTrade[] = result.trades.flatMap((t) =>
        t.open || !t.exit
            ? []
            : [
                  {
                      key: `backtest#${t.id}`,
                      account: 'backtest',
                      position: Number(t.id) || 0,
                      symbol,
                      direction: t.side,
                      openedAt: t.entry.time,
                      closedAt: t.exit.time,
                      volume: t.qty,
                      entry: t.entry.price,
                      exit: t.exit.price,
                      sl: null,
                      tp: null,
                      net: t.pnl ?? 0,
                      r: null,
                      note: {},
                      deals: [],
                  },
              ],
    );
    const stats = journalStats(trades);

    const equity: BacktestReport['equity'] = [];
    const drawdown: BacktestReport['drawdown'] = [];
    let peak = balance;
    let maxDrawdown = 0;
    let maxDrawdownPct = 0;
    result.equity.forEach((value, i) => {
        const x = result.equityTime[i] ?? 0;
        peak = Math.max(peak, value);
        const fall = peak - value;
        if (fall > maxDrawdown) {
            maxDrawdown = fall;
            maxDrawdownPct = peak > 0 ? fall / peak : 0;
        }
        equity.push({ x, y: value - balance });
        drawdown.push({ x, y: fall > 0 ? -fall : 0 });
    });

    const pcts = trades.map((t) => (balance > 0 ? (t.net / balance) * 100 : 0));
    const returns: ReturnBucket[] = [];
    const returnMarkers: BacktestReport['returnMarkers'] = [];
    if (pcts.length) {
        const step = niceStep(Math.max(...pcts.map(Math.abs)));
        // A loss falls in a bucket under zero and a win (or a flat trade) in one from zero up, so the two never share a bar.
        const index = (p: number) => (p < 0 ? -Math.ceil(-p / step) : Math.floor(p / step));
        const lo = Math.min(...pcts.map(index));
        const hi = Math.max(...pcts.map(index));
        const decimals = Math.max(0, -Math.floor(Math.log10(step)));
        for (let k = lo; k <= hi; k += 1) returns.push({ label: `${(k * step).toFixed(decimals)}%`, value: 0, tone: k < 0 ? 'loss' : 'profit' });
        for (const p of pcts) returns[index(p) - lo]!.value += 1;
        const mean = (list: number[]) => list.reduce((s, v) => s + v, 0) / list.length;
        const losses = pcts.filter((p) => p < 0);
        const wins = pcts.filter((p) => p > 0);
        if (losses.length) returnMarkers.push({ at: mean(losses) / step - lo, tone: 'loss' });
        if (wins.length) returnMarkers.push({ at: mean(wins) / step - lo, tone: 'profit' });
    }

    return {
        trades,
        stats,
        netPct: balance > 0 ? stats.net / balance : 0,
        grossProfit: trades.reduce((s, t) => s + Math.max(0, t.net), 0),
        grossLoss: trades.reduce((s, t) => s + Math.max(0, -t.net), 0),
        maxDrawdown,
        maxDrawdownPct,
        equity,
        drawdown,
        returns,
        returnMarkers,
        sides: breakdown(trades, 'direction'),
    };
}
