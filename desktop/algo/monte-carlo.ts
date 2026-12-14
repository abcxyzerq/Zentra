/**
 * Monte Carlo simulation engine for closed backtest trades. Supports bootstrap resampling
 * (with replacement) and sequence shuffling (without replacement), tracking open max drawdown
 * via each trade's MAE, percentile fan bands, stratified interactive sample paths, outcome and
 * drawdown distributions, and streak/recovery metrics.
 */
import type { TradeDetailRow } from './backtest-report';

export type MonteCarloMethod = 'resample' | 'shuffle';

export interface MonteCarloOptions {
    capital: number;
    method: MonteCarloMethod;
    /** Number of simulated sequences to run (default 1000). */
    runs?: number;
    /** Multiplier of actual open max drawdown for the exceedance probability KPI (default 2). */
    ddMultiplier?: number;
    /** Capital loss fraction considered ruin (default 0.5 = 50% of starting capital). */
    ruinFraction?: number;
    /** Deterministic PRNG seed so results stay stable while toggling display options. */
    seed?: number;
    /** Stratified individual paths kept for interactive visualization (default 40). */
    samplePaths?: number;
}

export interface SimulatedPathSummary {
    runNo: number;
    curve: number[];
    finalNet: number;
    peak: number;
    maxDd: number;
    maxDdPct: number;
    maxLossStreak: number;
    winRate: number;
    rankFromTop: number;
    totalRuns: number;
    pctRank: number;
    tag: string;
}

export interface DistHistogramBin {
    min: number;
    max: number;
    count: number;
    cumulativePct: number;
}

export interface DistSeries {
    bins: DistHistogramBin[];
    p5: number;
    actual: number;
    p95: number;
}

export interface StreakMetricRow {
    actual: number;
    median: number;
    p95: number;
}

export interface MonteCarloResult {
    runs: number;
    tradeCount: number;
    method: MonteCarloMethod;
    ddMultiplier: number;
    probOfProfit: number;
    medianOutcome: number;
    medianOutcomePct: number;
    p95Drawdown: number;
    p99Drawdown: number;
    p95DrawdownPct: number;
    p99DrawdownPct: number;
    riskOfRuin: number;
    ddThreshold: number;
    ddThresholdPct: number;
    probDrawdownExceeds: number;
    p95MaxLossStreak: number;
    actualOpenMaxDd: number;
    actualOpenMaxDdPct: number;
    actualCurve: number[];
    percentiles: { p5: number[]; p25: number[]; p50: number[]; p75: number[]; p95: number[] };
    sampledPaths: SimulatedPathSummary[];
    outcomeDist: DistSeries;
    drawdownDist: DistSeries;
    streaks: {
        longestLossStreak: StreakMetricRow;
        maxDdDuration: StreakMetricRow;
        recoveryDuration: StreakMetricRow;
    };
}

