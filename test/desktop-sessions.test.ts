import { describe, expect, it } from 'vitest';
import { fromLocalInput, nextDay, nextSessionOpen, nextWeek, toLocalInput, zonedTime } from '../desktop/replay/sessions';

const utc = (y: number, m: number, d: number, h = 0, min = 0) => Date.UTC(y, m - 1, d, h, min);

describe('replay go-to times', () => {
    it('opens each session at its local hour, through daylight saving', () => {
        // Wed 2026-07-01 05:00 UTC. London opens 08:00 BST = 07:00 UTC, New York 08:00 EDT = 12:00 UTC.
        const at = utc(2026, 7, 1, 5);
        expect(nextSessionOpen(at, 'london')).toBe(utc(2026, 7, 1, 7));
        expect(nextSessionOpen(at, 'newyork')).toBe(utc(2026, 7, 1, 12));
        // Tokyo opened at 00:00 UTC already: the next is Thursday's.
        expect(nextSessionOpen(at, 'asia')).toBe(utc(2026, 7, 2, 0));
        // In winter London opens at 08:00 UTC and New York at 13:00 UTC.
        expect(nextSessionOpen(utc(2026, 1, 7, 5), 'london')).toBe(utc(2026, 1, 7, 8));
        expect(nextSessionOpen(utc(2026, 1, 7, 5), 'newyork')).toBe(utc(2026, 1, 7, 13));
    });

    it('takes whichever session opens first, and skips the weekend', () => {
        expect(nextSessionOpen(utc(2026, 7, 1, 5))).toBe(utc(2026, 7, 1, 7));
        // Friday 2026-07-03 after New York opened: the next is Tokyo on Monday 00:00 UTC.
        expect(nextSessionOpen(utc(2026, 7, 3, 14))).toBe(utc(2026, 7, 6, 0));
    });

    it('goes to the next weekday and the next Monday at midnight in the chart’s zone', () => {
        expect(nextDay(utc(2026, 7, 1, 15), 'UTC')).toBe(utc(2026, 7, 2));
        expect(nextDay(utc(2026, 7, 3, 15), 'UTC')).toBe(utc(2026, 7, 6));
        expect(nextDay(utc(2026, 7, 1, 15), 'America/New_York')).toBe(utc(2026, 7, 2, 4));
        expect(nextWeek(utc(2026, 7, 1, 15), 'UTC')).toBe(utc(2026, 7, 6));
        expect(nextWeek(utc(2026, 7, 6, 0), 'UTC')).toBe(utc(2026, 7, 13));
    });

    it('reads and writes a date-time field in the chart’s zone', () => {
        const t = zonedTime(2026, 3, 9, 9, 30, 'America/New_York'); // EDT began on 8 March
        expect(t).toBe(utc(2026, 3, 9, 13, 30));
        expect(toLocalInput(t, 'America/New_York')).toBe('2026-03-09T09:30');
        expect(fromLocalInput('2026-03-09T09:30', 'America/New_York')).toBe(t);
        expect(fromLocalInput('nope', 'UTC')).toBeNull();
    });
});
