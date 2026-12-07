// @vitest-environment jsdom
// Trading on the chart: the break-even price, fill notifications, closed trades from the account's
// deals, and the session volume profile.
import { describe, it, expect } from 'vitest';
import type { NativeIndicatorContext, OHLCV } from '../src/plugin';
import type { Mt5Snapshot } from '../src/data/providers/mt5';
import { breakevenPrice } from '../desktop/trading/trade-lines';
import { fillNotices } from '../desktop/trading/trade-notify';
import { closedTrades, fillLabel, type Deal } from '../desktop/trading/closed-trades';
import { VolumeProfileIndicator, profilePeriods, profileSettings, type ProfileLayerData } from '../desktop/indicators/volume-profile';

describe('break-even', () => {
    it('moves the stop 0.1R past the entry in the trade’s favor, on a whole tick', () => {
        expect(breakevenPrice('buy', 1.1, 1.099, 0.00001, 5)).toBe(1.1001);
        expect(breakevenPrice('sell', 25997, 26017, 0.25, 2)).toBe(25995);
        // 0.1R is 1.1 points here: 4.4 ticks, rounded to 4.
        expect(breakevenPrice('sell', 25997, 26008, 0.25, 2)).toBe(25996);
    });

    it('moves the stop to the entry without a stop on the losing side', () => {
        expect(breakevenPrice('buy', 1.1, 0, 0.00001, 5)).toBe(1.1);
        expect(breakevenPrice('buy', 1.1, 1.101, 0.00001, 5)).toBe(1.1);
    });

});

const account = { login: 1, server: 'Demo', currency: 'USD' } as Mt5Snapshot['account'];
const position = (o: Partial<Mt5Snapshot['positions'][number]> = {}): Mt5Snapshot['positions'][number] => ({
    ticket: 7,
    symbol: 'EURUSD',
    digits: 5,
    side: 'buy',
    volume: 1,
    price: 1.1,
    current: 1.1,
    sl: 0,
    tp: 0,
    profit: 0,
    swap: 0,
    time: 0,
    magic: 0,
    comment: '',
    ...o,
});
const snap = (positions: Mt5Snapshot['positions'], a = account): Mt5Snapshot => ({ account: a, positions, orders: [] });

describe('fill notifications', () => {
    it('reports a new position as filled', () => {
        expect(fillNotices(snap([]), snap([position()]))).toEqual([{ title: 'Order filled', body: 'EURUSD buy 1 at 1.10000' }]);
    });

    it('names a stop or target hit by where the price stood, and a part close with its share of the result', () => {
        const atStop = position({ sl: 1.099, current: 1.09901, profit: -99 });
        expect(fillNotices(snap([atStop]), snap([]))[0]!.title).toBe('Stop loss hit');
        const atTarget = position({ tp: 1.102, current: 1.102, profit: 200 });
        expect(fillNotices(snap([atTarget]), snap([]))[0]!.title).toBe('Take profit hit');
        const part = fillNotices(snap([position({ current: 1.101, profit: 100 })]), snap([position({ volume: 0.5 })]));
        expect(part).toHaveLength(1);
        expect(part[0]!.title).toBe('Position partly closed');
        expect(part[0]!.body).toContain('EURUSD buy 0.5 at 1.10100: +50');
    });

    it('stays quiet across a login to another account or a dropped snapshot', () => {
        expect(fillNotices(snap([position()]), snap([], { ...account, login: 2 }))).toEqual([]);
        expect(fillNotices(null, snap([position()]))).toEqual([]);
    });
});

const deal = (o: Partial<Deal>): Deal => ({ position: 1, time: 0, type: 'buy', entry: 'in', symbol: 'NAS100', volume: 2, price: 0, profit: 0, swap: 0, commission: 0, fee: 0, ...o });

