import { describe, expect, it } from 'vitest';
import { PaperAccount, serverDay, type PaperSpec } from '../desktop/replay/paper';
import type { OHLCV } from '../src/core/model/ohlcv';
import { createPaperFeed } from '../desktop/trading/trade-route';
import type { TradeFeed } from '../desktop/trading/trade-feed';

// EURUSD-like: a 0.00001 tick is worth 1 USD per lot, so 100 pips on 1 lot is 1000 USD.
const SPEC: PaperSpec = { symbol: 'EURUSD', digits: 5, tickSize: 0.00001, tickValueProfit: 1, tickValueLoss: 1, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, currencyProfit: 'USD', spread: 0.0001 };
const H = 3_600_000;
const T0 = Date.UTC(2026, 0, 6, 10); // a Tuesday
const bar = (i: number, open: number, high: number, low: number, close: number): OHLCV => ({ time: T0 + i * H, open, high, low, close, volume: 1 });

function account(balance = 10_000, prop = false): PaperAccount {
    const a = new PaperAccount({ balance, prop });
    a.setSpec(SPEC);
    a.bar('EURUSD', bar(0, 1.1, 1.1, 1.1, 1.1));
    return a;
}

describe('the replay demo account', () => {
    it('buys at the ask and closes at the take profit when a bar reaches it', () => {
        const a = account();
        const r = a.place({ symbol: 'EURUSD', type: 'buy', volume: 1, sl: 1.09, tp: 1.102 });
        expect(r.price).toBeCloseTo(1.1001, 6);
        a.bar('EURUSD', bar(1, 1.1, 1.103, 1.0995, 1.1025));
        expect(a.positions).toHaveLength(0);
        expect(a.history[0]).toMatchObject({ reason: 'tp', exit: 1.102, profit: 190 });
        expect(a.balance).toBe(10_190);
    });

    it('quotes the ask with the spread even when the price came before the symbol details', () => {
        const a = new PaperAccount({ balance: 1_000, prop: false });
        a.bar('EURUSD', bar(0, 1.1, 1.1, 1.1, 1.1));
        a.setSpec(SPEC);
        expect(a.quote('EURUSD')!.ask).toBeCloseTo(1.1001, 9);
    });

    it('takes the stop when one bar reaches both the stop and the target', () => {
        const a = account();
        a.place({ symbol: 'EURUSD', type: 'buy', volume: 1, sl: 1.099, tp: 1.101 });
        a.bar('EURUSD', bar(1, 1.1, 1.102, 1.098, 1.1));
        expect(a.history[0]!.reason).toBe('sl');
        expect(a.history[0]!.profit).toBe(-110);
    });

    it('exits an order filled inside a bar at its target, not at the open the bar had before it filled', () => {
        const a = account();
        a.place({ symbol: 'EURUSD', type: 'buy_limit', volume: 1, price: 1.09, tp: 1.095 });
        // Opens at 1.1, dips through the limit, then rallies past the target.
        a.bar('EURUSD', bar(1, 1.1, 1.11, 1.085, 1.1));
        expect(a.history[0]).toMatchObject({ reason: 'tp', entry: 1.09, exit: 1.095 });
        expect(a.history[0]!.profit).toBe(500);
    });

    it('fills a sell stop when the bid falls to it, and a short exits on the ask', () => {
        const a = account();
        a.place({ symbol: 'EURUSD', type: 'sell_stop', volume: 0.5, price: 1.099, tp: 1.098 });
        expect(a.orders).toHaveLength(1);
        a.bar('EURUSD', bar(1, 1.1, 1.1, 1.0989, 1.099));
        expect(a.positions).toHaveLength(1);
        // The ask must reach 1.098: a bid low of 1.0979 plus the 0.0001 spread does.
        a.bar('EURUSD', bar(2, 1.099, 1.099, 1.0979, 1.0985));
        expect(a.history[0]).toMatchObject({ reason: 'tp', profit: 50 });
    });

    it('a tick update only adds the prices traded since the last one', () => {
        const a = account();
        a.bar('EURUSD', bar(1, 1.1, 1.1, 1.095, 1.1)); // the bar already dipped to 1.095
        a.place({ symbol: 'EURUSD', type: 'buy', volume: 1, sl: 1.096 });
        a.bar('EURUSD', bar(1, 1.1, 1.1005, 1.095, 1.1003)); // same bar, a new tick up
        expect(a.positions).toHaveLength(1);
        a.bar('EURUSD', bar(1, 1.1, 1.1005, 1.0955, 1.0957)); // a tick down through the stop
        expect(a.history[0]!.reason).toBe('sl');
    });

    it('rejects stops on the wrong side, and orders beyond the free margin at 1:100', () => {
        const a = account(1_000);
        expect(() => a.place({ symbol: 'EURUSD', type: 'buy', volume: 0.01, sl: 1.2 })).toThrow(/below the entry/);
        // 1 lot of EURUSD at 1.1 is worth 110,000 USD: 1,100 USD of margin.
        expect(() => a.place({ symbol: 'EURUSD', type: 'buy', volume: 1 })).toThrow(/free margin/);
        expect(() => a.place({ symbol: 'EURUSD', type: 'buy', volume: 0.5 })).not.toThrow();
    });

    it('reports win rate, profit factor, expectancy and drawdown', () => {
        const a = account();
        const trade = (tp: number, sl: number, high: number, low: number, i: number) => {
            a.place({ symbol: 'EURUSD', type: 'buy', volume: 1, tp, sl });
            a.bar('EURUSD', bar(i, 1.1001, high, low, 1.1));
            a.bar('EURUSD', bar(i + 0.5, 1.1, 1.1, 1.1, 1.1));
        };
        trade(1.1021, 1.09, 1.1021, 1.1, 1); // +200
        trade(1.12, 1.0991, 1.1001, 1.0991, 2); // −100
        trade(1.1011, 1.09, 1.1011, 1.1, 3); // +100
        const s = a.stats();
        expect(s.trades).toBe(3);
        expect(s.winRate).toBeCloseTo(66.67, 1);
        expect(s.profitFactor).toBeCloseTo(3, 6);
        expect(s.expectancy).toBeCloseTo(66.67, 1);
        expect(s.maxDrawdown).toBeCloseTo(100, 6);
    });
});

