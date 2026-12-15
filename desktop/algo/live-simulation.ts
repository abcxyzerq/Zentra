/**
 * Real-time simulation accumulator used while a multi-market or parameter-sweep backtest is
 * running. Converts streamed run outcomes and thinned equity curves into a {@link MonteCarloResult}
 * snapshot every 0.5s so the Simulation tab renders live paths, percentiles, KPIs, and
 * distributions before the full sweep finishes.
 */
import type { DistHistogramBin, DistSeries, MonteCarloResult, SimulatedPathSummary, StreakMetricRow } from './monte-carlo';

export const LIVE_CURVE_STEPS = 60;
const MAX_STORED_OUTCOMES = 4000;
const MAX_STORED_CURVES = 60;

export interface LiveRunOutcome {
    net: number;
    maxDrawdown: number;
    trades: number;
    winRate: number | null;
}

export interface LiveRunCurveSample {
    net: number;
    maxDrawdown: number;
    winRate: number;
    /** Equity net P&L resampled to {@link LIVE_CURVE_STEPS} points. */
    points: number[];
    /** Optional max losing streak for this run. */
    maxLossStreak?: number;
}

export interface LiveSweepBatch {
    outcomes: LiveRunOutcome[];
    curves?: LiveRunCurveSample[];
}

function quantile(sorted: readonly number[], q: number): number {
    if (!sorted.length) return 0;
    const pos = Math.max(0, Math.min(sorted.length - 1, q * (sorted.length - 1)));
    const lo = Math.floor(pos);
    const hi = Math.ceil(pos);
    return lo === hi ? sorted[lo]! : sorted[lo]! + (sorted[hi]! - sorted[lo]!) * (pos - lo);
}

/** Resample an equity curve (raw equity values minus starting balance) to `steps` evenly spaced points. */
export function resampleNetCurve(equity: readonly number[], startBalance: number, steps = LIVE_CURVE_STEPS): number[] {
    const out = new Array<number>(steps);
    const len = equity.length;
    if (len === 0) {
        out.fill(0);
        return out;
    }
    if (len === 1) {
        out.fill(equity[0]! - startBalance);
        return out;
    }
    for (let i = 0; i < steps; i += 1) {
        const idx = Math.min(len - 1, Math.round((i / (steps - 1)) * (len - 1)));
        out[i] = equity[idx]! - startBalance;
    }
    return out;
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
        return { bins: [{ min: lo, max: lo, count: values.length, cumulativePct: 100 }], p5, actual, p95 };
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
        return { min: lo + i * width, max: lo + (i + 1) * width, count, cumulativePct: (acc / values.length) * 100 };
    });
    return { bins, p5, actual, p95 };
}

export interface LiveSimulationAccumulator {
    readonly count: number;
    readonly dirty: boolean;
    add(batch: LiveSweepBatch): void;
    snapshot(capital: number, ddMultiplier: number): MonteCarloResult;
}

