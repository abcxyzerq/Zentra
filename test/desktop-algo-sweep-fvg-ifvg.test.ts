import { describe, expect, it } from 'vitest';
import { runScript } from '../desktop/indicators/script/runtime';
import type { OHLCV } from '../src/plugin';
import source from '../desktop/docs/examples/sweep-fvg-ifvg-retest.js?raw';

// 2-bar swing low 97 at bar 2, swept at bar 7 (low 96.2, close 97.2), a bullish gap
// 97.6–98.2 forms at bar 10.
const BASE: Array<[number, number, number, number]> = [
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
];
const toBars = (rows: typeof BASE): OHLCV[] => rows.map(([open, high, low, close], i) => ({ time: i * 60_000, open, high, low, close, volume: 1 }));
const signals = (s: Array<number | null>) => s.map((v, i) => (v == null ? null : [i, v])).filter(Boolean);

describe('sweep, FVG / IFVG retest example strategy', () => {
    it('goes long on a retest of the gap with the stop at the sweep and a 1:2 target', () => {
        const rows = [...BASE, [99.3, 99.8, 99, 99.6], [99.6, 99.4, 98.1, 98.9], [98.9, 105, 98.6, 104.8]] as typeof BASE;
        const t = runScript(source, toBars(rows), { pivot: 2 }).target!;
        expect(signals(t.signal)).toEqual([
            [12, 1],
            [13, 0],
        ]);
        expect(t.sl[12]).toBe(96.2);
        expect(t.tp[12]).toBeCloseTo(98.9 + 2 * (98.9 - 96.2));
    });

    it('goes short on a retest of the gap once a close inverts it', () => {
        const rows = [...BASE, [99.3, 99.3, 97, 97.2], [97.2, 98, 97.1, 97.5]] as typeof BASE;
        const t = runScript(source, toBars(rows), { pivot: 2 }).target!;
        expect(signals(t.signal)).toEqual([[12, -1]]);
        expect(t.sl[12]).toBe(98.2);
        expect(t.tp[12]).toBeCloseTo(97.5 - 2 * (98.2 - 97.5));
    });
});
