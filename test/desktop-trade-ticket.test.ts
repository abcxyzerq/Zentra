import { describe, it, expect } from 'vitest';
import { readTicket } from '../desktop/trade-panel';
import type { Mt5Snapshot, Mt5SymbolSpec } from '../src/data/providers/mt5';

const spec: Mt5SymbolSpec = {
    symbol: 'EURUSD', digits: 5, tickSize: 0.00001, tickValueLoss: 1, tickValueProfit: 1,
    volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, stopsLevel: 0, bid: 1.1, ask: 1.1002, currencyProfit: 'USD',
};
const snapshot = (tradeAllowed = true): Mt5Snapshot => ({
    account: { login: 1, server: 'Demo', currency: 'USD', mode: 'demo', balance: 10_000, equity: 10_000, margin: 0, freeMargin: 10_000, profit: 0, leverage: 100, tradeAllowed, tradeBlocked: tradeAllowed ? '' : 'Algo Trading is off in the terminal' },
    positions: [],
    orders: [],
    spec,
});
const values = (over: Partial<Parameters<typeof readTicket>[2]> = {}) => ({ price: 0, sl: 0, tp: 0, mode: 'lots' as const, size: 0.1, ...over });

describe('the order ticket', () => {
    it('prices a market buy at the ask and a market sell at the bid', () => {
        expect(readTicket('buy', 'market', values(), snapshot(), spec)).toMatchObject({ type: 'buy', entry: 1.1002, error: '' });
        expect(readTicket('sell', 'market', values(), snapshot(), spec)).toMatchObject({ type: 'sell', entry: 1.1, error: '' });
    });

    it('builds the pending type from side and kind, and checks the price against the market', () => {
        expect(readTicket('buy', 'limit', values({ price: 1.09 }), snapshot(), spec)).toMatchObject({ type: 'buy_limit', error: '' });
        expect(readTicket('buy', 'limit', values({ price: 1.11 }), snapshot(), spec).error).toMatch(/buy limit must be below/);
        expect(readTicket('sell', 'stop', values({ price: 1.11 }), snapshot(), spec).error).toMatch(/sell stop must be below/);
        expect(readTicket('sell', 'limit', values({ price: 0 }), snapshot(), spec).error).toBe('Enter the order price.');
    });

    it('keeps the stop loss and take profit on their own side of the entry', () => {
        expect(readTicket('buy', 'market', values({ sl: 1.11 }), snapshot(), spec).error).toMatch(/stop loss must be below/);
        expect(readTicket('sell', 'market', values({ tp: 1.11 }), snapshot(), spec).error).toMatch(/take profit must be below/);
        expect(readTicket('buy', 'market', values({ slOn: true }), snapshot(), spec).error).toBe('Enter the stop loss or switch it off.');
        expect(readTicket('buy', 'market', values({ sl: -1, slOn: true }), snapshot(), spec).error).toBe('Enter the stop loss or switch it off.');
        expect(readTicket('buy', 'market', values({ tpOn: true }), snapshot(), spec).error).toBe('Enter the take profit or switch it off.');
        expect(readTicket('buy', 'market', values({ sl: 1.09, tp: 1.11, slOn: true, tpOn: true }), snapshot(), spec).error).toBe('');
    });

    it('sizes by risk and refuses to send while trading is blocked', () => {
        const ok = readTicket('buy', 'market', values({ mode: 'risk-percent', size: 1, sl: 1.0952 }), snapshot(), spec);
        expect(ok.sizing?.lots).toBe(0.2); // 100 USD over 500 ticks of 1 USD
        expect(ok.error).toBe('');
        expect(readTicket('buy', 'market', values({ mode: 'risk-percent', size: 1 }), snapshot(), spec).error).toBe('Set a stop loss to size by risk.');
        expect(readTicket('buy', 'market', values(), snapshot(false), spec).error).toBe('Algo Trading is off in the terminal.');
        expect(readTicket('buy', 'market', values(), null, undefined).error).toBe('MetaTrader 5 is not connected.');
    });
});
