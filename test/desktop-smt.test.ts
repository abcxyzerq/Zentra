// SMT divergences: two swings of the chart joined by an uncrossed line, where only one of the chart
// and its correlated symbol made the higher high (lower low).
import { describe, it, expect } from 'vitest';
import type { NativeIndicatorContext, NativeIndicatorOutput, OHLCV, BarRange, InputValue } from '../src/plugin';
import {
    smtDescriptor,
    findSmt,
    findFvgSmt,
    withoutBroken,
    mergeSmts,
    swings,
    pairedSymbol,
    sweptPool,
    shiftsStructure,
    correlation,
    scoreSmts,
    passesConfluences,
    htfArray,
    inPremium,
    htfBias,
    htfTimeframe,
    movesOpposite,
    flipBar,
    SmtIndicator,
    type Smt,
    type ConfluenceSettings,
} from '../desktop/indicators/smt';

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

const NO_CONFLUENCES = Object.fromEntries(['sweep', 'time', 'mss', 'corr', 'shortfall', 'multi', 'zone', 'premium', 'bias', 'fractal'].map((k) => [`cf_${k}`, 'Off']));
const OFF = { sweep: 'off', time: 'off', mss: 'off', corr: 'off', shortfall: 'off', multi: 'off', zone: 'off', premium: 'off', bias: 'off', fractal: 'off' } as const;

