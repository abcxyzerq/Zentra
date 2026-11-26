// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { sidePanels } from '../src/widget/contributions';
import { registerTradePanel } from '../desktop/trading/trade-panel';
import { ticket } from '../desktop/trading/ticket';
import type { TradeFeed } from '../desktop/trading/trade-feed';
import { createTradeRouter } from '../desktop/trading/trade-route';

const spec = {
    symbol: 'XAUUSD', digits: 2, tickSize: 0.01, tickValueLoss: 0.01, tickValueProfit: 0.01,
    volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, stopsLevel: 0, bid: 4116.07, ask: 4116.37, currencyProfit: 'USD',
};
const snapshot = {
    account: { login: 1, server: 'Demo', currency: 'USD', mode: 'demo', balance: 10_000, equity: 10_000, margin: 0, freeMargin: 10_000, profit: 0, leverage: 100, tradeAllowed: true, tradeBlocked: '' },
    positions: [], orders: [], spec,
};

function mountPanel() {
    const listeners = new Set<(s: unknown) => void>();
    const feed = { snapshot, watch: () => () => {}, specOf: () => spec, refresh() {}, on: (cb: (s: unknown) => void) => { listeners.add(cb); return () => listeners.delete(cb); }, trading: {} } as unknown as TradeFeed;
    registerTradePanel(createTradeRouter(feed));
    const desc = sidePanels().find((p) => p.id === 'desktop.trade')!;
    const body = document.createElement('div');
    document.body.append(body);
    const toggled: Array<[string, boolean | undefined]> = [];
    const header = { slot: document.createElement('div'), close: () => {} };
    const handle = desc.mount({ host: body, toast() {}, togglePanel: (id: string, open?: boolean) => toggled.push([id, open]) } as never, body, header as never)!;
    const handlers = new Map<string, (p: never) => void>();
    const drawings = [
        { id: 'long1', type: 'position', anchors: [{ time: 1, price: 4100 }, { time: 2, price: 4090 }, { time: 2, price: 4140 }] },
        { id: 'short1', type: 'shortposition', anchors: [{ time: 1, price: 4130 }, { time: 2, price: 4150 }, { time: 2, price: 4100 }] },
    ];
    handle.onChart!({
        market: { symbol: 'mt5:XAUUSD' },
        data: { resolve: () => ({ ticker: 'XAUUSD' }) },
        drawings: { all: () => drawings },
        on: (event: string, h: (p: never) => void) => { handlers.set(event, h); return () => handlers.delete(event); },
    } as never);
    return { handlers, toggled, body, feed };
}

describe('Create limit order from a position', () => {
    it('opens the Trade panel on the position, as the right side and type, with its stop loss and take profit', () => {
        const { handlers, toggled, body } = mountPanel();
        const view = () => ticket.current()!.view()!;
        handlers.get('drawing:position-order')!({ id: 'long1' } as never);
        expect(toggled).toContainEqual(['desktop.trade', true]);
        expect(view()).toMatchObject({ side: 'buy', kind: 'limit', entry: 4100, sl: 4090, tp: 4140 }); // a buy below the ask is a limit
        const price = body.querySelector<HTMLInputElement>('input[aria-label="Order price"]')!;
        expect(price.value).toBe('4100.00');

        handlers.get('drawing:position-order')!({ id: 'short1' } as never);
        expect(view()).toMatchObject({ side: 'sell', kind: 'limit', entry: 4130, sl: 4150, tp: 4100 }); // a sell above the bid is a limit
    });

    it('the lines can edit the same ticket: a take profit set on the chart lands in the panel field', () => {
        const { handlers, body } = mountPanel();
        handlers.get('drawing:position-order')!({ id: 'long1' } as never);
        ticket.current()!.edit({ tp: 4155.5, sl: null });
        const tp = body.querySelector<HTMLInputElement>('input[aria-label="Take profit"]')!;
        expect(tp.value).toBe('4155.50');
        expect(ticket.current()!.view()).toMatchObject({ tp: 4155.5, sl: 0 });
    });
});
