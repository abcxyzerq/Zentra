import { describe, it, expect } from 'vitest';
import { timeframeToMs } from '../src/data/timeframe';

describe('timeframeToMs', () => {
    it('reads minutes, aliases and named periods', () => {
        expect(timeframeToMs('15')).toBe(15 * 60_000);
        expect(timeframeToMs('4h')).toBe(4 * 3_600_000);
        expect(timeframeToMs('D')).toBe(86_400_000);
    });

    it('falls back to one hour for a zero length instead of returning 0', () => {
        expect(timeframeToMs('0')).toBe(3_600_000);
        expect(timeframeToMs('0m')).toBe(3_600_000);
    });
});
