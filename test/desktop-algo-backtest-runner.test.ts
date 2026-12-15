import { describe, expect, it } from 'vitest';
import { runBacktest, runBacktestFigures } from '../desktop/algo/backtest';
import { backtestReport } from '../desktop/algo/backtest-report';
import { chooseWorkerCount, createBacktestWorkerHandler, type BacktestWorkerReply } from '../desktop/algo/backtest-runner';
import { retainTopRuns, rankRuns, type SweepAxis } from '../desktop/algo/sweep';
import { strategyProps } from '../desktop/algo/properties';
import { fallbackSpec } from '../desktop/indicators/script/engine';
import { runScript } from '../desktop/indicators/script/runtime';
import type { OHLCV } from '../src/plugin';

const SRC = `
strategy('MA cross', { overlay: true, volume: 0.1 });
const fast = ta.ema(close, input('fast', 5, { min: 1 }));
const slow = ta.ema(close, input('slow', 12, { min: 1 }));
const up = ta.crossover(fast, slow);
const down = ta.crossunder(fast, slow);
target(close.map((_, i) => (up[i] ? 1 : down[i] ? -1 : null)));
plot(fast, 'Fast');
box(0, 1, 1.2, 1.1, { color: 'red' });
label(0, 1.1, 'X');
`;

function makeBars(n: number): OHLCV[] {
    const start = Date.UTC(2026, 0, 1);
    const out: OHLCV[] = [];
    let p = 1.1;
    for (let i = 0; i < n; i += 1) {
        p += Math.sin(i / 8) * 0.002 + Math.cos(i / 3) * 0.0008;
        out.push({ time: start + i * 3_600_000, open: p, high: p + 0.002, low: p - 0.002, close: p + 0.0005, volume: 10 });
    }
    return out;
}

describe('lightweight backtest figures and curve thinning', () => {
    it('runBacktestFigures matches backtestReport figures identically', () => {
        const bars = makeBars(400);
        const spec = fallbackSpec('EURUSD', bars);
        const props = strategyProps({ initial_capital: 10_000, commission: 3, slippage: 2 }, 0.1);
        const start = bars[50]!.time;
        const out = runScript(SRC, bars, { fast: 5, slow: 12 });
        const full = runBacktest(bars, out.target!, { spec, props, start });
        const report = backtestReport(full, props.capital, 'EURUSD');
        const figs = runBacktestFigures(bars, out.target!, { spec, props, start });

        expect(figs.trades).toBe(report.stats.trades);
        expect(figs.net).toBeCloseTo(report.stats.net, 10);
        expect(figs.winRate).toBe(report.stats.winRate);
        expect(figs.profitFactor).toBe(report.stats.profitFactor);
        expect(figs.maxDrawdown).toBeCloseTo(report.maxDrawdown, 10);
    });

    it('thins equity and drawdown curves while preserving exact max drawdown from every bar', () => {
        const bars = makeBars(200);
        const equity = bars.map((_, i) => (i === 53 ? 8_500 : 10_000 + i));
        const res = {
            stats: { trades: 0, wins: 0, losses: 0, winRate: null, profitFactor: null, expectancy: null, averageWin: null, averageLoss: null, netProfit: 0, maxDrawdown: 0, maxDrawdownPct: 0 },
            state: {} as ReturnType<typeof runBacktest>['state'],
            executions: [],
            trades: [],
            equity,
            equityTime: bars.map((b) => b.time),
            refused: [],
            costs: 0,
        };
        const thinned = backtestReport(res, 10_000, 'EURUSD', 20);
        // Stride = ceil(200 / 20) = 10 -> 20 sampled points + last bar.
        expect(thinned.equity.length).toBeLessThanOrEqual(21);
        expect(thinned.drawdown.length).toBe(thinned.equity.length);
        // Bar 53 was skipped by stride 10, yet maxDrawdown still reflects the exact peak-to-trough drop.
        expect(thinned.maxDrawdown).toBe(10_052 - 8_500);
        expect(thinned.equity[thinned.equity.length - 1]!.x).toBe(bars[bars.length - 1]!.time);
    });
});