export function createLiveSimulation(): LiveSimulationAccumulator {
    let totalCount = 0;
    let curveCount = 0;
    let dirty = false;
    // Seeded so the same sweep samples the same runs.
    let seed = 0x9e3779b9;
    const random = () => {
        seed = (seed + 0x6d2b79f5) | 0;
        let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
    /** Reservoir slot for the `seen`-th item of a sample holding `size`: every item so far is equally likely kept. */
    const slotFor = (seen: number, size: number) => {
        const j = Math.floor(random() * seen);
        return j < size ? j : -1;
    };
    const outcomes: LiveRunOutcome[] = [];
    const curves: Array<{ runNo: number; sample: LiveRunCurveSample }> = [];

    return {
        get count() {
            return totalCount;
        },
        get dirty() {
            return dirty;
        },

        add(batch) {
            if (batch.outcomes.length) {
                dirty = true;
                for (const o of batch.outcomes) {
                    totalCount += 1;
                    if (outcomes.length < MAX_STORED_OUTCOMES) {
                        outcomes.push(o);
                    } else {
                        // Markets run one after another, so overwriting in turn would keep only the latest market.
                        const slot = slotFor(totalCount, MAX_STORED_OUTCOMES);
                        if (slot >= 0) outcomes[slot] = o;
                    }
                }
            }
            if (batch.curves?.length) {
                dirty = true;
                for (const sample of batch.curves) {
                    if (sample.points.length !== LIVE_CURVE_STEPS) continue;
                    const entry = { runNo: Math.max(1, totalCount), sample };
                    curveCount += 1;
                    if (curves.length < MAX_STORED_CURVES) {
                        curves.push(entry);
                    } else {
                        // Keep the best and worst curves; the rest is a sample of every curve so far.
                        let worstIdx = 0;
                        let bestIdx = 0;
                        for (let i = 1; i < curves.length; i += 1) {
                            if (curves[i]!.sample.net < curves[worstIdx]!.sample.net) worstIdx = i;
                            if (curves[i]!.sample.net > curves[bestIdx]!.sample.net) bestIdx = i;
                        }
                        const extreme = sample.net > curves[bestIdx]!.sample.net || sample.net < curves[worstIdx]!.sample.net;
                        let slot = extreme ? Math.floor(random() * MAX_STORED_CURVES) : slotFor(curveCount, MAX_STORED_CURVES);
                        if (slot < 0) continue;
                        if (slot === worstIdx || slot === bestIdx) {
                            if (!extreme) continue;
                            // A new extreme displaces a middle curve, never the other extreme.
                            slot = [0, 1, 2].find((k) => k !== worstIdx && k !== bestIdx)!;
                        }
                        curves[slot] = entry;
                    }
                }
            }
        },

        snapshot(capital, ddMultiplier) {
            dirty = false;
            const cap = Math.max(1, capital || 100_000);
            const mult = Math.max(0.25, ddMultiplier || 2);
            const nOutcomes = outcomes.length;
            if (!nOutcomes) {
                const emptyDist: DistSeries = { bins: [], p5: 0, actual: 0, p95: 0 };
                const zero: StreakMetricRow = { actual: 0, median: 0, p95: 0 };
                return {
                    runs: 0,
                    tradeCount: 0,
                    method: 'resample',
                    ddMultiplier: mult,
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
                    streaks: { longestLossStreak: zero, maxDdDuration: zero, recoveryDuration: zero },
                };
            }

            const nets = outcomes.map((o) => o.net);
            const dds = outcomes.map((o) => o.maxDrawdown);
            const sortedNets = [...nets].sort((a, b) => a - b);
            const sortedDds = [...dds].sort((a, b) => a - b);
            const bestOutcome = outcomes.reduce((a, b) => (b.net > a.net ? b : a), outcomes[0]!);
            const medianOutcome = quantile(sortedNets, 0.5);
            const p95Dd = quantile(sortedDds, 0.95);
            const p99Dd = quantile(sortedDds, 0.99);
            const actualDd = bestOutcome.maxDrawdown;
            const ddThreshold = actualDd * mult;
            const ruinThreshold = cap * 0.5;

            let profitable = 0;
            let ruin = 0;
            let ddExceed = 0;
            for (const o of outcomes) {
                if (o.net > 0) profitable += 1;
                if (o.maxDrawdown >= ruinThreshold) ruin += 1;
                if (ddThreshold > 0 && o.maxDrawdown >= ddThreshold) ddExceed += 1;
            }

            // Build curves, percentiles, and stratified paths (up to 40)
            const sortedCurves = [...curves].sort((a, b) => a.sample.net - b.sample.net);
            const steps = sortedCurves.length ? LIVE_CURVE_STEPS : 0;
            const p5 = new Array<number>(steps);
            const p25 = new Array<number>(steps);
            const p50 = new Array<number>(steps);
            const p75 = new Array<number>(steps);
            const p95 = new Array<number>(steps);
            const col = new Array<number>(sortedCurves.length);
            for (let i = 0; i < steps; i += 1) {
                for (let k = 0; k < sortedCurves.length; k += 1) col[k] = sortedCurves[k]!.sample.points[i]!;
                col.sort((a, b) => a - b);
                p5[i] = quantile(col, 0.05);
                p25[i] = quantile(col, 0.25);
                p50[i] = quantile(col, 0.5);
                p75[i] = quantile(col, 0.75);
                p95[i] = quantile(col, 0.95);
            }

            const targetLines = Math.min(40, sortedCurves.length);
            const sampledPaths: SimulatedPathSummary[] = [];
            for (let k = 0; k < targetLines; k += 1) {
                const idx = targetLines === 1 ? 0 : Math.floor((k / (targetLines - 1)) * (sortedCurves.length - 1));
                const entry = sortedCurves[idx]!;
                const pts = entry.sample.points;
                let peak = 0;
                for (const v of pts) if (v > peak) peak = v;
                const pctRank = sortedCurves.length === 1 ? 50 : Math.round((idx / (sortedCurves.length - 1)) * 100);
                const tag = k === targetLines - 1 ? 'Best' : k === 0 ? 'Worst' : `P${pctRank}`;
                sampledPaths.push({
                    runNo: entry.runNo,
                    curve: pts,
                    finalNet: entry.sample.net,
                    peak,
                    maxDd: entry.sample.maxDrawdown,
                    maxDdPct: entry.sample.maxDrawdown / cap,
                    maxLossStreak: entry.sample.maxLossStreak ?? 0,
                    winRate: entry.sample.winRate,
                    rankFromTop: sortedCurves.length - idx,
                    totalRuns: sortedCurves.length,
                    pctRank,
                    tag,
                });
            }

            const actualCurve = sortedCurves.length ? sortedCurves[sortedCurves.length - 1]!.sample.points : [];
            const streaksArr = sortedCurves.map((c) => c.sample.maxLossStreak ?? 0).sort((a, b) => a - b);
            const p95Streak = streaksArr.length ? Math.round(quantile(streaksArr, 0.95)) : 0;
            const medStreak = streaksArr.length ? Math.round(quantile(streaksArr, 0.5)) : 0;
            const bestStreak = sortedCurves.length ? sortedCurves[sortedCurves.length - 1]!.sample.maxLossStreak ?? 0 : 0;

            return {
                runs: totalCount,
                tradeCount: steps,
                method: 'resample',
                ddMultiplier: mult,
                probOfProfit: (profitable / nOutcomes) * 100,
                medianOutcome,
                medianOutcomePct: (medianOutcome / cap) * 100,
                p95Drawdown: p95Dd,
                p99Drawdown: p99Dd,
                p95DrawdownPct: (p95Dd / cap) * 100,
                p99DrawdownPct: (p99Dd / cap) * 100,
                riskOfRuin: (ruin / nOutcomes) * 100,
                ddThreshold,
                ddThresholdPct: (ddThreshold / cap) * 100,
                probDrawdownExceeds: (ddExceed / nOutcomes) * 100,
                p95MaxLossStreak: p95Streak,
                actualOpenMaxDd: actualDd,
                actualOpenMaxDdPct: (actualDd / cap) * 100,
                actualCurve,
                percentiles: { p5, p25, p50, p75, p95 },
                sampledPaths,
                outcomeDist: buildHistogram(nets, bestOutcome.net),
                drawdownDist: buildHistogram(dds, actualDd),
                streaks: {
                    longestLossStreak: { actual: bestStreak, median: medStreak, p95: p95Streak },
                    maxDdDuration: { actual: 0, median: 0, p95: 0 },
                    recoveryDuration: { actual: 0, median: 0, p95: 0 },
                },
            };
        },
    };
}
