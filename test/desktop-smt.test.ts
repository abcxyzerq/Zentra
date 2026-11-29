// SMT divergences: two swings of the chart joined by an uncrossed line, where only one of the chart
// and its correlated symbol made the higher high (lower low).
import { describe, it, expect } from 'vitest';
import type { NativeIndicatorContext, NativeIndicatorOutput, OHLCV, BarRange, InputValue } from '../src/plugin';
import { findSmt, findFvgSmt, withoutBroken, mergeSmts, swings, pairedSymbol, SmtIndicator, type Smt } from '../desktop/indicators/smt';

const H = 3_600_000;
const T0 = Date.UTC(2026, 10, 26);
/** Hourly bars from highs; each low sits 100 below its high, so only the highs swing. */
const bars = (highs: number[]): OHLCV[] => highs.map((h, i) => ({ time: T0 + i * H, open: h - 50, high: h, low: h - 100, close: h - 50 }));
/** Hourly bars from lows; each high sits 100 above its low. */
const lowBars = (lows: number[]): OHLCV[] => lows.map((l, i) => ({ time: T0 + i * H, open: l + 50, high: l + 100, low: l, close: l + 50 }));

const flush = async () => {
    for (let i = 0; i < 10; i++) await Promise.resolve();
};

describe('SMT detection', () => {
    it('finds a bearish SMT when the chart makes a higher high and the comparison does not', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1]);
        expect(findSmt(chart, bars([1, 2, 5, 2, 1, 2, 4, 2, 1]), 2, 300)).toEqual([
            { kind: 'bearish', from: { index: 2, time: T0 + 2 * H, price: 5 }, to: { index: 6, time: T0 + 6 * H, price: 6 }, laggard: 'comp', level: 5 },
        ]);
        // Both made the higher high: no divergence.
        expect(findSmt(chart, bars([1, 2, 5, 2, 1, 2, 7, 2, 1]), 2, 300)).toEqual([]);
    });

    it('counts the other direction too: the comparison breaks the high, the chart does not', () => {
        const smt = findSmt(bars([1, 2, 6, 2, 1, 2, 5, 2, 1]), bars([1, 2, 5, 2, 1, 2, 6, 2, 1]), 2, 300);
        expect(smt.map((d) => [d.kind, d.from.index, d.to.index])).toEqual([['bearish', 2, 6]]);
    });

    it('finds a bullish SMT between two swing lows', () => {
        const smt = findSmt(lowBars([9, 8, 3, 8, 9, 8, 2, 8, 9]), lowBars([9, 8, 3, 8, 9, 8, 4, 8, 9]), 2, 300);
        expect(smt.map((d) => [d.kind, d.from.price, d.to.price])).toEqual([['bullish', 3, 2]]);
    });

    it('pairs past a newer swing that agrees, as long as no bar crosses the line', () => {
        // Swings at 2 (10), 6 (7), 10 (12): the comparison agrees against 6 but not against 2.
        const chart = bars([1, 2, 10, 2, 1, 2, 7, 2, 1, 2, 12, 2, 1]);
        const comp = bars([1, 2, 10, 2, 1, 2, 6, 2, 1, 2, 8, 2, 1]);
        expect(findSmt(chart, comp, 2, 300).map((d) => [d.from.index, d.to.index])).toEqual([[2, 10]]);
    });

    it('never joins two swings across a bar that pokes through the line', () => {
        const chart = bars([1, 2, 5, 2, 9, 9, 2, 1, 2, 6, 2, 1]);
        const comp = bars([1, 2, 20, 2, 1, 1, 2, 1, 2, 3, 2, 1]);
        expect(findSmt(chart, comp, 2, 300).some((d) => d.from.index === 2 && d.to.index === 9)).toBe(false);
    });

    it('joins two swings when a bar between dips past one end but stays clear of the line', () => {
        // The bar after the first low dips under the second low, above the sloped line itself.
        const smt = findSmt(lowBars([9, 8, 3, 3.2, 9, 9, 9, 9, 8, 3.5, 8, 9]), lowBars([9, 8, 3, 3.2, 9, 9, 9, 9, 8, 2, 8, 9]), 2, 300);
        expect(smt.map((d) => [d.kind, d.from.index, d.to.index])).toEqual([['bullish', 2, 9]]);
    });

    it('reads each swing of the comparison on its own bars when two swings sit close', () => {
        // Swings 3 bars apart: the comparison's high between them must not count for both.
        const smt = findSmt(bars([1, 2, 10, 5, 6, 9, 2, 1]), bars([1, 2, 10, 5, 12, 11, 2, 1]), 2, 300);
        expect(smt.map((d) => [d.kind, d.from.index, d.to.index])).toEqual([['bearish', 2, 5]]);
    });

    it('matches the comparison by bar time and skips swings it has no bars for', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1]);
        expect(findSmt(chart, bars([1, 2, 5, 2, 1, 2, 4, 2, 1]).slice(5), 2, 300)).toEqual([]);
    });

    it('looks only at the last bars asked for', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1]);
        expect(findSmt(chart, bars([1, 2, 5, 2, 1, 2, 4, 2, 1]), 2, 5)).toEqual([]);
    });
});