describe('closed trades', () => {
    it("links each position's entry to every exit with the exit's net result, for the chart's symbol only", () => {
        const deals = [
            deal({ time: 1, price: 25997 }),
            deal({ time: 2, type: 'sell', entry: 'out', volume: 1, price: 25990, profit: -7, commission: -1 }),
            deal({ time: 3, type: 'sell', entry: 'out', volume: 1, price: 26010, profit: 13 }),
            deal({ position: 2, time: 4, symbol: 'EURUSD', price: 1.1 }),
            deal({ position: 0, time: 5, type: 'balance', entry: 'in' }),
        ];
        const { fills, links } = closedTrades(deals, 'nas100');
        expect(fills.map((f) => `${f.side}${f.volume}@${f.price}`)).toEqual(['buy2@25997', 'sell1@25990', 'sell1@26010']);
        expect(links.map((l) => [l.from.time, l.to.time, l.profit])).toEqual([
            [1, 2, -8],
            [1, 3, 13],
        ]);
    });

    it('labels a fill with its signed lots and price', () => {
        expect(fillLabel({ time: 0, price: 25997, side: 'buy', volume: 2 }, 2)).toBe('+2 @ 25,997.00');
        expect(fillLabel({ time: 0, price: 25983.5, side: 'sell', volume: 2 }, 2)).toBe('-2 @ 25,983.50');
    });
});

/** A Wednesday in January: New York is UTC-5, so 18:00 there is 23:00 UTC. */
const ny = (day: number, h: number, m = 0) => Date.UTC(2026, 0, day, h + 5, m);
const H = 3_600_000;

function hourly(from: number, to: number, price = (i: number) => 100 + (i % 5)): OHLCV[] {
    const out: OHLCV[] = [];
    for (let t = from, i = 0; t < to; t += H, i++) out.push({ time: t, open: price(i), high: price(i) + 1, low: price(i) - 1, close: price(i) + 0.5, volume: 10 });
    return out;
}

describe('session volume profile', () => {
    it('splits days at 18:00 New York time and keeps only the last few', () => {
        const bars = hourly(ny(12, 12), ny(15, 12));
        const s = profileSettings({ period: 'Day', max_periods: 2 }, '60');
        const periods = profilePeriods(bars, s);
        expect(periods).toHaveLength(2);
        expect(periods.map((p) => p.start)).toEqual([ny(13, 18), ny(14, 18)]);
        expect(periods[1]!.end).toBe(ny(15, 18));
        expect(bars[periods[0]!.i0]!.time).toBe(ny(13, 18));
        expect(bars[periods[0]!.i1]!.time).toBe(ny(14, 17));
    });

    it('gives each session its own profile and skips the hour between New York and Asia', () => {
        const bars = hourly(ny(13, 18), ny(14, 18));
        const periods = profilePeriods(bars, profileSettings({ period: 'Session', max_periods: 10 }, '60'));
        expect(periods.map((p) => [p.start, p.i1 - p.i0 + 1])).toEqual([
            [ny(13, 18), 9],
            [ny(14, 3), 5],
            [ny(14, 8), 9],
        ]);
    });

    it('starts a week on Sunday at 18:00 and draws nothing over its timeframe limit', () => {
        const bars = hourly(ny(16, 12), ny(19, 12));
        expect(profilePeriods(bars, profileSettings({ period: 'Week' }, '60')).map((p) => p.start)).toEqual([ny(11, 18), ny(18, 18)]);
        expect(profilePeriods(bars, profileSettings({}, '240'))).toEqual([]);
    });

    it("hands the layer each period's profile with its point of control, and rebuilds only the forming one on a tick", () => {
        const bars = hourly(ny(13, 18), ny(15, 6), (i) => (i < 24 ? 100 : 200));
        const pushed: Array<ProfileLayerData | null> = [];
        const ctx = { timeframe: '60', symbol: 'X', live: true, bars: () => bars, emit: () => {}, pushData: (d: ProfileLayerData | null) => pushed.push(d) } as unknown as NativeIndicatorContext;
        const ind = new VolumeProfileIndicator();
        ind.start(ctx, { period: 'Day' });
        const first = pushed[pushed.length - 1]!;
        expect(first.profiles).toHaveLength(2);
        expect(first.profiles[0]!.profile.min).toBe(99);
        expect(first.profiles[1]!.profile.min).toBe(199);
        bars[bars.length - 1] = { ...bars[bars.length - 1]!, high: 250 };
        ind.onBars();
        const next = pushed[pushed.length - 1]!;
        expect(next.profiles[0]!.profile).toBe(first.profiles[0]!.profile);
        expect(next.profiles[1]!.profile.rowH * next.profiles[1]!.profile.rows.length).toBeCloseTo(51, 6);
        ind.stop();
        expect(pushed[pushed.length - 1]).toBeNull();
    });
});
