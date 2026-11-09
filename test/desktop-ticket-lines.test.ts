// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { describeTicket, estimate, nextKind, ticket, type TicketBridge, type TicketView } from '../desktop/ticket';
import { defaultExit, kindFor, toggleKind } from '../desktop/ticket-lines';
import { exitWorth, type TradeLevel } from '../desktop/trading';
import type { Mt5SymbolSpec } from '../src/data/providers/mt5';

const view = (over: Partial<TicketView> = {}): TicketView => ({
    open: true, symbol: 'XAUUSD', side: 'buy', kind: 'limit', entry: 4100, sl: 0, tp: 0, lots: 1, digits: 2,
    tickSize: 0.01, tickValueProfit: 0.01, tickValueLoss: 0.01, bid: 4116.07, ask: 4116.37, armed: false, busy: false,
    ...over,
});

describe('the ticket lines', () => {
    it('estimates a distance in the account currency: ticks × tick value × lots', () => {
        // XAUUSD, 1 lot: a 0.01 tick is worth 0.01 USD, so a 40.29 move is 4,029 ticks = 40.29 USD
        expect(estimate(40.29, 1, 0.01, 0.01)).toBeCloseTo(40.29, 6);
        expect(estimate(-40.29, 2, 0.01, 0.01)).toBeCloseTo(80.58, 6); // unsigned, scaled by lots
        expect(estimate(10, 0, 0.01, 0.01)).toBe(0); // not sizeable yet
        expect(estimate(10, 1, 0, 0.01)).toBe(0);
    });

    it('a take profit tag reads as a profit and a stop loss tag as a loss, never as a price', () => {
        const text = describeTicket(view({ tp: 4140.29, sl: 4090 }));
        expect(text.profit).toBe('+40.29');
        expect(text.loss).toBe('−10.00');
        expect(describeTicket(view()).profit).toBeNull(); // unset: the ghost chip shows instead
        expect(describeTicket(view({ lots: 0 })).lots).toBe('—');
        expect(describeTicket(view({ kind: 'stop' })).type).toBe('Stop');
    });

    it('a pending order on the chart shows the same estimates (exitWorth)', () => {
        const spec = { symbol: 'XAUUSD', tickSize: 0.01, tickValueProfit: 0.01, tickValueLoss: 0.02 } as Mt5SymbolSpec;
        const level = (role: 'tp' | 'sl', price: number): TradeLevel => ({ key: `1:${role}`, ticket: 1, role, kind: 'order', side: 'buy', type: 'buy_limit', price, digits: 2, volume: 0.5, entry: 4100, sl: 4090, tp: 4140 });
        expect(exitWorth(level('tp', 4140), 4100, spec, 'xauusd')).toBe('+20.00');
        expect(exitWorth(level('sl', 4090), 4100, spec, 'XAUUSD')).toBe('−10.00');
        expect(exitWorth(level('tp', 4140), 4100, spec, 'EURUSD')).toBeNull(); // another symbol's spec
        expect(exitWorth(level('tp', 4140), 4100, undefined, 'XAUUSD')).toBeNull();
    });

    it('a dragged entry picks limit or stop from the side of the market it lands on', () => {
        expect(kindFor('buy', 4100, 4116.07, 4116.37)).toBe('limit');
        expect(kindFor('buy', 4130, 4116.07, 4116.37)).toBe('stop');
        expect(kindFor('sell', 4130, 4116.07, 4116.37)).toBe('limit');
        expect(kindFor('sell', 4100, 4116.07, 4116.37)).toBe('stop');
    });

    it('the type tag swaps Limit and Stop and mirrors the price across the market; a market order starts at the market', () => {
        expect(nextKind('limit')).toBe('stop');
        expect(nextKind('stop')).toBe('limit');
        expect(toggleKind(view({ kind: 'limit', entry: 4100 }))).toEqual({ kind: 'stop', price: 4132.74 }); // 2 × ask − entry
        expect(toggleKind(view({ kind: 'market', entry: 4116.37 }))).toEqual({ kind: 'limit', price: 4116.37 });
    });

    it('a click on a TP or SL chip drops it clear of the entry, on the right side for the direction', () => {
        const buy = view({ entry: 4100 });
        expect(defaultExit(buy, 'tp')).toBeGreaterThan(4100);
        expect(defaultExit(buy, 'sl')).toBeLessThan(4100);
        const sell = view({ side: 'sell', entry: 4100 });
        expect(defaultExit(sell, 'tp')).toBeLessThan(4100);
        expect(defaultExit(sell, 'sl')).toBeGreaterThan(4100);
    });

    it('the lines follow the panel: attaching a bridge tells them, and the bridge goes away with the panel', () => {
        let changes = 0;
        const off = ticket.on(() => { changes += 1; });
        const bridge: TicketBridge = { view: () => view(), edit: () => {}, place: () => {}, close: () => {} };
        const detach = ticket.attach(bridge);
        expect(ticket.current()).toBe(bridge);
        detach();
        expect(ticket.current()).toBeNull();
        expect(changes).toBe(2);
        off();
    });
});
