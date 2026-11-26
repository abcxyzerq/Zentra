// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import { legendStripsProviderFor, sidePanels, type LegendStripView, type WidgetContext } from '../src/widget/contributions';
import { registerTradePanel } from '../desktop/trading/trade-panel';
import { registerOneClick } from '../desktop/trading/one-click';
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
const chart = {
    i18n: null,
    market: { symbol: 'mt5:XAUUSD' },
    data: { resolve: () => ({ ticker: 'XAUUSD' }) },
    drawings: { all: () => [] },
    on: () => () => {},
};

describe('one-click Buy and Sell under the symbol', () => {
    let off: () => void = () => {};
    beforeEach(() => localStorage.clear());
    afterEach(() => {
        off();
        document.body.replaceChildren();
    });

    function setup(connected = true): { items: () => LegendStripView[]; ws: HTMLElement } {
        const watched: string[] = [];
        const feed = {
            snapshot: connected ? snapshot : null,
            watch: (s: string) => { watched.push(s); return () => {}; },
            specOf: () => (connected ? spec : undefined),
            refresh() {},
            on: () => () => {},
            trading: {},
        } as unknown as TradeFeed;
        const router = createTradeRouter(feed);
        registerTradePanel(router);
        off = registerOneClick(router);
        const ws = document.createElement('div');
        ws.className = 'vela-workspace';
        const body = document.createElement('div');
        ws.append(body);
        document.body.append(ws);
        const handle = sidePanels().find((p) => p.id === 'desktop.trade')!.mount({ host: ws, toast() {}, togglePanel() {} } as never, body, { slot: document.createElement('div'), close() {} } as never)!;
        handle.onChart!(chart as never);
        const provider = legendStripsProviderFor(chart as never, () => ({ host: ws }) as unknown as WidgetContext);
        return { items: () => provider.items(), ws };
    }

    it('quotes the bid and the ask around the size the panel sizes by, with the spread in points', () => {
        const { items } = setup();
        expect(items().map((v) => (v.type === 'button' ? [v.label, v.value] : [v.caption, v.value, v.unit]))).toEqual([
            ['Sell', '4,116.07'],
            ['30', 1, '%'],
            ['Buy', '4,116.37'],
        ]);
    });

    it('opens a fresh market ticket on the chart, without the panel', () => {
        const { items, ws } = setup();
        const buy = items().find((v) => v.id === 'desktop.one-click:buy');
        expect(buy?.type).toBe('button');
        if (buy?.type === 'button') buy.run();
        expect(ticket.current(ws)!.view()).toMatchObject({ open: true, side: 'buy', kind: 'market', entry: spec.ask, sl: 0, tp: 0 });
    });

    it('edits the size the panel sizes by', () => {
        const { items, ws } = setup();
        const size = items().find((v) => v.type === 'number');
        if (size?.type === 'number') size.change(2);
        expect(ticket.current(ws)!.sizing()).toMatchObject({ mode: 'risk-percent', value: 2 });
    });

    it('stays away while the terminal is offline', () => {
        const { items } = setup(false);
        expect(items()).toEqual([]);
    });
});
