import { describe, it, expect } from 'vitest';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';

const HOUR = 3_600_000;

describe('a series of one bar spaces time by the timeframe', () => {
    it('maps other times beside the bar instead of onto it', () => {
        const c = new CoordinateSystem();
        c.setBars([10 * HOUR], HOUR);
        expect(c.barInterval).toBe(HOUR);
        expect(c.timeToLogical(0)).toBe(-10);
        expect(c.logicalToTime(2)).toBe(12 * HOUR);
    });

    it('measures the cadence once a second bar arrives', () => {
        const c = new CoordinateSystem();
        c.setBars([0], HOUR);
        c.appendBar(2 * HOUR); // the bars say two hours, whatever the fallback
        expect(c.barInterval).toBe(2 * HOUR);
    });

    it('keeps a measured cadence over the fallback', () => {
        const c = new CoordinateSystem();
        c.setBars([0, 2 * HOUR, 4 * HOUR], HOUR);
        expect(c.barInterval).toBe(2 * HOUR);
    });
});
