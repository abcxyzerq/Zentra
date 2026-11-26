import { describe, it, expect } from 'vitest';
import { moveLevel, tradeLevels } from '../desktop/trading/trade-lines';
import type { Mt5Snapshot } from '../src/data/providers/mt5';

const snapshot = {
    account: {} as Mt5Snapshot['account'],
    positions: [{ ticket: 1, symbol: 'BTCUSD', digits: 2, side: 'buy', volume: 0.01, price: 75000, current: 75100, sl: 74500, tp: 0, profit: 1, swap: 0, time: 0, magic: 0, comment: '' }],
    orders: [
        { ticket: 2, symbol: 'BTCUSD', digits: 2, type: 'sell_limit', volume: 0.1, price: 76000, sl: 76500, tp: 75000, time: 0, magic: 0, comment: '' },
        { ticket: 3, symbol: 'EURUSD', digits: 5, type: 'buy_stop', volume: 1, price: 1.12, sl: 0, tp: 0, time: 0, magic: 0, comment: '' },
    ],
} satisfies Mt5Snapshot;

describe('trade levels', () => {
    it("lists the chart symbol's entries, stops and targets", () => {
        const keys = tradeLevels(snapshot, 'btcusd').map((l) => `${l.key}@${l.price}`);
        expect(keys).toEqual(['1:entry@75000', '1:sl@74500', '2:entry@76000', '2:sl@76500', '2:tp@75000']);
        expect(tradeLevels(snapshot, 'BTCUSD')[2]).toMatchObject({ kind: 'order', side: 'sell', type: 'sell_limit' });
    });

    it('shows an in-flight change until the terminal confirms it', () => {
        const levels = tradeLevels(snapshot, 'BTCUSD', new Map([[2, { price: 76200, sl: 76700, tp: 75200 }]]));
        expect(levels.filter((l) => l.ticket === 2).map((l) => l.price)).toEqual([76200, 76700, 75200]);
    });

    it('moves a stop or target alone, and removes one at 0', () => {
        const [entry, sl] = tradeLevels(snapshot, 'BTCUSD');
        expect(moveLevel(sl!, 'sl', 74800)).toEqual({ ticket: 1, kind: 'position', price: 75000, sl: 74800, tp: 0 });
        expect(moveLevel(entry!, 'tp', 76000)).toEqual({ ticket: 1, kind: 'position', price: 75000, sl: 74500, tp: 76000 });
        expect(moveLevel(sl!, 'sl', 0).sl).toBe(0);
    });

    it("moves a pending order's price and leaves its stop and target in place", () => {
        const order = tradeLevels(snapshot, 'BTCUSD').find((l) => l.key === '2:entry')!;
        expect(moveLevel(order, 'entry', 76100.5)).toEqual({ ticket: 2, kind: 'order', price: 76100.5, sl: 76500, tp: 75000 });
    });

    it("never moves an open position's entry", () => {
        const position = tradeLevels(snapshot, 'BTCUSD')[0]!;
        expect(moveLevel(position, 'entry', 70000)).toEqual({ ticket: 1, kind: 'position', price: 75000, sl: 74500, tp: 0 });
    });
});
