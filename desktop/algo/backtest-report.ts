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

export interface TradeDetailRow {
    key: string;
    num: number;
    side: 'long' | 'short';
    openedAt: number;
    closedAt: number;
    entry: number;
    exit: number;
    volume: number;
    net: number;
    mfe: number;
    mae: number;
    bars: number;
    cumNet: number;
    reason: string;
    commission: number;
}

export interface DailyPnlPoint {
    day: string;
    label: string;
    net: number;
    trades: number;
}

export interface WeekdayPnlPoint {
    dayIndex: number;
    label: string;
    net: number;
    trades: number;
}

export interface PnlDistBin {
    min: number;
    max: number;
    label: string;
    count: number;
    neg: boolean;
}

export interface PerfSideMetrics {
    netProfit: number;
    cagr: number | null;
    grossProfit: number;
    grossLoss: number;
    profitFactor: number | null;
    avgPnlPerDay: number;
    avgPnlPerWeek: number;
    maxDrawdown: number;
    maxDrawdownPct: number;
    calmar: number;
    sharpe: number;
    sortino: number;
}

export interface TradeSideMetrics {
    closed: number;
    wins: number;
    losses: number;
    breakeven: number;
    winRate: number | null;
    avgPnl: number | null;
    avgWin: number | null;
    avgLoss: number | null;
    largestWin: number | null;
    largestLoss: number | null;
}

export interface DurationSideMetrics {
    avgDurationBars: number;
    avgWinDurationBars: number;
    avgLossDurationBars: number;
    avgTradesPerDay: number;
    avgTradesPerWeek: number;
    longestTradeBars: number;
    shortestTradeBars: number;
    longestWinStreakBars: number;
    longestLossStreakBars: number;
}

