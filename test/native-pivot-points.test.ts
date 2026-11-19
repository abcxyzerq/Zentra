import { describe, it, expect } from 'vitest';
import type { OHLCV } from '../src/core/model/ohlcv';
import { classicSpecs } from '../src/core/native-indicators/classics';

const spec = classicSpecs.find((s) => s.type === 'pivot-points')!;
const defaults = Object.fromEntries(spec.inputs.map((i) => [i.key, i.defval]));

/** One regular session of 5-minute bars (14:30–21:00 UTC) on `day` (YYYY-MM-DD). */
function session(day: string, base: number): OHLCV[] {
    const open = Date.parse(`${day}T14:30:00Z`);
    return Array.from({ length: 78 }, (_, i) => {
        const close = base + 3 * Math.sin(i / 6);
        return { time: open + i * 300_000, open: close - 0.5, high: close + 1, low: close - 1, close };
    });
}

function traditionalPivot(bars: readonly OHLCV[]): number {
    const high = Math.max(...bars.map((b) => b.high));
    const low = Math.min(...bars.map((b) => b.low));
    return (high + low + bars[bars.length - 1]!.close) / 3;
}

describe('pivot points over a stock tape', () => {
    // Thursday, Friday, the weekend, Monday, a Tuesday holiday, Wednesday.
    const thu = session('2024-01-04', 100);
    const fri = session('2024-01-05', 110);
    const mon = session('2024-01-08', 120);
    const wed = session('2024-01-10', 130);
    const bars = [...thu, ...fri, ...mon, ...wed];
    const p = spec.compute(bars, defaults).plots.find((plot) => plot.key === 'p')!.values;
    const slice = (from: OHLCV[]): number[] => p.slice(bars.indexOf(from[0]!), bars.indexOf(from[0]!) + from.length);

    it('levels a Monday from the Friday before it', () => {
        const monday = slice(mon);
        expect(Number.isNaN(monday[0]!)).toBe(true); // each period's ladder starts a fresh segment
        for (const v of monday.slice(1)) expect(v).toBeCloseTo(traditionalPivot(fri), 9);
    });

    it('levels the day after a holiday from the last day that traded', () => {
        for (const v of slice(wed).slice(1)) expect(v).toBeCloseTo(traditionalPivot(mon), 9);
    });

    it('still levels consecutive days from the day before', () => {
        for (const v of slice(fri).slice(1)) expect(v).toBeCloseTo(traditionalPivot(thu), 9);
        expect(slice(thu).every((v) => Number.isNaN(v))).toBe(true); // nothing traded before the first day
    });
});
