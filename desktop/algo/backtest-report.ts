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

export function backtestReport(result: BacktestResult, balance: number, symbol: string, maxCurvePoints?: number): BacktestReport {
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
    const total = result.equity.length;
    const stride = maxCurvePoints && total > maxCurvePoints ? Math.ceil(total / maxCurvePoints) : 1;
    let peak = balance;
    let maxDrawdown = 0;
    let maxDrawdownPct = 0;
    for (let i = 0; i < total; i += 1) {
        const value = result.equity[i]!;
        const x = result.equityTime[i] ?? 0;
        if (value > peak) peak = value;
        const fall = peak - value;
        if (fall > maxDrawdown) {
            maxDrawdown = fall;
            maxDrawdownPct = peak > 0 ? fall / peak : 0;
        }
        if (stride === 1 || i % stride === 0 || i === total - 1) {
            equity.push({ x, y: value - balance });
            drawdown.push({ x, y: fall > 0 ? -fall : 0 });
        }
    }

    const pcts = trades.map((t) => (balance > 0 ? (t.net / balance) * 100 : 0));
    const returns: ReturnBucket[] = [];
    const returnMarkers: BacktestReport['returnMarkers'] = [];
    if (pcts.length) {
        let maxAbs = 0;
        for (const p of pcts) {
            const a = Math.abs(p);
            if (a > maxAbs) maxAbs = a;
        }
        const step = niceStep(maxAbs);
        // A loss falls in a bucket under zero and a win (or a flat trade) in one from zero up, so the two never share a bar.
        const index = (p: number) => (p < 0 ? -Math.ceil(-p / step) : Math.floor(p / step));
        let lo = Infinity;
        let hi = -Infinity;
        for (const p of pcts) {
            const idx = index(p);
            if (idx < lo) lo = idx;
            if (idx > hi) hi = idx;
        }
        const decimals = Math.max(0, -Math.floor(Math.log10(step)));
        for (let k = lo; k <= hi; k += 1) returns.push({ label: `${(k * step).toFixed(decimals)}%`, value: 0, tone: k < 0 ? 'loss' : 'profit' });
        for (const p of pcts) returns[index(p) - lo]!.value += 1;
        let lossSum = 0;
        let lossCount = 0;
        let winSum = 0;
        let winCount = 0;
        for (const p of pcts) {
            if (p < 0) {
                lossSum += p;
                lossCount += 1;
            } else if (p > 0) {
                winSum += p;
                winCount += 1;
            }
        }
        if (lossCount) returnMarkers.push({ at: lossSum / lossCount / step - lo, tone: 'loss' });
        if (winCount) returnMarkers.push({ at: winSum / winCount / step - lo, tone: 'profit' });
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