describe('SMT confluences', () => {
    /** Hourly bars from New York midnight of Nov 25, 2026 (UTC-5). */
    const NY0 = Date.UTC(2026, 10, 25, 5);
    const nyBars = (highs: number[]): OHLCV[] => highs.map((h, i) => ({ time: NY0 + i * H, open: h - 1, high: h, low: h - 2, close: h - 1 }));
    const ohlc = (rows: Array<[number, number, number, number]>): OHLCV[] => rows.map(([open, high, low, close], i) => ({ time: T0 + i * H, open, high, low, close }));
    const opts = { from: 0, len: 2, tol: 0.1, intraday: true, sessions: false };

    it('names the previous day high a new high sweeps, unless a bar took it before', () => {
        const highs = Array.from({ length: 40 }, () => 5);
        highs[10] = 10;
        highs[36] = 12;
        expect(sweptPool(nyBars(highs), 36, 12, true, opts)).toBe('day');
        expect(sweptPool(nyBars(highs), 36, 12, true, { ...opts, intraday: false })).toBe('swing');
        highs[30] = 11;
        expect(sweptPool(nyBars(highs), 36, 12, true, opts)).toBeNull();
    });

    it('takes the last finished London session and equal swings as pools', () => {
        // London 02:00-05:00 of Nov 26 is bars 26-28; the high sits at 27.
        const highs = Array.from({ length: 40 }, () => 5);
        highs[27] = 9;
        highs[36] = 10;
        expect(sweptPool(nyBars(highs), 36, 10, true, { ...opts, intraday: false, sessions: true })).toBe('london');
        const eq = Array.from({ length: 22 }, () => 5);
        eq[5] = 10;
        eq[12] = 10.05;
        expect(sweptPool(nyBars(eq), 20, 11, true, { ...opts, intraday: false })).toBe('equal');
    });

    describe('structure shift', () => {
        // Swing highs at 2 (5) and 6 (6), the swing low 0 between them at 4.
        const base: Array<[number, number, number, number]> = [
            [1, 2, 0.8, 1.5],
            [1.5, 3, 1.2, 2.5],
            [2.5, 5, 2.2, 3],
            [3, 3.5, 1, 1.5],
            [1.5, 2, 0, 1],
            [1, 3, 0.5, 2.5],
            [2.5, 6, 2, 3],
            [3, 3.5, 1, 2.5],
            [2.5, 2.8, 0.5, 2],
        ];
        const d: Smt = { kind: 'bearish', from: { index: 2, time: T0 + 2 * H, price: 5 }, to: { index: 6, time: T0 + 6 * H, price: 6 }, laggard: 'comp', level: 5 };

        it('holds when a displacement candle closes through the swing low between the swings', () => {
            expect(shiftsStructure(ohlc([...base, [2, 2.1, -1, -0.8]]), d, 2, 20)).toBe(true);
        });
        it('does not hold for a small-bodied break, a break too late, or a new high first', () => {
            expect(shiftsStructure(ohlc([...base, [-0.5, 2, -1, -0.8]]), d, 2, 20)).toBe(false);
            expect(shiftsStructure(ohlc([...base, [2, 2.1, -1, -0.8]]), d, 2, 2)).toBe(false);
            expect(shiftsStructure(ohlc([...base.slice(0, 8), [2.5, 7, 0.5, 2], [2, 2.1, -1, -0.8]]), d, 2, 20)).toBe(false);
        });
    });

    it('correlates bar-to-bar returns', () => {
        const highs = Array.from({ length: 60 }, (_, i) => 200 + 10 * Math.sin(i * 1.3) + i);
        const chart = bars(highs);
        const same = new Map(chart.map((b) => [b.time, b]));
        expect(correlation(chart, same, 59, 50)).toBeCloseTo(1, 6);
        const mirror = new Map(bars(highs.map((h) => 600 - h)).map((b) => [b.time, b]));
        expect(correlation(chart, mirror, 59, 50)!).toBeLessThan(-0.9);
        expect(correlation(chart, new Map(), 59, 50)).toBeNull();
    });

    it('scores an SMT and filters on Required confluences and the minimum', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1]);
        const comp = bars([1, 2, 5, 2, 1, 2, 4, 2, 1]);
        const c: ConfluenceSettings = {
            modes: { ...OFF, time: 'score', shortfall: 'score' },
            min: 1,
            mssBars: 20,
            corrLength: 50,
            corrMin: 0.7,
            shortfall: 0,
        };
        // Bar 6 opens at 01:00 New York, outside every kill zone; the comparison stays 1 short of 5.
        const [d] = scoreSmts(findSmt(chart, comp, 2, 300), chart, comp, 2, 300, 3600, c);
        expect(d!.confluences).toEqual({ time: false, shortfall: true });
        expect(passesConfluences(d!, c)).toBe(true);
        expect(passesConfluences(d!, { ...c, min: 2 })).toBe(false);
        expect(passesConfluences(d!, { ...c, modes: { ...c.modes, time: 'required' } })).toBe(false);
        // 1 point short is under a quarter of the comparison's ~100-point true range.
        const [far] = scoreSmts(findSmt(chart, comp, 2, 300), chart, comp, 2, 300, 3600, { ...c, shortfall: 0.25 });
        expect(far!.confluences!.shortfall).toBe(false);
        // On a daily chart the kill zone does not count.
        expect(scoreSmts(findSmt(chart, comp, 2, 300), chart, comp, 2, 300, 86_400, c)[0]!.confluences).toEqual({ shortfall: true });
    });
});