export interface BacktestAnalytics {
    capital: number;
    tradeDetails: TradeDetailRow[];
    dailyPnl: DailyPnlPoint[];
    weekdayPnl: WeekdayPnlPoint[];
    pnlBins: PnlDistBin[];
    pnlMarkers: { avgWin: number | null; avgLoss: number | null; avgTrade: number | null };
    performance: { all: PerfSideMetrics; long: PerfSideMetrics; short: PerfSideMetrics };
    tradesAnalysis: { all: TradeSideMetrics; long: TradeSideMetrics; short: TradeSideMetrics };
    duration: { all: DurationSideMetrics; long: DurationSideMetrics; short: DurationSideMetrics };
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
    /** Full breakdown for Performance, Trades Analysis, Trades Log, Simulation and Exports. */
    analytics: BacktestAnalytics;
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
        // The deepest fall in percent can differ from the largest in money once the equity compounds.
        if (fall > maxDrawdown) maxDrawdown = fall;
        if (peak > 0 && fall / peak > maxDrawdownPct) maxDrawdownPct = fall / peak;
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

const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'] as const;
const DAY_MS = 86_400_000;

function utcDayKey(ts: number): string {
    return new Date(ts).toISOString().slice(0, 10);
}

function shortDayLabel(isoDay: string): string {
    const dt = new Date(`${isoDay}T12:00:00Z`);
    return dt.toLocaleDateString('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });
}

function computePerfSide(
    rows: readonly TradeDetailRow[],
    balance: number,
    spanDays: number,
    overrideMaxDd?: { dd: number; ddPct: number },
    dailyReturns?: readonly number[],
): PerfSideMetrics {
    let grossProfit = 0;
    let grossLoss = 0;
    let netProfit = 0;
    const byDay = new Map<string, number>();
    let peak = balance;
    let running = balance;
    let maxDd = 0;
    let maxDdPct = 0;

    for (const r of rows) {
        netProfit += r.net;
        if (r.net > 0) grossProfit += r.net;
        else if (r.net < 0) grossLoss -= r.net;
        const dKey = utcDayKey(r.closedAt);
        byDay.set(dKey, (byDay.get(dKey) ?? 0) + r.net);
        running += r.net;
        if (running > peak) peak = running;
        const fall = peak - running;
        if (fall > maxDd) maxDd = fall;
        if (peak > 0 && fall / peak > maxDdPct) maxDdPct = fall / peak;
    }

    const finalDd = overrideMaxDd ? overrideMaxDd.dd : maxDd;
    const finalDdPct = overrideMaxDd ? overrideMaxDd.ddPct : maxDdPct;
    const activeDays = Math.max(1, byDay.size);
    const spanWeeks = Math.max(1, spanDays / 7);
    const endBalance = balance + netProfit;
    let cagr: number | null = null;
    if (balance > 0 && spanDays >= 1) {
        if (endBalance <= 0) cagr = -1;
        else {
            const years = spanDays / 365.25;
            const raw = Math.pow(endBalance / balance, 1 / years) - 1;
            cagr = Number.isFinite(raw) ? raw : null;
        }
    }

    let sharpe = 0;
    let sortino = 0;
    const rets = dailyReturns ?? (balance > 0 ? [...byDay.values()].map((v) => v / balance) : []);
    if (rets.length >= 2) {
        const mean = rets.reduce((a, b) => a + b, 0) / rets.length;
        const variance = rets.reduce((a, b) => a + (b - mean) ** 2, 0) / (rets.length - 1);
        const std = Math.sqrt(variance);
        if (std > 1e-12) sharpe = (mean / std) * Math.sqrt(252);
        const downSq = rets.reduce((a, b) => a + (b < 0 ? b * b : 0), 0) / rets.length;
        const downDev = Math.sqrt(downSq);
        if (downDev > 1e-12) sortino = (mean / downDev) * Math.sqrt(252);
    }
    const calmar = cagr !== null && finalDdPct > 1e-9 ? cagr / finalDdPct : 0;

    return {
        netProfit,
        cagr,
        grossProfit,
        grossLoss,
        profitFactor: grossLoss > 0 ? grossProfit / grossLoss : null,
        avgPnlPerDay: rows.length ? netProfit / activeDays : 0,
        avgPnlPerWeek: rows.length ? netProfit / spanWeeks : 0,
        maxDrawdown: finalDd,
        maxDrawdownPct: finalDdPct,
        calmar: Number.isFinite(calmar) ? calmar : 0,
        sharpe: Number.isFinite(sharpe) ? sharpe : 0,
        sortino: Number.isFinite(sortino) ? sortino : 0,
    };
}

function computeTradeSide(rows: readonly TradeDetailRow[]): TradeSideMetrics {
    let wins = 0;
    let losses = 0;
    let breakeven = 0;
    let sumAll = 0;
    let sumWin = 0;
    let sumLoss = 0;
    let largestWin: number | null = null;
    let largestLoss: number | null = null;
    for (const r of rows) {
        sumAll += r.net;
        if (r.net > 0) {
            wins += 1;
            sumWin += r.net;
            if (largestWin === null || r.net > largestWin) largestWin = r.net;
        } else if (r.net < 0) {
            losses += 1;
            sumLoss += r.net;
            if (largestLoss === null || r.net < largestLoss) largestLoss = r.net;
        } else {
            breakeven += 1;
        }
    }
    const closed = rows.length;
    return {
        closed,
        wins,
        losses,
        breakeven,
        winRate: closed > 0 ? wins / closed : null,
        avgPnl: closed > 0 ? sumAll / closed : null,
        avgWin: wins > 0 ? sumWin / wins : null,
        avgLoss: losses > 0 ? sumLoss / losses : null,
        largestWin,
        largestLoss,
    };
}

function computeDurationSide(rows: readonly TradeDetailRow[], spanDays: number): DurationSideMetrics {
    if (!rows.length) {
        return {
            avgDurationBars: 0,
            avgWinDurationBars: 0,
            avgLossDurationBars: 0,
            avgTradesPerDay: 0,
            avgTradesPerWeek: 0,
            longestTradeBars: 0,
            shortestTradeBars: 0,
            longestWinStreakBars: 0,
            longestLossStreakBars: 0,
        };
    }
    let totalBars = 0;
    let winBars = 0;
    let winCount = 0;
    let lossBars = 0;
    let lossCount = 0;
    let longest = 0;
    let shortest = Infinity;
    let curWinBars = 0;
    let curLossBars = 0;
    let bestWinStreakBars = 0;
    let bestLossStreakBars = 0;
    const days = new Set<string>();

    for (const r of rows) {
        const b = Math.max(1, r.bars);
        totalBars += b;
        if (b > longest) longest = b;
        if (b < shortest) shortest = b;
        days.add(utcDayKey(r.closedAt));
        if (r.net > 0) {
            winBars += b;
            winCount += 1;
            curWinBars += b;
            curLossBars = 0;
            if (curWinBars > bestWinStreakBars) bestWinStreakBars = curWinBars;
        } else if (r.net < 0) {
            lossBars += b;
            lossCount += 1;
            curLossBars += b;
            curWinBars = 0;
            if (curLossBars > bestLossStreakBars) bestLossStreakBars = curLossBars;
        } else {
            curWinBars = 0;
            curLossBars = 0;
        }
    }

    const activeDays = Math.max(1, days.size);
    const spanWeeks = Math.max(1, spanDays / 7);
    return {
        avgDurationBars: totalBars / rows.length,
        avgWinDurationBars: winCount > 0 ? winBars / winCount : 0,
        avgLossDurationBars: lossCount > 0 ? lossBars / lossCount : 0,
        avgTradesPerDay: rows.length / activeDays,
        avgTradesPerWeek: rows.length / spanWeeks,
        longestTradeBars: longest,
        shortestTradeBars: shortest === Infinity ? 0 : shortest,
        longestWinStreakBars: bestWinStreakBars,
        longestLossStreakBars: bestLossStreakBars,
    };
}

function buildAnalytics(
    result: BacktestResult,
    trades: readonly JournalTrade[],
    balance: number,
    maxDrawdown: number,
    maxDrawdownPct: number,
): BacktestAnalytics {
    const meta = result.tradeMeta ?? {};
    const closedSource = result.trades.filter((t) => !t.open && t.exit);
    const exitById = new Map(closedSource.map((t) => [`backtest#${t.id}`, t.exit?.comment ?? '']));
    const ordered = [...trades].sort((a, b) => a.openedAt - b.openedAt || a.closedAt - b.closedAt);

    let cumNet = 0;
    const tradeDetails: TradeDetailRow[] = ordered.map((t, idx) => {
        const id = t.key.replace(/^backtest#/, '');
        const m = meta[id];
        cumNet += t.net;
        return {
            key: t.key,
            num: idx + 1,
            side: t.direction,
            openedAt: t.openedAt,
            closedAt: t.closedAt,
            entry: t.entry,
            exit: t.exit,
            volume: t.volume,
            net: t.net,
            mfe: m ? m.mfe : Math.max(0, t.net),
            mae: m ? m.mae : Math.min(0, t.net),
            bars: m ? m.bars : 1,
            cumNet,
            reason: m?.reason ?? exitById.get(t.key) ?? '',
            commission: m?.commission ?? 0,
        };
    });

    const dailyMap = new Map<string, { net: number; trades: number }>();
    const weekdayNet = new Array<number>(7).fill(0);
    const weekdayTrades = new Array<number>(7).fill(0);
    for (const r of tradeDetails) {
        const dKey = utcDayKey(r.closedAt);
        const prev = dailyMap.get(dKey) ?? { net: 0, trades: 0 };
        prev.net += r.net;
        prev.trades += 1;
        dailyMap.set(dKey, prev);
        const wd = new Date(r.closedAt).getUTCDay();
        weekdayNet[wd] = (weekdayNet[wd] ?? 0) + r.net;
        weekdayTrades[wd] = (weekdayTrades[wd] ?? 0) + 1;
    }

    const dailyPnl: DailyPnlPoint[] = [...dailyMap.entries()]
        .sort((a, b) => a[0].localeCompare(b[0]))
        .map(([day, v]) => ({ day, label: shortDayLabel(day), net: v.net, trades: v.trades }));

    const weekdayPnl: WeekdayPnlPoint[] = WEEKDAYS.map((label, dayIndex) => ({
        dayIndex,
        label,
        net: weekdayNet[dayIndex] ?? 0,
        trades: weekdayTrades[dayIndex] ?? 0,
    }));

    // Dollar P&L distribution bins (negative bins < 0, positive bins >= 0)
    const pnlBins: PnlDistBin[] = [];
    if (tradeDetails.length) {
        let maxAbs = 0;
        for (const r of tradeDetails) {
            const a = Math.abs(r.net);
            if (a > maxAbs) maxAbs = a;
        }
        const step = niceStep(maxAbs || 10);
        const index = (v: number) => (v < 0 ? -Math.ceil(-v / step) : Math.floor(v / step));
        let lo = Infinity;
        let hi = -Infinity;
        for (const r of tradeDetails) {
            const idx = index(r.net);
            if (idx < lo) lo = idx;
            if (idx > hi) hi = idx;
        }
        lo = Math.min(lo, -1);
        hi = Math.max(hi, 0);
        const dec = step >= 10 ? 0 : step >= 1 ? 1 : 2;
        for (let k = lo; k <= hi; k += 1) {
            const min = k * step;
            const max = (k + 1) * step;
            pnlBins.push({
                min,
                max,
                label: `${min.toFixed(dec)}`,
                count: 0,
                neg: k < 0,
            });
        }
        for (const r of tradeDetails) {
            const bin = pnlBins[index(r.net) - lo];
            if (bin) bin.count += 1;
        }
    }

    // Equity span in days and daily equity returns for accurate Sharpe/Sortino
    const firstTime = result.equityTime[0] ?? tradeDetails[0]?.openedAt ?? 0;
    const lastTime = result.equityTime[result.equityTime.length - 1] ?? tradeDetails[tradeDetails.length - 1]?.closedAt ?? firstTime;
    const spanDays = Math.max(1, (lastTime - firstTime) / DAY_MS);

    const eqByDay = new Map<string, number>();
    for (let i = 0; i < result.equity.length; i += 1) {
        const ts = result.equityTime[i];
        if (ts === undefined) continue;
        eqByDay.set(utcDayKey(ts), result.equity[i]!);
    }
    const dayEqs = [...eqByDay.entries()].sort((a, b) => a[0].localeCompare(b[0])).map((x) => x[1]);
    const eqDailyReturns: number[] = [];
    let prevEq = balance;
    for (const eq of dayEqs) {
        if (prevEq > 0) eqDailyReturns.push((eq - prevEq) / prevEq);
        prevEq = eq;
    }

    const longs = tradeDetails.filter((t) => t.side === 'long');
    const shorts = tradeDetails.filter((t) => t.side === 'short');
    const allTradeStats = computeTradeSide(tradeDetails);

    return {
        capital: balance,
        tradeDetails,
        dailyPnl,
        weekdayPnl,
        pnlBins,
        pnlMarkers: { avgWin: allTradeStats.avgWin, avgLoss: allTradeStats.avgLoss, avgTrade: allTradeStats.avgPnl },
        performance: {
            all: computePerfSide(tradeDetails, balance, spanDays, { dd: maxDrawdown, ddPct: maxDrawdownPct }, eqDailyReturns.length >= 2 ? eqDailyReturns : undefined),
            long: computePerfSide(longs, balance, spanDays),
            short: computePerfSide(shorts, balance, spanDays),
        },
        tradesAnalysis: {
            all: allTradeStats,
            long: computeTradeSide(longs),
            short: computeTradeSide(shorts),
        },
        duration: {
            all: computeDurationSide(tradeDetails, spanDays),
            long: computeDurationSide(longs, spanDays),
            short: computeDurationSide(shorts, spanDays),
        },
    };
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
        analytics: buildAnalytics(result, trades, balance, maxDrawdown, maxDrawdownPct),
    };
}
