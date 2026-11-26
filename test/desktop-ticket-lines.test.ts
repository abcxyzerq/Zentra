// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { describeTicket, entryEdit, estimate, kindFor, mirrorExit, pendingSeed, ticket, type TicketBridge, type TicketView } from '../desktop/trading/ticket';
import { defaultExit } from '../desktop/trading/ticket-lines';
import { exitWorth, type TradeLevel } from '../desktop/trading/trade-lines';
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

    it('a tag reads the side of break-even its price is on: a stop loss in profit is a gain, a take profit in loss a loss', () => {
        const spec = { symbol: 'XAUUSD', tickSize: 0.01, tickValueProfit: 0.01, tickValueLoss: 0.02 } as Mt5SymbolSpec;
        const level = (side: 'buy' | 'sell', role: 'tp' | 'sl', price: number): TradeLevel => ({ key: `1:${role}`, ticket: 1, role, kind: 'position', side, type: side, price, digits: 2, volume: 0.5, entry: 4100, sl: 0, tp: 0 });
        expect(exitWorth(level('buy', 'sl', 4105), 4100, spec, 'XAUUSD')).toBe('+2.50'); // past break-even: locked-in profit
        expect(exitWorth(level('buy', 'tp', 4095), 4100, spec, 'XAUUSD')).toBe('−5.00'); // a target under the entry loses, at the loss tick value
        expect(exitWorth(level('sell', 'sl', 4095), 4100, spec, 'XAUUSD')).toBe('+2.50');
        expect(exitWorth(level('sell', 'tp', 4105), 4100, spec, 'XAUUSD')).toBe('−5.00');
        const text = describeTicket(view({ side: 'sell', entry: 4100, sl: 4090, tp: 4110 }));
        expect(text.loss).toBe('+10.00');
        expect(text.profit).toBe('−10.00');
    });

    it('a dragged entry picks limit or stop from the side of the market it lands on', () => {
        expect(kindFor('buy', 4100, 4116.07, 4116.37)).toBe('limit');
        expect(kindFor('buy', 4130, 4116.07, 4116.37)).toBe('stop');
        expect(kindFor('sell', 4130, 4116.07, 4116.37)).toBe('limit');
        expect(kindFor('sell', 4100, 4116.07, 4116.37)).toBe('stop');
    });

    it('the type tag swaps Limit and Stop and mirrors the price across the market; a market order starts at the market', () => {
        expect(pendingSeed('buy', 4116.07, 4116.37, 2, 0.01)).toBe(4112.25); // a buy limit, under the ask
        expect(pendingSeed('sell', 4116.07, 4116.37, 2, 0.01)).toBe(4120.19); // a sell limit, over the bid
    });

    it('a click on a TP or SL chip drops it clear of the entry, on the right side for the direction', () => {
        const buy = view({ entry: 4100 });
        expect(defaultExit(buy, 'tp')).toBeGreaterThan(4100);
        expect(defaultExit(buy, 'sl')).toBeLessThan(4100);
        const sell = view({ side: 'sell', entry: 4100 });
        expect(defaultExit(sell, 'tp')).toBeLessThan(4100);
        expect(defaultExit(sell, 'sl')).toBeGreaterThan(4100);
    });

    it('a new exit measures from the other one: a target at twice the stop, a stop at half the target', () => {
        expect(defaultExit(view({ entry: 4100, sl: 4090 }), 'tp')).toBe(4120);
        expect(defaultExit(view({ entry: 4100, tp: 4140 }), 'sl')).toBe(4080);
        expect(defaultExit(view({ side: 'sell', entry: 4100, sl: 4110 }), 'tp')).toBe(4080);
        // Alone, it follows the chart's zoom: 12% of a 200-wide visible range.
        expect(defaultExit(view({ entry: 4100 }), 'tp', { min: 4000, max: 4200 })).toBe(4124);
        expect(defaultExit(view({ entry: 4100 }), 'sl', { min: 4000, max: 4200 })).toBe(4076);
        // A target that would land off the chart is pulled just inside its edge, still above the entry.
        expect(defaultExit(view({ entry: 4150, sl: 4100 }), 'tp', { min: 4000, max: 4200 })).toBe(4188); // 2R = 4250, off screen
        expect(defaultExit(view({ entry: 4199.9, sl: 4150 }), 'tp', { min: 4000, max: 4200 })).toBeCloseTo(4299.7, 6); // no room on screen: 2R stands
    });

    it('a dragged entry waits at its price, and becomes a market order when let go on the market', () => {
        expect(entryEdit('buy', 4100, 4116.07, 4116.37, false)).toEqual({ price: 4100, kind: 'limit' });
        expect(entryEdit('buy', 4130, 4116.07, 4116.37, false)).toEqual({ price: 4130, kind: 'stop' });
        expect(entryEdit('buy', 4116.5, 4116.07, 4116.37, true)).toEqual({ kind: 'market' });
    });

    it('changing direction carries each exit across the entry at its distance', () => {
        // A buy at 4100 with a stop at 4090 and a target at 4120 becomes a sell with the stop at 4110 and the target at 4080.
        expect(mirrorExit(4090, 4100, 4100, 2)).toBe(4110);
        expect(mirrorExit(4120, 4100, 4100, 2)).toBe(4080);
        // A market order enters at the other quote: the distances hold from there.
        expect(mirrorExit(4106.37, 4116.37, 4116.07, 2)).toBe(4126.07);
    });

    it('the lines follow the panel: attaching a bridge tells them, and the bridge goes away with the panel', () => {
        let changes = 0;
        const off = ticket.on(() => { changes += 1; });
        const bridge: TicketBridge = { view: () => view(), edit: () => {}, place: () => {}, close: () => {}, start: () => {}, sizing: () => ({ mode: 'lots', value: 0.1, unit: 'lots' }), setSize: () => {} };
        const detach = ticket.attach(bridge);
        expect(ticket.current()).toBe(bridge);
        detach();
        expect(ticket.current()).toBeNull();
        expect(changes).toBe(2);
        off();
    });

    it("each tab's chart edits and sends the ticket of the panel in its own tab", () => {
        const tab = (): { panel: HTMLElement; canvas: HTMLCanvasElement } => {
            const root = document.createElement('div');
            root.className = 'vela-workspace';
            const panel = document.createElement('div');
            const canvas = document.createElement('canvas');
            root.append(panel, canvas);
            document.body.append(root);
            return { panel, canvas };
        };
        const first = tab();
        const second = tab();
        const bridge = (): TicketBridge => ({ view: () => view(), edit: () => {}, place: () => {}, close: () => {}, start: () => {}, sizing: () => ({ mode: 'lots', value: 0.1, unit: 'lots' }), setSize: () => {} });
        const one = bridge();
        const two = bridge();
        const detachOne = ticket.attach(one, first.panel);
        const detachTwo = ticket.attach(two, second.panel);
        expect(ticket.current(first.canvas)).toBe(one);
        expect(ticket.current(second.canvas)).toBe(two);
        detachTwo();
        expect(ticket.current(first.canvas)).toBe(one);
        expect(ticket.current(second.canvas)).toBeNull();
        detachOne();
    });
});