describe('backtest worker handler', () => {
    it('extracts schema, sweeps combinations with progress, and reuses cached bars for detail lookups', () => {
        const bars = makeBars(300);
        const spec = fallbackSpec('EURUSD', bars);
        const start = bars[40]!.time;
        const replies: BacktestWorkerReply[] = [];
        const handle = createBacktestWorkerHandler((m) => replies.push(m));

        handle({ id: 1, type: 'schema', source: SRC });
        expect(replies[0]).toMatchObject({ id: 1, type: 'schema' });
        if (replies[0]?.type === 'schema') {
            expect(replies[0].inputs.map((i) => i.key)).toEqual(['fast', 'slow']);
        }

        replies.length = 0;
        const combos = [
            { fast: 4, slow: 10 },
            { fast: 5, slow: 12 },
            { fast: 6, slow: 16 },
            { fast: 8, slow: 20 },
        ];
        handle({
            id: 2,
            type: 'sweep',
            source: SRC,
            name: 'MA cross',
            barsKey: 'EURUSD|60|2026-01-01|2026-01-13',
            bars,
            combos,
            spec,
            propValues: {},
            start,
            symbol: 'EURUSD',
            rankBy: 'net',
            curvePoints: 50,
        });

        const progress = replies.filter((r) => r.type === 'progress');
        expect(progress.length).toBeGreaterThan(0);
        const done = replies.find((r) => r.type === 'sweep');
        expect(done?.type).toBe('sweep');
        if (!done || done.type !== 'sweep') throw new Error('expected sweep reply');
        expect(done.result.runs).toHaveLength(4);
        expect(done.result.detail).not.toBeNull();
        expect(done.result.detail!.report.equity.length).toBeLessThanOrEqual(51);

        // Request detail for another combination without re-sending `bars`.
        replies.length = 0;
        const other = combos[2]!;
        handle({
            id: 3,
            type: 'detail',
            source: SRC,
            barsKey: 'EURUSD|60|2026-01-01|2026-01-13',
            inputs: other,
            spec,
            propValues: {},
            start,
            symbol: 'EURUSD',
            curvePoints: 50,
        });
        expect(replies).toHaveLength(1);
        expect(replies[0]?.type).toBe('detail');
        if (replies[0]?.type === 'detail') {
            expect(replies[0].detail.report.stats.net).toBeCloseTo(done.result.runs[2]!.figures.net, 10);
        }
    });

    it('reports errors for non-strategy scripts and missing cached bars', () => {
        const bars = makeBars(30);
        const spec = fallbackSpec('EURUSD', bars);
        const replies: BacktestWorkerReply[] = [];
        const handle = createBacktestWorkerHandler((m) => replies.push(m));

        handle({
            id: 1,
            type: 'sweep',
            source: `indicator('Only plot'); plot(close);`,
            name: 'Only plot',
            barsKey: 'k1',
            bars,
            combos: [{}],
            spec,
            propValues: {},
            start: bars[0]!.time,
            symbol: 'EURUSD',
            rankBy: 'net',
            curvePoints: 100,
        });
        expect(replies[0]).toMatchObject({ id: 1, type: 'error', error: expect.stringMatching(/not a strategy/) });

        replies.length = 0;
        handle({
            id: 2,
            type: 'detail',
            source: SRC,
            barsKey: 'missing-key',
            inputs: { fast: 5, slow: 12 },
            spec,
            propValues: {},
            start: bars[0]!.time,
            symbol: 'EURUSD',
            curvePoints: 100,
        });
        expect(replies[0]).toMatchObject({ id: 2, type: 'error', error: expect.stringMatching(/no longer cached/) });
    });

    it('sharded lazy sweeps merge identically to a single-worker sweep and adapt worker count to bar size', async () => {
        expect(chooseWorkerCount(4, 5_000, 16)).toBe(1);
        expect(chooseWorkerCount(200, 10_000, 24)).toBe(6);
        expect(chooseWorkerCount(200, 10_000, 16)).toBe(4);
        expect(chooseWorkerCount(200, 10_000, 4)).toBe(1);
        expect(chooseWorkerCount(200, 100_000, 16)).toBe(2);
        expect(chooseWorkerCount(200, 200_000, 16)).toBe(1);

        const bars = makeBars(250);
        const spec = fallbackSpec('EURUSD', bars);
        const start = bars[40]!.time;
        const axes: SweepAxis[] = [
            { kind: 'range', key: 'fast', from: 3, to: 8, step: 1, type: 'int' },
            { kind: 'range', key: 'slow', from: 10, to: 18, step: 2, type: 'int' },
        ];
        // 6 × 5 = 30 combinations
        const singleReplies: BacktestWorkerReply[] = [];
        createBacktestWorkerHandler((m) => singleReplies.push(m))({
            id: 1,
            type: 'sweep',
            source: SRC,
            name: 'MA cross',
            barsKey: 'k',
            bars,
            base: { fast: 5, slow: 12 },
            axes,
            topK: 5,
            spec,
            propValues: {},
            start,
            symbol: 'EURUSD',
            rankBy: 'net',
            curvePoints: 50,
        });
        const single = singleReplies.find((r) => r.type === 'sweep');
        if (!single || single.type !== 'sweep') throw new Error('expected single sweep');
        expect(single.result.totalTested).toBe(30);

        // A worker held to a duty share rests between runs and still sweeps to the same result.
        const restedReplies: BacktestWorkerReply[] = [];
        const realNow = performance.now.bind(performance);
        let clock = 0;
        performance.now = () => (clock += 50);
        const rested = createBacktestWorkerHandler((m) => restedReplies.push(m), 0.75)({
            id: 1,
            type: 'sweep',
            source: SRC,
            name: 'MA cross',
            barsKey: 'k',
            bars,
            base: { fast: 5, slow: 12 },
            axes,
            topK: 5,
            spec,
            propValues: {},
            start,
            symbol: 'EURUSD',
            rankBy: 'net',
            curvePoints: 50,
        });
        performance.now = realNow;
        expect(restedReplies.some((r) => r.type === 'sweep')).toBe(false);
        await rested;
        const restedDone = restedReplies.find((r) => r.type === 'sweep');
        if (!restedDone || restedDone.type !== 'sweep') throw new Error('expected rested sweep');
        expect(restedDone.result.runs).toEqual(single.result.runs);

        // Run the same 30 combinations across 3 independent worker shards [0..10), [10..20), [20..30)
        const shardRuns = [];
        let totalTested = 0;
        for (let w = 0; w < 3; w += 1) {
            const out: BacktestWorkerReply[] = [];
            createBacktestWorkerHandler((m) => out.push(m))({
                id: w + 1,
                type: 'sweep',
                source: SRC,
                name: 'MA cross',
                barsKey: 'k',
                bars,
                base: { fast: 5, slow: 12 },
                axes,
                startIndex: w * 10,
                endIndex: (w + 1) * 10,
                includeDetail: false,
                topK: 5,
                spec,
                propValues: {},
                start,
                symbol: 'EURUSD',
                rankBy: 'net',
                curvePoints: 50,
            });
            const done = out.find((r) => r.type === 'sweep');
            if (!done || done.type !== 'sweep') throw new Error('expected shard sweep');
            totalTested += done.result.totalTested;
            shardRuns.push(...done.result.runs);
        }
        expect(totalTested).toBe(30);
        const merged = retainTopRuns(shardRuns, (r) => r.figures, 5);
        for (const by of ['net', 'profitFactor', 'winRate', 'drawdown'] as const) {
            const expectedTop = rankRuns(single.result.runs, (r) => r.figures, by)
                .slice(0, 5)
                .map((r) => r.index);
            const mergedTop = rankRuns(merged, (r) => r.figures, by)
                .slice(0, 5)
                .map((r) => r.index);
            expect(mergedTop).toEqual(expectedTop);
        }
    });
});

