import { describe, it, expect } from 'vitest';
import { Mt5Trading, lossPerLot, orderTypeFor, positionSize, type SizingInput } from '../src/data/providers/mt5/Mt5Trading';
import type { Mt5Provider } from '../src/data/providers/mt5/Mt5Provider';

// EURUSD on a USD account: one tick (0.00001) of one lot (100,000 EUR) is worth 1 USD.
const EURUSD = { tickSize: 0.00001, tickValueLoss: 1, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01 };
const size = (over: Partial<SizingInput>) =>
    positionSize({ mode: 'risk-percent', value: 1, balance: 10_000, entry: 1.1, stop: 1.095, spec: EURUSD, ...over });

describe('position sizing', () => {
    it('sizes by percent of balance: 1% of 10,000 over a 50-pip stop is 0.20 lots', () => {
        expect(lossPerLot(1.1, 1.095, EURUSD)).toBeCloseTo(500, 6);
        expect(size({})).toEqual({ lots: 0.2, risk: expect.closeTo(100, 6), lossPerLot: expect.closeTo(500, 6) });
    });

    it('sizes by a money amount and rounds down to the volume step', () => {
        const r = size({ mode: 'risk-money', value: 77 });
        expect(r.lots).toBe(0.15); // 0.154 rounds down, never up past the risk
        expect(r.risk).toBeCloseTo(75, 6);
    });

    it('reports the risk of a fixed volume, and works without a stop', () => {
        expect(size({ mode: 'lots', value: 0.5 })).toMatchObject({ lots: 0.5, risk: expect.closeTo(250, 6) });
        expect(size({ mode: 'lots', value: 0.5, stop: 0 })).toEqual({ lots: 0.5, risk: null, lossPerLot: null });
    });

    it('needs a stop to size by risk', () => {
        expect(size({ stop: 0 })).toMatchObject({ lots: 0, problem: 'no-stop' });
    });

    it('refuses a size under the minimum and cuts one over the maximum', () => {
        expect(size({ mode: 'risk-money', value: 2 })).toMatchObject({ lots: 0, problem: 'below-min' });
        expect(size({ value: 100_000 })).toMatchObject({ lots: 100, problem: 'above-max' });
    });

    it('uses the account-currency tick value, so a yen pair sizes in dollars', () => {
        // USDJPY at 150: one 0.001 tick of one lot (100,000 USD) is 100 JPY, about 0.6667 USD.
        const spec = { tickSize: 0.001, tickValueLoss: 100 / 150, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01 };
        const r = positionSize({ mode: 'risk-money', value: 100, balance: 0, entry: 150, stop: 149.5, spec });
        expect(r.lots).toBe(0.3); // 500 ticks × 0.6667 = 333.33 USD per lot
        expect(r.risk).toBeCloseTo(100, 0);
    });
});

describe('orderTypeFor', () => {
    const quote = { bid: 1.1, ask: 1.1002 };
    it('waits below the market to buy with a limit, above it with a stop', () => {
        expect(orderTypeFor('buy', null, quote)).toBe('buy');
        expect(orderTypeFor('buy', 1.09, quote)).toBe('buy_limit');
        expect(orderTypeFor('buy', 1.11, quote)).toBe('buy_stop');
    });
    it('waits above the market to sell with a limit, below it with a stop', () => {
        expect(orderTypeFor('sell', 1.11, quote)).toBe('sell_limit');
        expect(orderTypeFor('sell', 1.09, quote)).toBe('sell_stop');
        expect(orderTypeFor('sell', 1.1, quote)).toBe('sell');
    });
});

describe('Mt5Trading', () => {
    it('sends each request to the terminal as one bridge operation', async () => {
        const calls: Array<[string, Record<string, unknown>]> = [];
        const provider = { call: async (op: string, params: Record<string, unknown> = {}) => (calls.push([op, params]), { ok: op }) } as unknown as Mt5Provider;
        const trading = new Mt5Trading(provider);
        await trading.snapshot('EURUSD');
        await trading.snapshot();
        await trading.placeOrder({ symbol: 'EURUSD', type: 'buy_limit', volume: 0.1, price: 1.09, sl: 1.085 });
        await trading.closePosition(42);
        await trading.cancelOrder(43);
        await trading.modifyPosition(42, 1.095, 0);
        await trading.modifyOrder(43, 1.09, 1.085, 1.1);
        expect(calls).toEqual([
            ['snapshot', { symbol: 'EURUSD' }],
            ['snapshot', {}],
            ['order', { symbol: 'EURUSD', type: 'buy_limit', volume: 0.1, price: 1.09, sl: 1.085 }],
            ['close', { ticket: 42 }],
            ['cancel', { ticket: 43 }],
            ['modify', { ticket: 42, sl: 1.095, tp: 0 }],
            ['modify', { ticket: 43, price: 1.09, sl: 1.085, tp: 1.1 }],
        ]);
    });
});
