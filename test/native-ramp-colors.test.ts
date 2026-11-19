import { describe, it, expect } from 'vitest';
import { gradient, rampColors } from '../src/core/native-indicators/classics/shared';

const levels = { low: 30, mid: 50, high: 70 };
const ink = { low: '#089981', mid: '#787b86', high: '#f23645' };

/** The exact blend the ramp approximates. */
const exact = (x: number): string => (x <= levels.mid ? gradient(x, levels.low, levels.mid, ink.low, ink.mid) : gradient(x, levels.mid, levels.high, ink.mid, ink.high));

const channels = (hex: string): number[] => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

describe('bounded-oscillator ramp inks', () => {
    it('stay within one channel level of the exact blend', () => {
        const values = Array.from({ length: 4001 }, (_, i) => i / 40); // 0 → 100 in fine steps
        const ramp = rampColors(values, levels, ink);
        values.forEach((x, i) => {
            const got = channels(ramp[i]!);
            const want = channels(exact(x));
            for (let c = 0; c < 3; c++) expect(Math.abs(got[c]! - want[c]!), `value ${x}`).toBeLessThanOrEqual(1);
        });
    });

    it('hit the inks exactly at and beyond the thresholds and at the midpoint', () => {
        expect(rampColors([0, 30, 50, 70, 100], levels, ink)).toEqual([ink.low, ink.low, ink.mid, ink.high, ink.high]);
    });

    it('leave warm-up bars without ink', () => {
        expect(rampColors([Number.NaN, 40], levels, ink)[0]).toBeNull();
    });
});