function mulberry32(seed: number): () => number {
    let a = seed >>> 0;
    return () => {
        a = (a + 0x6d2b79f5) | 0;
        let t = Math.imul(a ^ (a >>> 15), a | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}

function quantile(sorted: readonly number[], q: number): number {
    if (!sorted.length) return 0;
    const pos = Math.max(0, Math.min(sorted.length - 1, q * (sorted.length - 1)));
    const lo = Math.floor(pos);
    const hi = Math.ceil(pos);
    if (lo === hi) return sorted[lo]!;
    return sorted[lo]! + (sorted[hi]! - sorted[lo]!) * (pos - lo);
}

interface SequenceStats {
    curve: number[];
    finalNet: number;
    peak: number;
    maxDd: number;
    maxDdPct: number;
    maxLossStreak: number;
    maxDdDuration: number;
    recoveryDuration: number;
    winRate: number;
}

function evaluateSequence(
    seq: ReadonlyArray<{ net: number; mae: number }>,
    capital: number,
    recordCurve: boolean,
): SequenceStats {
    const n = seq.length;
    const curve = recordCurve ? new Array<number>(n) : [];
    let acc = 0;
    let peak = 0;
    let peakIndex = -1;
    let maxDd = 0;
    let maxDdPct = 0;
    let maxDdPeakIdx = -1;
    let maxDdTroughIdx = -1;
    let maxDdPeakVal = 0;

    let curLossStreak = 0;
    let maxLossStreak = 0;
    let wins = 0;

    for (let i = 0; i < n; i += 1) {
        const { net, mae } = seq[i]!;
        if (net > 0) {
            wins += 1;
            curLossStreak = 0;
        } else if (net < 0) {
            curLossStreak += 1;
            if (curLossStreak > maxLossStreak) maxLossStreak = curLossStreak;
        }
        // Open drawdown counts each trade's worst unrealized loss (MAE) from the running peak.
        const openNet = acc + Math.min(0, mae);
        const openDd = peak - openNet;
        if (openDd > maxDd) {
            maxDd = openDd;
            const peakEquity = capital + peak;
            maxDdPct = peakEquity > 0 ? openDd / peakEquity : 0;
            maxDdPeakIdx = peakIndex;
            maxDdTroughIdx = i;
            maxDdPeakVal = peak;
        }
        acc += net;
        if (recordCurve) curve[i] = acc;
        if (acc > peak) {
            peak = acc;
            peakIndex = i;
        }
        const closedDd = peak - acc;
        if (closedDd > maxDd) {
            maxDd = closedDd;
            const peakEquity = capital + peak;
            maxDdPct = peakEquity > 0 ? closedDd / peakEquity : 0;
            maxDdPeakIdx = peakIndex;
            maxDdTroughIdx = i;
            maxDdPeakVal = peak;
        }
    }

    const maxDdDuration = maxDdTroughIdx >= 0 ? Math.max(0, maxDdTroughIdx - maxDdPeakIdx) : 0;
    let recoveryDuration = 0;
    if (maxDdTroughIdx >= 0 && maxDd > 0) {
        let running = 0;
        let recoveredAt = -1;
        for (let i = 0; i < n; i += 1) {
            running += seq[i]!.net;
            if (i > maxDdTroughIdx && running >= maxDdPeakVal) {
                recoveredAt = i;
                break;
            }
        }
        recoveryDuration = recoveredAt >= 0 ? recoveredAt - maxDdTroughIdx : n - 1 - maxDdTroughIdx;
    }

    return {
        curve,
        finalNet: acc,
        peak,
        maxDd,
        maxDdPct,
        maxLossStreak,
        maxDdDuration,
        recoveryDuration,
        winRate: n > 0 ? (wins / n) * 100 : 0,
    };
}

function buildHistogram(values: readonly number[], actual: number, binCount = 24): DistSeries {
    if (!values.length) return { bins: [], p5: 0, actual, p95: 0 };
    const sorted = [...values].sort((a, b) => a - b);
    const p5 = quantile(sorted, 0.05);
    const p95 = quantile(sorted, 0.95);
    const lo = Math.min(sorted[0]!, actual);
    const hi = Math.max(sorted[sorted.length - 1]!, actual);
    const span = hi - lo;
    if (span <= 1e-9) {
        return {
            bins: [{ min: lo, max: lo, count: values.length, cumulativePct: 100 }],
            p5,
            actual,
            p95,
        };
    }
    const width = span / binCount;
    const counts = new Array<number>(binCount).fill(0);
    for (const v of values) {
        const idx = Math.min(binCount - 1, Math.max(0, Math.floor((v - lo) / width)));
        counts[idx] = (counts[idx] ?? 0) + 1;
    }
    let acc = 0;
    const bins: DistHistogramBin[] = counts.map((count, i) => {
        acc += count;
        return {
            min: lo + i * width,
            max: lo + (i + 1) * width,
            count,
            cumulativePct: (acc / values.length) * 100,
        };
    });
    return { bins, p5, actual, p95 };
}

export function runMonteCarlo(trades: readonly TradeDetailRow[], opts: MonteCarloOptions): MonteCarloResult {
    const n = trades.length;
    const capital = Math.max(1, opts.capital || 100_000);
    const runs = Math.max(50, Math.min(5000, Math.round(opts.runs ?? 1000)));
    const ddMultiplier = Math.max(0.25, opts.ddMultiplier ?? 2);
    const ruinFraction = Math.max(0.05, Math.min(1, opts.ruinFraction ?? 0.5));
    const sampleCount = Math.max(5, Math.min(runs, opts.samplePaths ?? 40));
    const items = trades.map((t) => ({ net: t.net, mae: Math.min(0, t.mae) }));

    if (n === 0) {
        const emptyDist: DistSeries = { bins: [], p5: 0, actual: 0, p95: 0 };
        const zeroRow: StreakMetricRow = { actual: 0, median: 0, p95: 0 };
        return {
            runs,
            tradeCount: 0,
            method: opts.method,
            ddMultiplier,
            probOfProfit: 0,
            medianOutcome: 0,
            medianOutcomePct: 0,
            p95Drawdown: 0,
            p99Drawdown: 0,
            p95DrawdownPct: 0,
            p99DrawdownPct: 0,
            riskOfRuin: 0,
            ddThreshold: 0,
            ddThresholdPct: 0,
            probDrawdownExceeds: 0,
            p95MaxLossStreak: 0,
            actualOpenMaxDd: 0,
            actualOpenMaxDdPct: 0,
            actualCurve: [],
            percentiles: { p5: [], p25: [], p50: [], p75: [], p95: [] },
            sampledPaths: [],
            outcomeDist: emptyDist,
            drawdownDist: emptyDist,
            streaks: { longestLossStreak: zeroRow, maxDdDuration: zeroRow, recoveryDuration: zeroRow },
        };
    }

    const actual = evaluateSequence(items, capital, true);
    const rand = mulberry32(opts.seed ?? (opts.method === 'shuffle' ? 0x51a7f3 : 0x1337c0de));
    const seq = new Array<{ net: number; mae: number }>(n);

    const finalNets = new Array<number>(runs);
    const maxDds = new Array<number>(runs);
    const maxDdPcts = new Array<number>(runs);
    const lossStreaks = new Array<number>(runs);
    const ddDurations = new Array<number>(runs);
    const recDurations = new Array<number>(runs);

    // Keep compact curves for fan-band percentiles and stratified path sampling (bounded to <= 400 curves in RAM).
    const keepCurves = Math.min(runs, 400);
    const kept: Array<{ runNo: number; stats: SequenceStats }> = [];

    let profitableRuns = 0;
    let ruinRuns = 0;
    let ddExceedRuns = 0;
    const ddThreshold = actual.maxDd * ddMultiplier;
    const ddThresholdPct = actual.maxDdPct * ddMultiplier;
    const ruinThreshold = capital * ruinFraction;

    for (let r = 0; r < runs; r += 1) {
        if (opts.method === 'shuffle') {
            for (let i = 0; i < n; i += 1) seq[i] = items[i]!;
            for (let i = n - 1; i > 0; i -= 1) {
                const j = Math.floor(rand() * (i + 1));
                const tmp = seq[i]!;
                seq[i] = seq[j]!;
                seq[j] = tmp;
            }
        } else {
            for (let i = 0; i < n; i += 1) seq[i] = items[Math.floor(rand() * n)]!;
        }
        const record = r < keepCurves;
        const st = evaluateSequence(seq, capital, record);
        finalNets[r] = st.finalNet;
        maxDds[r] = st.maxDd;
        maxDdPcts[r] = st.maxDdPct;
        lossStreaks[r] = st.maxLossStreak;
        ddDurations[r] = st.maxDdDuration;
        recDurations[r] = st.recoveryDuration;

        if (st.finalNet > 0) profitableRuns += 1;
        if (st.maxDd >= ruinThreshold) ruinRuns += 1;
        if (ddThreshold > 0 && st.maxDd >= ddThreshold) ddExceedRuns += 1;
        if (record) kept.push({ runNo: r + 1, stats: st });
    }

    // Pointwise percentiles across kept curves
    const p5 = new Array<number>(n);
    const p25 = new Array<number>(n);
    const p50 = new Array<number>(n);
    const p75 = new Array<number>(n);
    const p95 = new Array<number>(n);
    const col = new Array<number>(kept.length);
    for (let i = 0; i < n; i += 1) {
        for (let k = 0; k < kept.length; k += 1) col[k] = kept[k]!.stats.curve[i]!;
        col.sort((a, b) => a - b);
        p5[i] = quantile(col, 0.05);
        p25[i] = quantile(col, 0.25);
        p50[i] = quantile(col, 0.5);
        p75[i] = quantile(col, 0.75);
        p95[i] = quantile(col, 0.95);
    }

    // Stratified sample of runs spanning worst -> best so every regime (incl. Best/Worst) is selectable
    const sortedKept = [...kept].sort((a, b) => a.stats.finalNet - b.stats.finalNet);
    const sampledPaths: SimulatedPathSummary[] = [];
    const totalKept = sortedKept.length;
    const count = Math.min(sampleCount, totalKept);
    for (let k = 0; k < count; k += 1) {
        const idx = count === 1 ? 0 : Math.floor((k / (count - 1)) * (totalKept - 1));
        const item = sortedKept[idx]!;
        const pctRank = totalKept === 1 ? 50 : Math.round((idx / (totalKept - 1)) * 100);
        const rankFromTop = totalKept - idx;
        const tag = k === count - 1 ? 'Best' : k === 0 ? 'Worst' : `P${pctRank}`;
        sampledPaths.push({
            runNo: item.runNo,
            curve: item.stats.curve,
            finalNet: item.stats.finalNet,
            peak: item.stats.peak,
            maxDd: item.stats.maxDd,
            maxDdPct: item.stats.maxDdPct,
            maxLossStreak: item.stats.maxLossStreak,
            winRate: item.stats.winRate,
            rankFromTop,
            totalRuns: totalKept,
            pctRank,
            tag,
        });
    }

    const sortedNets = [...finalNets].sort((a, b) => a - b);
    const sortedDds = [...maxDds].sort((a, b) => a - b);
    const sortedDdPcts = [...maxDdPcts].sort((a, b) => a - b);
    const sortedStreaks = [...lossStreaks].sort((a, b) => a - b);
    const sortedDdDur = [...ddDurations].sort((a, b) => a - b);
    const sortedRecDur = [...recDurations].sort((a, b) => a - b);
    const medianOutcome = quantile(sortedNets, 0.5);

    return {
        runs,
        tradeCount: n,
        method: opts.method,
        ddMultiplier,
        probOfProfit: (profitableRuns / runs) * 100,
        medianOutcome,
        medianOutcomePct: (medianOutcome / capital) * 100,
        p95Drawdown: quantile(sortedDds, 0.95),
        p99Drawdown: quantile(sortedDds, 0.99),
        p95DrawdownPct: quantile(sortedDdPcts, 0.95) * 100,
        p99DrawdownPct: quantile(sortedDdPcts, 0.99) * 100,
        riskOfRuin: (ruinRuns / runs) * 100,
        ddThreshold,
        ddThresholdPct: ddThresholdPct * 100,
        probDrawdownExceeds: (ddExceedRuns / runs) * 100,
        p95MaxLossStreak: Math.round(quantile(sortedStreaks, 0.95)),
        actualOpenMaxDd: actual.maxDd,
        actualOpenMaxDdPct: actual.maxDdPct * 100,
        actualCurve: actual.curve,
        percentiles: { p5, p25, p50, p75, p95 },
        sampledPaths,
        outcomeDist: buildHistogram(finalNets, actual.finalNet),
        drawdownDist: buildHistogram(maxDds, actual.maxDd),
        streaks: {
            longestLossStreak: {
                actual: actual.maxLossStreak,
                median: Math.round(quantile(sortedStreaks, 0.5)),
                p95: Math.round(quantile(sortedStreaks, 0.95)),
            },
            maxDdDuration: {
                actual: actual.maxDdDuration,
                median: Math.round(quantile(sortedDdDur, 0.5)),
                p95: Math.round(quantile(sortedDdDur, 0.95)),
            },
            recoveryDuration: {
                actual: actual.recoveryDuration,
                median: Math.round(quantile(sortedRecDur, 0.5)),
                p95: Math.round(quantile(sortedRecDur, 0.95)),
            },
        },
    };
}