describe('FVG-based SMT detection', () => {
    /** Hourly bars from [high, low] pairs. */
    const hl = (rows: Array<[number, number]>): OHLCV[] => rows.map(([h, l], i) => ({ time: T0 + i * H, open: l, high: h, low: l, close: h }));
    // A bullish gap on bars 0-2 (10 < 12), then a swing low at 5 that stays above it.
    const chart = hl([[10, 8], [14, 9], [16, 12], [18, 15], [17, 14], [16, 13], [17, 14]]);

    it('finds a bullish SMT(F) when only the comparison trades back into the gap both left', () => {
        const comp = hl([[10, 8], [14, 9], [16, 12], [18, 15], [17, 14], [16, 11], [17, 14]]);
        expect(findFvgSmt(chart, comp, 1, 300)).toEqual([
            { kind: 'bullish', from: { index: 1, time: T0 + H, price: 9 }, to: { index: 5, time: T0 + 5 * H, price: 13 }, fvg: true, laggard: 'chart', level: 12 },
        ]);
        // The regular swing comparison sees nothing here: the chart has a single swing low.
        expect(findSmt(chart, comp, 1, 300)).toEqual([]);
    });

    it('finds nothing when both or neither tap their gap', () => {
        expect(findFvgSmt(chart, chart, 1, 300)).toEqual([]);
        const both = hl([[10, 8], [14, 9], [16, 12], [18, 15], [17, 14], [16, 11], [17, 14]]);
        expect(findFvgSmt(both, both, 1, 300)).toEqual([]);
    });

    it('skips a gap one symbol had already tapped before the swing', () => {
        const comp = hl([[10, 8], [14, 9], [16, 12], [18, 11], [17, 14], [16, 11], [17, 14]]);
        expect(findFvgSmt(chart, comp, 1, 300)).toEqual([]);
    });
});

describe('broken, merged and early SMTs', () => {
    it('drops an SMT once the comparison trades through the high it failed to reach', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1, 1]);
        const held = bars([1, 2, 5, 2, 1, 2, 4, 2, 1, 1, 5]);
        expect(withoutBroken(findSmt(chart, held, 2, 300), chart, held)).toHaveLength(1);
        const broke = bars([1, 2, 5, 2, 1, 2, 4, 2, 1, 1, 5.5]);
        expect(withoutBroken(findSmt(chart, broke, 2, 300), chart, broke)).toEqual([]);
    });

    it('drops an SMT once the chart, when it held back, trades through its own earlier high', () => {
        const comp = bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1, 1]);
        const chart = bars([1, 2, 6, 2, 1, 2, 5, 2, 1, 1, 7]);
        const smt = findSmt(chart, comp, 2, 300);
        expect(smt.map((d) => [d.laggard, d.level])).toEqual([['chart', 6]]);
        expect(withoutBroken(smt, chart, comp)).toEqual([]);
    });

    it('keeps the newest of the SMTs that share an extreme', () => {
        const at = (index: number, price: number) => ({ index, time: T0 + index * H, price });
        const a: Smt = { kind: 'bearish', from: at(2, 10), to: at(6, 8), laggard: 'chart', level: 10 };
        const b: Smt = { kind: 'bearish', from: at(2, 10), to: at(9, 9), laggard: 'chart', level: 10 };
        const c: Smt = { kind: 'bearish', from: at(6, 8), to: at(9, 9), laggard: 'comp', level: 1 };
        expect(mergeSmts([a, b, c])).toEqual([b, c]);
    });

    it('takes the newest high as a swing early, before the bars after it confirm it', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6]);
        expect(swings(chart, 2, true)).toEqual([2]);
        expect(swings(chart, 2, true, 0, true)).toEqual([2, 6]);
    });
});