describe('the prop firm rules', () => {
    it('closes the account when the equity, floating loss included, reaches the daily floor', () => {
        const a = account(10_000, true);
        a.place({ symbol: 'EURUSD', type: 'buy', volume: 2 });
        // 5% of 10,000 is 500 USD: 2 lots lose it in 25 pips, and this bar dips 30 below the entry.
        a.bar('EURUSD', bar(1, 1.1, 1.1, 1.0971, 1.0995));
        expect(a.tradeBlocked).toMatch(/daily loss/);
        expect(a.positions).toHaveLength(0);
        expect(() => a.place({ symbol: 'EURUSD', type: 'buy', volume: 0.01 })).toThrow(/closed/);
    });

    it('values a hedge at one price at a time: a wide bar costs it only the spreads', () => {
        const a = account(10_000, true);
        a.place({ symbol: 'EURUSD', type: 'sell', volume: 2 });
        a.place({ symbol: 'EURUSD', type: 'buy', volume: 2 });
        // Long and short lose at opposite ends of the bar, never at both at once: valued apart,
        // each would lose 4,000 USD of this 2% bar.
        a.bar('EURUSD', bar(1, 1.1, 1.12, 1.08, 1.1));
        expect(a.tradeBlocked).toBe('');
        expect(a.equity()).toBeCloseTo(10_000 - 40, 6); // each leg pays the spread once
    });

    it('raises the next day’s floor with the day’s profit, and keeps the overall floor fixed', () => {
        const a = account(10_000, true);
        a.place({ symbol: 'EURUSD', type: 'buy', volume: 1, tp: 1.1101 });
        a.bar('EURUSD', bar(1, 1.1, 1.111, 1.1, 1.11)); // +1,000
        expect(a.propStatus().dailyFloor).toBe(9_500);
        a.bar('EURUSD', bar(30, 1.11, 1.11, 1.11, 1.11)); // the next server day
        expect(a.propStatus().dailyFloor).toBeCloseTo(11_000 * 0.95, 6);
        expect(a.propStatus().overallFloor).toBe(9_000);
    });

    it('warns about a news bracket, a position held under a minute and an unusual lot', () => {
        const a = account(100_000, true);
        a.place({ symbol: 'EURUSD', type: 'buy_stop', volume: 0.1, price: 1.101 });
        a.place({ symbol: 'EURUSD', type: 'sell_stop', volume: 0.1, price: 1.099 });
        const p = a.place({ symbol: 'EURUSD', type: 'buy', volume: 0.1 });
        a.closePosition(p.order);
        for (let i = 0; i < 3; i++) a.closePosition(a.place({ symbol: 'EURUSD', type: 'buy', volume: 0.1 }).order);
        a.place({ symbol: 'EURUSD', type: 'buy', volume: 1 });
        const text = a.propStatus().warnings.map((w) => w.text).join('\n');
        expect(text).toMatch(/News bracketing/);
        expect(text).toMatch(/Tick scalping/);
        expect(text).toMatch(/Unusual lot size/);
        expect(text).toMatch(/Request spam/);
    });

    it('turns the day at 17:00 New York time', () => {
        expect(serverDay(Date.UTC(2026, 6, 1, 20, 59))).toBe('2026-07-01'); // 16:59 EDT
        expect(serverDay(Date.UTC(2026, 6, 1, 21, 0))).toBe('2026-07-02'); // 17:00 EDT
        expect(serverDay(Date.UTC(2026, 0, 6, 22, 0))).toBe('2026-01-07'); // 17:00 EST
    });
});

describe('the replay spread', () => {
    it('prices quotes and fills at the spread set for a symbol, and at the terminal’s once cleared', async () => {
        // Out of trading hours the terminal quotes NAS100 500 points wide.
        const live = { specOf: (symbol: string) => ({ symbol, digits: 2, tickSize: 0.01, tickValueLoss: 0.01, tickValueProfit: 0.01, volumeMin: 0.1, volumeMax: 100, volumeStep: 0.1, stopsLevel: 0, bid: 100, ask: 105, currencyProfit: 'USD' }) } as unknown as TradeFeed;
        let custom: number | undefined = 0.3;
        const a = new PaperAccount({ balance: 10_000, prop: false });
        const feed = createPaperFeed(a, live, (symbol) => (symbol === 'NAS100' ? custom : undefined));
        a.bar('NAS100', bar(0, 200, 200, 200, 200));
        expect(feed.specOf('NAS100')!.ask).toBeCloseTo(200.3, 9);
        expect((await feed.trading.placeOrder({ symbol: 'NAS100', type: 'buy', volume: 1 })).price).toBeCloseTo(200.3, 9);
        custom = undefined;
        expect(feed.specOf('NAS100')!.ask).toBeCloseTo(205, 9);
    });
});
