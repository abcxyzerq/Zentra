// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { sidePanels } from '../src/widget/contributions';
import { registerTradePanel, loadSizing } from '../desktop/trading/trade-panel';
import type { TradeFeed } from '../desktop/trading/trade-feed';
import { createTradeRouter } from '../desktop/trading/trade-route';
import { ticket } from '../desktop/trading/ticket';

const spec = {
    symbol: 'XAUUSD', digits: 2, tickSize: 0.01, tickValueLoss: 0.01, tickValueProfit: 0.01,
    volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, stopsLevel: 0, bid: 4116.07, ask: 4116.37, currencyProfit: 'USD',
};
const snapshot = {
    account: { login: 1, server: 'Demo', currency: 'USD', mode: 'demo', balance: 10_000, equity: 10_000, margin: 0, freeMargin: 10_000, profit: 0, leverage: 100, tradeAllowed: true, tradeBlocked: '' },
    positions: [], orders: [], spec,
};

function mount(placeOrder = vi.fn(() => Promise.resolve({ retcode: 10009, order: 1, deal: 1, price: 4116.37, volume: 0.1 }))) {
    const feed = { snapshot, watch: () => () => {}, specOf: () => spec, refresh() {}, on: () => () => {}, trading: { placeOrder } } as unknown as TradeFeed;
    registerTradePanel(createTradeRouter(feed));
    const desc = sidePanels().find((p) => p.id === 'desktop.trade')!;
    const ws = document.createElement('div');
    ws.className = 'vela-workspace';
    const body = document.createElement('div');
    ws.append(body);
    document.body.append(ws);
    const handle = desc.mount({ host: ws, toast() {}, togglePanel() {} } as never, body, { slot: document.createElement('div'), close() {} } as never)!;
    handle.onChart!({ market: { symbol: 'mt5:XAUUSD' }, data: { resolve: () => ({ ticker: 'XAUUSD' }) }, drawings: { all: () => [] }, on: () => () => {} } as never);
    return { bridge: ticket.current(ws)!, handle, body, placeOrder };
}

describe('the ticket without stop loss and take profit switches', () => {
    beforeEach(() => localStorage.clear());

    it('has no switches: an exit is on when it has a price', () => {
        const { body } = mount();
        expect(body.querySelector('.vt-switch')).toBeNull();
    });

    it('opens with no stop loss and no take profit, and sizes by risk only once a stop loss is set', () => {
        const { bridge, handle, body } = mount();
        handle.onOpen!();
        expect(bridge.view()).toMatchObject({ sl: 0, tp: 0, lots: 0 });
        expect(body.querySelector<HTMLButtonElement>('.vt-submit')!.disabled).toBe(true);
        bridge.edit({ sl: 4106.37 }); // dragged out on the chart
        expect(bridge.view()!.lots).toBeGreaterThan(0); // 1% of 10,000 over a 10.00 stop
        expect(body.querySelector<HTMLButtonElement>('.vt-submit')!.disabled).toBe(false);
        bridge.edit({ sl: null });
        expect(bridge.view()).toMatchObject({ sl: 0, lots: 0 });
    });

    it('starts with no stop loss and no take profit when sized in lots', () => {
        const { bridge, handle, body } = mount();
        body.querySelectorAll<HTMLButtonElement>('.vt-seg button')[4]!.click(); // Lots
        handle.onOpen!();
        expect(bridge.view()).toMatchObject({ sl: 0, tp: 0, lots: 0.1 });
    });
});

describe('a one-click Buy or Sell', () => {
    beforeEach(() => localStorage.clear());

    it('shows a fresh market ticket on the chart without the panel, then lets it go once the order is out', async () => {
        const { bridge, placeOrder } = mount();
        expect(bridge.view()!.open).toBe(false);
        bridge.start('sell');
        expect(bridge.view()).toMatchObject({ open: true, side: 'sell', kind: 'market', entry: spec.bid, sl: 0, tp: 0 });
        bridge.edit({ sl: 4126.07 });
        bridge.place(); // arms
        bridge.place(); // confirms
        await Promise.resolve();
        await Promise.resolve();
        expect(placeOrder).toHaveBeenCalledWith(expect.objectContaining({ type: 'sell', sl: 4126.07, tp: undefined }));
        expect(bridge.view()!.open).toBe(false);
    });

    it('sizes by the settings the user last set, kept across restarts', () => {
        const first = mount();
        first.bridge.setSize(2);
        expect(first.bridge.sizing()).toEqual({ mode: 'risk-percent', value: 2, unit: '%' });
        expect(loadSizing()).toMatchObject({ mode: 'risk-percent', values: { 'risk-percent': 2 } });
        const next = mount();
        expect(ticket.current(document.querySelectorAll('.vela-workspace')[document.querySelectorAll('.vela-workspace').length - 1]!)!.sizing().value).toBe(2);
        expect(next.bridge.sizing().value).toBe(2);
    });

    it('closing the lines ends the one-click ticket', () => {
        const { bridge } = mount();
        bridge.start('buy');
        bridge.close();
        expect(bridge.view()!.open).toBe(false);
    });

    it('keeps a set-up ticket when another chart takes the focus, until it is cancelled', () => {
        const { bridge, handle } = mount();
        bridge.start('buy');
        bridge.edit({ sl: 4106.37, tp: 4130 });
        const other = { market: { symbol: 'mt5:EURUSD' }, data: { resolve: () => ({ ticker: 'EURUSD' }) }, drawings: { all: () => [] }, on: () => () => {} };
        handle.onChart!(other as never);
        expect(bridge.view()).toMatchObject({ symbol: 'XAUUSD', open: true, sl: 4106.37, tp: 4130 });
        bridge.close();
        expect(bridge.view()).toMatchObject({ symbol: 'EURUSD', open: false, sl: 0, tp: 0 });
    });
});