describe('comparison pairing', () => {
    it('pairs the usual correlated symbols and keeps a broker suffix', () => {
        expect(pairedSymbol('NAS100')).toBe('SP500');
        expect(pairedSymbol('SP500')).toBe('NAS100');
        expect(pairedSymbol('XAUUSD.r')).toBe('XAGUSD.r');
        expect(pairedSymbol('USDJPY')).toBeNull();
    });
});

describe('SMT indicator', () => {
    function harness(chart: OHLCV[], comp: OHLCV[], symbol = '', inputs: Record<string, InputValue> = {}) {
        const outs: NativeIndicatorOutput[] = [];
        const calls: Array<{ ticker: string; range: BarRange }> = [];
        const streams: Array<(bar: OHLCV) => void> = [];
        const provider = {
            getBars: async (ticker: string, _tf: string, range: BarRange) => {
                calls.push({ ticker, range });
                return comp.slice();
            },
            subscribe: (_ticker: string, _tf: string, onBar: (bar: OHLCV) => void) => {
                streams.push(onBar);
                return () => void streams.splice(streams.indexOf(onBar), 1);
            },
        };
        const data = { resolve: (s: string) => ({ provider: 'mt5', ticker: s }), providerInstance: () => provider };
        const ctx = { id: 'smt', symbol: 'NAS100', timeframe: '60', live: true, bars: () => chart, data: data as never, emit: (o: NativeIndicatorOutput) => outs.push(o), pushData() {}, setStatus() {} } as NativeIndicatorContext;
        const smt = new SmtIndicator();
        smt.start(ctx, { symbol, ...inputs });
        return { smt, outs, calls, streams, last: () => outs[outs.length - 1]! };
    }

    it('draws the line and its label against the paired symbol, fetched once per chart bar', async () => {
        // The last bar is forming: the swing at 6 confirms on the two closed bars after it.
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1]);
        const h = harness(chart, bars([1, 2, 5, 2, 1, 2, 4, 2, 1, 1]));
        await flush();
        expect(h.calls.map((c) => c.ticker)).toEqual(['SP500']);
        const out = h.last();
        expect(out.lines).toHaveLength(1);
        expect(out.lines![0]).toMatchObject({ x1: 2, y1: 5, x2: 6, y2: 6 });
        expect(out.labels![0]).toMatchObject({ x: 4, y: 5.5, text: 'SMT - SP500', style: 'label_down' });
        expect(out.labels![0]!.tooltip).toContain('Bearish 1H SMT formed');
        expect(out.labels![0]!.tooltip).toContain('Duration: 4h');

        // A tick on the forming bar neither refetches nor re-emits.
        const emitted = h.outs.length;
        chart[chart.length - 1] = { ...chart[chart.length - 1]!, close: 0.5 };
        h.smt.onBars();
        await flush();
        expect(h.calls).toHaveLength(1);
        expect(h.outs).toHaveLength(emitted);

        // A new bar asks the comparison again.
        chart.push({ ...chart[chart.length - 1]!, time: chart[chart.length - 1]!.time + H });
        h.smt.onBars();
        await flush();
        expect(h.calls).toHaveLength(2);
    });

    it('reads the forming candles with faster detection, and streams the comparison', async () => {
        // The swing at 6 confirms only with the forming bar 8; the comparison has no bar 8 yet.
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1]);
        const comp = bars([1, 2, 5, 2, 1, 2, 4, 2]);
        const slow = harness(chart, comp);
        await flush();
        expect(slow.last().lines).toEqual([]);
        expect(slow.streams).toHaveLength(0);

        const fast = harness(chart, comp, '', { faster: true });
        await flush();
        expect(fast.last().lines).toHaveLength(1);
        // The comparison's forming bar trades through its earlier high: the SMT is broken.
        fast.streams[0]!({ time: T0 + 8 * H, open: 4, high: 5.5, low: 1, close: 5 });
        expect(fast.last().lines).toEqual([]);
        fast.smt.stop();
        expect(fast.streams).toHaveLength(0);
    });

    it('compares with the symbol set in its inputs', async () => {
        const h = harness(bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1]), [], 'US30');
        await flush();
        expect(h.calls.map((c) => c.ticker)).toEqual(['US30']);
        expect(h.last().lines).toEqual([]);
    });
});
