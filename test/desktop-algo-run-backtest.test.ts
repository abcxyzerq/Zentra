import { describe, expect, it, vi } from 'vitest';
import { runBacktest } from '../desktop/algo/backtest';
import { backtestReport } from '../desktop/algo/backtest-report';
import { backtestStrategy, type BarCache } from '../desktop/algo/run-backtest';
import { fallbackSpec } from '../desktop/indicators/script/engine';
import { strategyProps } from '../desktop/algo/properties';
import type { ScriptResult, ScriptTarget } from '../desktop/indicators/script/runtime';
import type { OHLCV } from '../src/plugin';

const H = 3_600_000;
const bars: OHLCV[] = Array.from({ length: 40 }, (_, i) => {
    const p = 1.1 + Math.sin(i / 3) * 0.01;
    return { time: i * H, open: p, high: p + 0.001, low: p - 0.001, close: p + 0.0005, volume: 1 };
});
const target: ScriptTarget = { signal: bars.map((_, i) => (i % 8 < 4 ? 1 : 0)), volume: bars.map(() => 0.1), sl: bars.map(() => 0), tp: bars.map(() => 0) };

const harness = (out: Partial<ScriptResult>) => {
    const getBars = vi.fn(async () => bars);
    const data = { resolve: () => ({ provider: 'p', ticker: 'EURUSD' }), providerInstance: () => ({ getBars }) };
    const runner = { run: vi.fn(async () => out as ScriptResult) };
    return { getBars, runner, data: data as never, runnerArg: runner as never };
};

describe('backtestStrategy', () => {
    it('reports what runBacktest reports, and reuses the bar cache', async () => {
        const h = harness({ target, strategy: { volume: 0.1 } });
        const cache: { current: BarCache | null } = { current: null };
        const base = { source: 's', data: h.data, symbol: 'EURUSD', timeframe: '60', from: 10 * H, to: 39 * H, inputs: {}, propValues: {}, runner: h.runnerArg, cache };
        const a = await backtestStrategy(base);
        const props = strategyProps({}, 0.1);
        const result = runBacktest(bars, target, { spec: fallbackSpec('EURUSD', bars), props, start: 10 * H });
        expect(a.report).toEqual(backtestReport(result, props.capital, 'EURUSD'));
        expect(a.bars).toBe(30);
        await backtestStrategy(base);
        expect(h.getBars).toHaveBeenCalledTimes(1);
    });
    it('rejects a script that never calls target()', async () => {
        const h = harness({});
        await expect(backtestStrategy({ source: 's', data: h.data, symbol: 'EURUSD', timeframe: '60', from: 0, to: 39 * H, inputs: {}, propValues: {}, runner: h.runnerArg, name: 'Foo' })).rejects.toThrow('Foo is not a strategy: it never calls target().');
    });
    it('loads the symbol a script compares against, over the same range, once', async () => {
        const getBars = vi.fn(async () => bars);
        const data = { resolve: (s: string) => ({ provider: 'p', ticker: s }), providerInstance: () => ({ getBars }) };
        const schema = { inputs: [{ key: 'cmp', title: 'cmp', type: 'symbol', defval: '' }] } as unknown as ScriptResult;
        const run = vi.fn(async (_s: string, b: OHLCV[]) => (b.length ? ({ inputs: [], target, strategy: { volume: 0.1 } } as unknown as ScriptResult) : schema));
        const cache: { current: BarCache | null } = { current: null };
        const base = { source: 'symbolBars(x)', data: data as never, symbol: 'NAS100', timeframe: '60', from: 10 * H, to: 39 * H, inputs: {}, propValues: {}, runner: { run } as never, cache };
        await backtestStrategy(base);
        await backtestStrategy(base);
        expect(getBars.mock.calls.map((c) => (c as unknown[])[0])).toEqual(['NAS100', 'SP500']);
        expect((run.mock.calls[1] as unknown[])[4]).toEqual({ '': { symbol: 'SP500', bars } });
    });
    it('rejects an empty range', async () => {
        const h = harness({ target, strategy: { volume: 0.1 } });
        await expect(backtestStrategy({ source: 's', data: h.data, symbol: 'EURUSD', timeframe: '60', from: 500 * H, to: 600 * H, inputs: {}, propValues: {}, runner: h.runnerArg })).rejects.toThrow(/No EURUSD bars between/);
    });
});
