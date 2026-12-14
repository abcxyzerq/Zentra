import { describe, expect, it } from 'vitest';
import { buildActivity } from '../desktop/journal/activity';
import type { JournalTrade } from '../desktop/journal/model';

const tradeOn = (isoDate: string, net = 100, idx = 0): JournalTrade => {
    const t = new Date(`${isoDate}T12:00:00`).getTime() + idx * 60_000;
    return {
        key: `acc#${isoDate}-${idx}`,
        account: 'acc',
        position: idx + 1,
        symbol: 'EURUSD',
        direction: 'long',
        volume: 0.1,
        openedAt: t - 3_600_000,
        closedAt: t,
        entry: 1.1,
        exit: 1.101,
        sl: null,
        tp: null,
        net,
        r: null,
        note: {},
        deals: [],
    };
};

describe('buildActivity', () => {
    const END = new Date('2026-12-14T15:00:00').getTime(); // Monday

    it('aligns columns Monday-first and ends cleanly on the end day', () => {
        const m = buildActivity([], { end: END, weeks: 53 });
        expect(m.weeks).toBe(53);
        expect(m.activeDays).toBe(0);
        expect(m.streak).toBe(0);
        expect(m.bestStreak).toBe(0);
        // 52 full weeks (364 days) + Monday of week 53 = 365 cells.
        expect(m.cells).toHaveLength(365);
        expect(m.cells[0]!.row).toBe(0);
        expect(m.cells[0]!.col).toBe(0);
        const last = m.cells[m.cells.length - 1]!;
        expect(last.day).toBe('2026-12-14');
        expect(last.col).toBe(52);
        expect(last.row).toBe(0);
        expect(m.months.length).toBeGreaterThanOrEqual(12);
    });

    it('counts active days, current streak, best streak, and scales intensity levels', () => {
        const trades: JournalTrade[] = [
            // 4-day streak in October (with 1, 2, 4, 8 trades to exercise levels 1..4)
            tradeOn('2026-10-12', 50, 0),
            tradeOn('2026-10-13', 50, 0),
            tradeOn('2026-10-13', 50, 1),
            ...Array.from({ length: 4 }, (_, i) => tradeOn('2026-10-14', 25, i)),
            ...Array.from({ length: 8 }, (_, i) => tradeOn('2026-10-15', 10, i)),
            // 2-day current streak ending on END (2026-12-13 Sun + 2026-12-14 Mon)
            tradeOn('2026-12-13', -20, 0),
            tradeOn('2026-12-14', 80, 0),
            // Trade older than the window is excluded
            tradeOn('2024-01-05', 100, 0),
        ];

        const m = buildActivity(trades, { end: END, weeks: 53 });
        expect(m.activeDays).toBe(6);
        expect(m.bestStreak).toBe(4);
        expect(m.streak).toBe(2);

        const byDay = new Map(m.cells.map((c) => [c.day, c]));
        expect(byDay.get('2026-10-11')?.level).toBe(0);
        expect(byDay.get('2026-10-12')?.level).toBe(1);
        expect(byDay.get('2026-10-13')?.level).toBe(1);
        expect(byDay.get('2026-10-14')?.level).toBe(2);
        expect(byDay.get('2026-10-15')?.level).toBe(4);
        expect(byDay.get('2026-10-15')?.trades).toBe(8);
        expect(byDay.get('2026-12-14')?.net).toBe(80);
    });

    it('reports streak 0 when the end day has no trades', () => {
        const trades = [tradeOn('2026-12-11'), tradeOn('2026-12-12'), tradeOn('2026-12-13')];
        const m = buildActivity(trades, { end: END, weeks: 53 });
        expect(m.activeDays).toBe(3);
        expect(m.bestStreak).toBe(3);
        expect(m.streak).toBe(0);
    });
});
