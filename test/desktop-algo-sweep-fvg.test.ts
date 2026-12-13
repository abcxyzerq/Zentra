import { describe, expect, it } from 'vitest';
import { runBacktest } from '../desktop/algo/backtest';
import { runScript } from '../desktop/indicators/script/runtime';
import type { PaperSpec } from '../desktop/replay/paper';
import type { OHLCV } from '../src/plugin';
import source from '../desktop/docs/examples/sweep-ifvg-fvg.js?raw';

const spec: PaperSpec = {
    symbol: 'X',
    digits: 2,
    tickSize: 0.01,
    tickValueProfit: 1,
    tickValueLoss: 1,
    volumeMin: 0.01,
    volumeMax: 100,
    volumeStep: 0.01,
    currencyProfit: 'USD',
    spread: 0,
};

// One long setup with a 2-bar swing: swing low 97 at bar 2, a bearish gap 97.5–97.8 (bar 6),
// the sweep at bar 7 (low 96.2, close back above 97), the gap closed through at bar 9 (IFVG),
// a bullish gap 97.6–98.2 at bar 10, its retest at bar 12, then a run up through the target.
const ROWS: Array<[number, number, number, number]> = [
    [100, 101, 99, 100],
    [100, 100.5, 98.5, 99],
    [99, 99, 97, 97.5],
    [97.5, 99, 97.5, 98.5],
    [98.5, 99.5, 98, 99],
    [99, 99, 97.8, 98],
    [98, 98, 96.5, 96.8],
    [96.8, 97.5, 96.2, 97.2],
    [97.2, 97.6, 96.9, 97.5],
    [97.5, 98.6, 97.4, 98.4],
    [98.4, 99.5, 98.2, 99.3],
    [99.3, 99.8, 99, 99.6],
    [99.6, 99.4, 98.1, 98.9],
    [98.9, 99.5, 98.6, 99.2],
    [99.2, 101, 99, 100.8],
    [100.8, 103, 100.5, 102.8],
    [102.8, 104.5, 102.5, 104],
    [104, 104.2, 103.5, 103.8],
];
const toBars = (rows: typeof ROWS): OHLCV[] => rows.map(([open, high, low, close], i) => ({ time: i * 60_000, open, high, low, close, volume: 1 }));

describe('sweep, IFVG, FVG retest example strategy', () => {
    it('goes long on the retest with the stop beyond the sweep and a 1:2 target', () => {
        const out = runScript(source, toBars(ROWS), { pivot: 2 });
        const t = out.target!;
        expect(t.signal.map((v, i) => (v == null ? null : [i, v])).filter(Boolean)).toEqual([
            [12, 1],
            [16, 0],
        ]);
        expect(t.sl[12]).toBe(96.2);
        expect(t.tp[12]! - 98.9).toBeCloseTo(2 * (98.9 - 96.2));
        expect(out.labels.map((l) => [l.bar, l.text])).toEqual([
            [7, 'Sweep'],
            [12, 'Retest'],
        ]);
        expect(out.boxes.map((b) => b.text ?? '')).toEqual(['SSL', 'IFVG', 'FVG', '', '']);

        const r = runBacktest(toBars(ROWS), t, { spec });
        expect(r.trades).toHaveLength(1);
        expect(r.trades[0]).toMatchObject({ side: 'long', entry: { price: 98.9 }, exit: { comment: 'tp' } });
    });

    it('puts the stop at the far edge of the gap when asked', () => {
        const out = runScript(source, toBars(ROWS), { pivot: 2, stop: 'FVG edge' });
        expect(out.target!.sl[12]).toBe(97.6);
        expect(out.target!.tp[12]! - 98.9).toBeCloseTo(2 * (98.9 - 97.6));
    });

    it('does not trade without the inverted gap', () => {
        const rows = ROWS.map((r) => [...r] as (typeof ROWS)[number]);
        rows[7]![1] = 97.9; // the bar after the drop no longer leaves a bearish gap
        const out = runScript(source, toBars(rows), { pivot: 2 });
        expect(out.target!.signal.every((v) => v == null)).toBe(true);
    });
});