describe('SMT higher-timeframe and multi-symbol confluences', () => {
    const ohlc = (rows: Array<[number, number, number, number]>): OHLCV[] => rows.map(([open, high, low, close], i) => ({ time: T0 + i * H, open, high, low, close }));

    it('finds the bearish gap, order block or breaker a swing high trades into', () => {
        // A bearish gap between bar 0's low (10) and bar 2's high (8).
        const gap = ohlc([[12, 13, 10, 11], [11, 11, 7, 7.5], [7.5, 8, 6, 6.5], [6.5, 7, 5, 6]]);
        expect(htfArray(gap, 4, true, 9, 8.5)).toBe('fvg');
        expect(htfArray(gap, 4, true, 7.9, 7.5)).toBeNull();
        // A close above the gap's top before the swing: it no longer stands.
        expect(htfArray([...gap, { time: T0 + 4 * H, open: 6, high: 11, low: 6, close: 10.5 }], 5, true, 9, 8.5)).toBeNull();
        // An up candle whose next candle closes under its low: a bearish order block 9-10.
        const block = ohlc([[9.2, 10, 9, 9.8], [9.8, 9.9, 7, 7.2], [7.2, 8, 7.1, 7.8]]);
        expect(htfArray(block, 3, true, 9.5, 9.4)).toBe('ob');
        // A bullish block (down candle, then a close over its high) the price later closes under: a bearish breaker.
        const breaker = ohlc([[10, 10.2, 9, 9.1], [9.1, 11, 8.4, 10.8], [10.8, 10.9, 8, 8.5], [8.5, 8.6, 7.5, 8]]);
        expect(htfArray(breaker, 4, true, 9.5, 9.2)).toBe('breaker');
    });

    it('reads premium or discount within the last swing range, and the bias from the last close through a swing', () => {
        // Swing high 10 at bar 2, swing low 0 at bar 6, then a rise through 10.
        const h = ohlc([[3, 4, 2, 3], [3, 6, 3, 5], [5, 10, 5, 6], [6, 7, 4, 5], [5, 6, 3, 4], [4, 5, 2, 3], [3, 4, 0, 2], [2, 4, 1, 3], [3, 5, 2, 4], [4, 11, 4, 10.5]]);
        expect(inPremium(h, 9, 2, true, 6)).toBe(true);
        expect(inPremium(h, 9, 2, true, 4)).toBe(false);
        expect(inPremium(h, 9, 2, false, 4)).toBe(true);
        expect(htfBias(h, 9, 2)).toBe(null);
        expect(htfBias(h, 10, 2)).toBe('bullish');
    });

    it('steps the higher timeframe up from the chart, and reads a symbol that moves against the chart upside down', () => {
        expect([htfTimeframe('Auto', '5'), htfTimeframe('Auto', '15'), htfTimeframe('Auto', '60'), htfTimeframe('Auto', '240'), htfTimeframe('1h', '5')]).toEqual(['60', '240', 'D', 'W', '60']);
        const highs = Array.from({ length: 40 }, (_, i) => 100 + 5 * Math.sin(i));
        const chart = bars(highs);
        const mirror = bars(highs.map((v) => 300 - v));
        expect(movesOpposite(chart, mirror)).toBe(true);
        expect(movesOpposite(chart, chart)).toBe(false);
        expect(movesOpposite(chart, mirror.map(flipBar))).toBe(false);
        expect(flipBar({ time: 0, open: 1, high: 3, low: 0, close: 2 })).toEqual({ time: 0, open: -1, high: -0, low: -3, close: -2 });
    });

    it('scores the second symbol and a fractal SMT on the higher timeframe', () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1]);
        const comp = bars([1, 2, 5, 2, 1, 2, 4, 2, 1]);
        const c: ConfluenceSettings = { modes: { ...OFF, multi: 'score', fractal: 'score' }, min: 0, mssBars: 20, corrLength: 50, corrMin: 0.7, shortfall: 0 };
        // The 4-hour bars: an SMT of the same direction whose newer swing candle (16:00-20:00 of the day before) holds none of the chart's swings.
        const H4 = 4 * H;
        const htfBars = (hs: number[]) => hs.map((h, i) => ({ time: T0 - 9 * H4 + i * H4, open: h - 50, high: h, low: h - 100, close: h - 50 }));
        const smts = findSmt(chart, comp, 2, 300);
        const score = (comp2: OHLCV[], htf: OHLCV[]) => scoreSmts(smts, chart, comp, 2, 300, 3600, c, { comp2, htf: { ms: H4, chart: htf, comp: htfBars([1, 2, 5, 2, 1, 2, 4, 2, 1, 0, 0]) } })[0]!.confluences;
        // Second symbol held back with the comparison; the higher timeframe's newer swing (bar 6) ends before the chart's.
        expect(score(bars([1, 2, 5, 2, 1, 2, 3, 2, 1]), htfBars([1, 2, 5, 2, 1, 2, 6, 2, 1, 0, 0]))).toEqual({ multi: true, fractal: false });
        // Second symbol made the higher high too; the higher timeframe's newer swing candle holds the chart's.
        const late = (hs: number[]) => hs.map((h, i) => ({ time: T0 + (i - 6) * H4 + 4 * H, open: h - 50, high: h, low: h - 100, close: h - 50 }));
        const r = scoreSmts(smts, chart, comp, 2, 300, 3600, c, { comp2: bars([1, 2, 5, 2, 1, 2, 7, 2, 1]), htf: { ms: H4, chart: late([1, 2, 5, 2, 1, 2, 6, 2, 1]), comp: late([1, 2, 5, 2, 1, 2, 4, 2, 1]) } })[0]!.confluences;
        expect(r).toEqual({ multi: false, fractal: true });
    });
});

