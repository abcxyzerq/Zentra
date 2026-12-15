import { describe, expect, it } from 'vitest';
import { round } from '../desktop/replay/paper';

describe('paper account rounding', () => {
    it('matches decimal rounding exactly, halves and float noise included', () => {
        const values: number[] = [0, -0, 1.005, 1.255, 0.285, -0.025, 2.675, 1e14 + 0.125, 123456.785, -987.645, Number.NaN, Infinity];
        let seed = 7;
        const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
        for (let i = 0; i < 200_000; i += 1) {
            const k = Math.floor((rnd() - 0.5) * 2_000_000);
            values.push(k / 1000, (k + 0.5) / 100, k / 1000 + (rnd() - 0.5) * 1e-9, (rnd() - 0.5) * 10 ** Math.floor(rnd() * 12));
        }
        const off: string[] = [];
        for (const digits of [0, 2, 5]) {
            for (const v of values) if (!Object.is(round(v, digits), Number(v.toFixed(digits)))) off.push(`${v} to ${digits}`);
        }
        expect(off.slice(0, 10)).toEqual([]);
    });
});