describe('a ticket sized by risk on the chart', () => {
    it('keeps its Buy from sending until a stop loss sizes it', async () => {
        const { registerTicketLines } = await import('../desktop/trading/ticket-lines');
        const { rendererLayers } = await import('../src/renderers/native/layers');
        registerTicketLines(() => ({ market: { symbol: 'mt5:XAUUSD' }, data: { resolve: () => ({ ticker: 'XAUUSD' }) } }) as never);
        const layer = rendererLayers().find((l) => l.id === 'desktop.ticket-lines')!.create();
        let lots = 0;
        const edits: unknown[] = [];
        const bridge: TicketBridge = {
            view: () => view({ symbol: 'XAUUSD', open: true, kind: 'market', entry: 4100, lots }),
            edit: (c) => edits.push(c),
            place: () => {}, close: () => {}, start: () => {}, sizing: () => ({ mode: 'risk-percent', value: 1, unit: '%' }), setSize: () => {},
        };
        const detach = ticket.attach(bridge);
        const canvas = document.createElement('canvas');
        const plot = document.createElement('div');
        plot.append(canvas);
        document.body.append(plot);
        layer.mount!(canvas as never);
        const coords = { width: 400, priceToY: (p: number) => 200 - (p - 4000), yToPrice: (y: number) => 4000 + (200 - y) };
        const paint = (): HTMLButtonElement => {
            layer.render!({ coords, scale: {}, bounds: { top: 0, height: 200 } } as never);
            return plot.querySelector<HTMLButtonElement>('[data-role=act]')!;
        };
        expect(paint().disabled).toBe(true);
        expect(plot.textContent).toContain('SL'); // the chip to drag one out
        expect(edits).toEqual([]); // no stop loss placed for the user
        lots = 0.5;
        expect(paint().disabled).toBe(false);
        detach();
        layer.destroy?.();
    });
});
