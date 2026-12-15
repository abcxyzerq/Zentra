import { describe, expect, it } from 'vitest';
import { createBacktestWorkerHandler, type BacktestWorkerReply } from '../desktop/algo/backtest-runner';
import { comparisonKeys, comparisonTag, loadComparisons } from '../desktop/indicators/script/comparison';
import { fallbackSpec } from '../desktop/indicators/script/engine';
import { runScript } from '../desktop/indicators/script/runtime';
import type { OHLCV } from '../src/plugin';

const H = 3_600_000;
const bar = (t: number, c: number): OHLCV => ({ time: t * H, open: c, high: c + 1, low: c - 1, close: c, volume: 1 });

const READ = `
indicator('Compare');
const other = symbolBars(input('cmp', '', { type: 'symbol' }));
plot(other.close, other.symbol);
`;

describe('script comparison symbols', () => {
    it('lines the other symbol up with the chart bars by time', () => {
        const chart = [bar(1, 10), bar(2, 11), bar(3, 12), bar(4, 13)];
        // The other symbol misses hour 2 and has an extra hour 0.
        const other = [bar(0, 99), bar(1, 20), bar(3, 22), bar(4, 23)];
        const out = runScript(READ, chart, { cmp: 'SP500' }, false, { SP500: { symbol: 'SP500', bars: other } });
        expect(out.plots[0]!.title).toBe('SP500');
        expect(out.plots[0]!.values).toEqual([20, null, 22, 23]);
    });

    it('declares a symbol input and reads the inputs without loaded bars', () => {
        const out = runScript(READ, [], {}, true);
        expect(out.inputs[0]).toMatchObject({ key: 'cmp', type: 'symbol', defval: '' });
    });

    it('names the missing symbol when nothing was loaded for it', () => {
        expect(() => runScript(READ, [bar(1, 10)], { cmp: 'SP500' })).toThrow(/symbolBars\("SP500"\): no bars loaded/);
        expect(() => runScript(READ, [bar(1, 10)])).toThrow(/no comparison symbol/);
    });

    it('loads each symbol input once and picks the usual pair for an empty one', async () => {
        const schema = runScript(READ, [], {}, true).inputs;
        expect(comparisonKeys(schema, {})).toEqual(['']);
        const asked: string[] = [];
        const got = await loadComparisons(['', 'XAGUSD'], 'NAS100.r', async (s) => {
            asked.push(s);
            return [bar(1, 1)];
        });
        expect(asked.sort()).toEqual(['SP500.r', 'XAGUSD']);
        expect(got['']!.symbol).toBe('SP500.r');
        expect(comparisonTag(got)).toBe('|=SP500.r,XAGUSD=XAGUSD');
        expect(await loadComparisons([''], 'BTCUSDT', async () => [])).toEqual({ '': { symbol: 'ETHUSDT', bars: [] } });
        expect(await loadComparisons([''], 'USDJPY', async () => [])).toEqual({});
    });

    it('carries comparison bars to a backtest worker with its bars', async () => {
        const src = `
strategy('Leader', { overlay: true });
const o = symbolBars(input('cmp', '', { type: 'symbol' }));
target(close.map((_, i) => (o.close[i] != null && o.close[i] > 20 ? 1 : 0)));
`;
        const chart = Array.from({ length: 40 }, (_, i) => bar(i, 10 + (i % 5)));
        const other = Array.from({ length: 40 }, (_, i) => bar(i, i >= 20 && i < 30 ? 30 : 10));
        const replies: BacktestWorkerReply[] = [];
        const handle = createBacktestWorkerHandler((m) => replies.push(m));
        await handle({
            id: 1,
            type: 'detail',
            source: src,
            barsKey: 'k|cmp',
            bars: chart,
            comparisons: { '': { symbol: 'B', bars: other } },
            inputs: {},
            spec: fallbackSpec('A', chart),
            propValues: {},
            start: 0,
            symbol: 'A',
            curvePoints: 10,
        });
        const reply = replies.find((r) => r.type === 'detail');
        expect(replies.find((r) => r.type === 'error')).toBeUndefined();
        expect(reply && reply.type === 'detail' && reply.detail.report.stats.trades).toBe(1);
    });
});