describe('SMT indicator', () => {
    function harness(chart: OHLCV[], comp: OHLCV[], symbol = '', inputs: Record<string, InputValue> = {}) {
        const outs: NativeIndicatorOutput[] = [];
        const calls: Array<{ ticker: string; tf: string; range: BarRange }> = [];
        const streams: Array<(bar: OHLCV) => void> = [];
        const provider = {
            getBars: async (ticker: string, tf: string, range: BarRange) => {
                calls.push({ ticker, tf, range });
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
        smt.start(ctx, { symbol, ...NO_CONFLUENCES, ...inputs });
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

    it('hides an SMT without its confluences by default, and shows the score when they count', async () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1]);
        const comp = bars([1, 2, 5, 2, 1, 2, 4, 2, 1, 1]);
        // The default asks for an SMT of the same direction on the higher timeframe, which this one lacks.
        const inputs = smtDescriptor().defaultInputs();
        expect(Object.fromEntries(Object.entries(inputs).filter(([k, v]) => k.startsWith('cf_') && v !== 'Score'))).toEqual({ cf_min: 0, cf_corr: 'Off', cf_shortfall: 'Off', cf_fractal: 'Required' });
        const defaults = harness(chart, comp, '', inputs);
        await flush();
        expect(defaults.last().lines).toEqual([]);

        const scored = harness(chart, comp, '', { cf_time: 'Score', cf_shortfall: 'Score', shortfall_atr: 0, cf_min: 1 });
        await flush();
        expect(scored.last().labels![0]).toMatchObject({ text: 'SMT 1/2 - SP500' });
        expect(scored.last().labels![0]!.tooltip).toContain('Confluences 1/2: clear divergence');
    });

    it('loads the second symbol and the higher timeframe once per higher-timeframe candle', async () => {
        const chart = bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1]);
        const h = harness(chart, bars([1, 2, 5, 2, 1, 2, 4, 2, 1, 1]), '', { symbol2: 'US30', cf_multi: 'Score', cf_bias: 'Score', cf_fractal: 'Score' });
        await flush();
        expect(h.calls.map((c) => `${c.ticker}@${c.tf}`).sort()).toEqual(['NAS100@D', 'SP500@60', 'SP500@D', 'US30@60']);
        expect(h.last().labels![0]!.text).toMatch(/^SMT \d\/\d - SP500$/);
        // The next chart bar asks the comparisons again; the daily candles have not closed yet.
        chart.push({ ...chart[chart.length - 1]!, time: chart[chart.length - 1]!.time + H });
        h.smt.onBars();
        await flush();
        expect(h.calls.slice(4).map((c) => `${c.ticker}@${c.tf}`).sort()).toEqual(['SP500@60', 'US30@60']);
    });

    it('compares with the symbol set in its inputs', async () => {
        const h = harness(bars([1, 2, 5, 2, 1, 2, 6, 2, 1, 1]), [], 'US30');
        await flush();
        expect(h.calls.map((c) => c.ticker)).toEqual(['US30']);
        expect(h.last().lines).toEqual([]);
    });
});