describe('sweep with an out-of-sample split', () => {
    it('ranks on the in-sample part and returns every combination’s split figures', () => {
        const bars = makeBars(300);
        const spec = fallbackSpec('EURUSD', bars);
        const start = bars[40]!.time;
        const split = bars[200]!.time;
        const axes: SweepAxis[] = [
            { kind: 'range', key: 'fast', from: 3, to: 6, step: 1, type: 'int' },
            { kind: 'range', key: 'slow', from: 10, to: 14, step: 2, type: 'int' },
        ];
        const replies: BacktestWorkerReply[] = [];
        createBacktestWorkerHandler((m) => replies.push(m))({
            id: 1,
            type: 'sweep',
            source: SRC,
            name: 'MA cross',
            barsKey: 'k',
            bars,
            base: { fast: 5, slow: 12 },
            axes,
            topK: 3,
            spec,
            propValues: {},
            start,
            symbol: 'EURUSD',
            rankBy: 'net',
            curvePoints: 50,
            split,
        });
        const done = replies.find((r) => r.type === 'sweep');
        if (!done || done.type !== 'sweep') throw new Error('expected a sweep result');
        const { splitStats, runs, detail } = done.result;
        // 4 × 3 combinations, four numbers each, every one filled in.
        expect(splitStats).toHaveLength(12 * 4);
        expect([...splitStats!].every((v) => !Number.isNaN(v))).toBe(true);
        for (const r of runs) {
            const o = r.index * 4;
            expect(r.figures.split).toBeDefined();
            expect(splitStats![o]).toBeCloseTo(r.figures.split!.is.net, 8);
            expect(splitStats![o + 1]).toBe(r.figures.split!.is.trades);
            expect(splitStats![o + 2]).toBeCloseTo(r.figures.split!.oos.net, 8);
        }
        // The detail run is the best one in sample, not over the whole range.
        const bestIs = Math.max(...Array.from({ length: 12 }, (_, i) => splitStats![i * 4]!));
        expect(runs.find((r) => r.index === detail!.index)!.figures.split!.is.net).toBeCloseTo(bestIs, 8);
    });
});
