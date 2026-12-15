import { describe, expect, it } from 'vitest';
import type { MonteCarloResult } from '../desktop/algo/monte-carlo';
import { closedPnlCurve } from '../desktop/algo/backtest';
import { createLiveSimulation } from '../desktop/algo/live-simulation';
import { blendDistribution, blendSimulation, liveFadeLevel, liveRangeFor, lineKey, pathGrowth, propOutcome } from '../desktop/shell/backtest-charts';

const sim = (curve: number[], paths: number[][]): MonteCarloResult =>
    ({
        tradeCount: curve.length,
        actualCurve: curve,
        percentiles: { p5: curve, p25: curve, p50: curve, p75: curve, p95: curve },
        sampledPaths: paths.map((c, i) => ({ curve: c, finalNet: c[c.length - 1]!, runNo: i + 1 })),
    }) as unknown as MonteCarloResult;

describe('blendSimulation', () => {
    it('moves every curve part way onto the new trade axis', () => {
        const from = sim([0, 10], [[0, 20]]);
        const to = sim([0, 40, 80], [[0, 0, 0]]);
        const mid = blendSimulation(from, to, 0.5);
        expect(mid.tradeCount).toBe(3);
        // from's actual curve resampled to 3 points is [0, 5, 10].
        expect(mid.actualCurve).toEqual([0, 22.5, 45]);
        expect(mid.sampledPaths[0]!.curve).toEqual([0, 5, 10]);
    });

    it('grows a path the old simulation lacks out of its median', () => {
        const from = sim([0, 10], []);
        const to = sim([0, 30], [[0, 30]]);
        expect(blendSimulation(from, to, 0).sampledPaths[0]!.curve).toEqual([0, 10]);
    });

    it('lands exactly on the new simulation', () => {
        const to = sim([0, 1], [[0, 2]]);
        expect(blendSimulation(sim([0, 9], []), to, 1)).toBe(to);
    });

    it('raises the first simulation from zero instead of showing it at once', () => {
        const to = sim([0, 40], [[0, 80]]);
        const mid = blendSimulation(sim([], []), to, 0.5);
        expect(mid.actualCurve).toEqual([0, 20]);
        expect(mid.sampledPaths[0]!.curve).toEqual([0, 40]);
    });
});

describe('blendDistribution', () => {
    const bins = (counts: number[]) => counts.map((count, i) => ({ min: i, max: i + 1, count, cumulativePct: 0 }));

    it('grows the bars from zero when there was nothing before', () => {
        const to = { bins: bins([10, 20]), p5: 1, actual: 2, p95: 3 };
        const mid = blendDistribution({ bins: [], p5: 0, actual: 0, p95: 0 }, to, 0.5);
        expect(mid.bins.map((b) => b.count)).toEqual([5, 10]);
        expect(mid.actual).toBe(2);
    });

    it('moves bars and markers from their old values', () => {
        const from = { bins: bins([0, 10]), p5: 0, actual: 0, p95: 10 };
        const mid = blendDistribution(from, { bins: bins([10, 30]), p5: 10, actual: 4, p95: 20 }, 0.5);
        expect(mid.bins.map((b) => b.count)).toEqual([5, 20]);
        expect([mid.p5, mid.actual, mid.p95]).toEqual([5, 2, 15]);
    });
});

describe('pathGrowth', () => {
    it('starts the paths one after another and grows each from the first trade', () => {
        expect(pathGrowth(0, 0, 40)).toBe(0);
        const early = [0, 20, 39].map((i) => pathGrowth(0.3, i, 40));
        expect(early[0]).toBeGreaterThan(early[1]!);
        expect(early[1]).toBeGreaterThan(0);
        expect(early[2]).toBe(0);
        expect([0, 20, 39].map((i) => pathGrowth(1, i, 40))).toEqual([1, 1, 1]);
    });
});

describe('closedPnlCurve', () => {
    it('steps up as trades close and counts every trade at the end', () => {
        const history = [
            { closeTime: 10, profit: 5 },
            { closeTime: 30, profit: -2 },
            { closeTime: 99, profit: 4 },
        ];
        // Samples at 0, 20, 40, 60 (the last takes every trade).
        expect(closedPnlCurve(history, 0, 60, 4)).toEqual([0, 5, 3, 7]);
    });
});

describe('liveRangeFor', () => {
    it('keeps the range while new lines fit and widens it with room to spare when they do not', () => {
        const first = liveRangeFor(null, [0, 100]);
        expect(first.min).toBeLessThan(0);
        expect(first.max).toBeGreaterThan(100);
        expect(liveRangeFor(first, [10, 90])).toBe(first);
        const wider = liveRangeFor(first, [0, 400]);
        expect(wider.max).toBeGreaterThan(400);
        expect(wider.min).toBeLessThanOrEqual(first.min);
    });
});

describe('propOutcome', () => {
    const levels = { loss: -100, target1: 50, target2: 100 };
    it('runs to the end and counts the targets it reached', () => {
        expect(propOutcome([0, 20, 40], levels)).toEqual({ end: 2, breached: false, tier: 0 });
        expect(propOutcome([0, 60, 40], levels)).toEqual({ end: 2, breached: false, tier: 1 });
        expect(propOutcome([0, 60, 120, 80], levels)).toEqual({ end: 3, breached: false, tier: 2 });
    });
    it('stops where the path first reaches the loss level, part way between points', () => {
        // From -50 to -150 crosses -100 half way through the step.
        expect(propOutcome([0, -50, -150, 200], levels)).toEqual({ end: 1.5, breached: true, tier: 0 });
        expect(propOutcome([0, 60, -100, 200], levels)).toEqual({ end: 2, breached: true, tier: 1 });
    });
    it('leaves every path whole without levels', () => {
        expect(propOutcome([0, -500, 500], null)).toEqual({ end: 2, breached: false, tier: 0 });
    });
});

describe('live simulation sample', () => {
    it('samples every run so far, not only the latest ones', () => {
        const live = createLiveSimulation();
        // 6000 profitable runs from one market, then 6000 runs of a market that never trades.
        for (let i = 0; i < 6000; i += 1) live.add({ outcomes: [{ net: 100, maxDrawdown: 10, trades: 5, winRate: 0.6 }] });
        for (let i = 0; i < 6000; i += 1) live.add({ outcomes: [{ net: 0, maxDrawdown: 0, trades: 0, winRate: null }] });
        const snap = live.snapshot(10_000, 2);
        expect(snap.runs).toBe(12_000);
        expect(snap.probOfProfit).toBeGreaterThan(40);
        expect(snap.probOfProfit).toBeLessThan(60);
    });
});

describe('live line merging', () => {
    it('gives runs that trade alike one key, and tells sides and shapes apart', () => {
        expect(lineKey([0, 10, 20], true)).toBe(lineKey([0, 10, 20], true));
        expect(lineKey([0, 10, 20], true)).not.toBe(lineKey([0, 10, 20], false));
        expect(lineKey([0, 10, 20], true)).not.toBe(lineKey([0, 10, 21], true));
    });
    it('fades one level per doubling of distinct lines', () => {
        expect(liveFadeLevel(250)).toBe(0);
        expect(liveFadeLevel(251)).toBe(1);
        expect(liveFadeLevel(500)).toBe(2);
        expect(liveFadeLevel(4000)).toBe(5);
    });
});
