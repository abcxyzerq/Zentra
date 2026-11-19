// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { sidePanels } from '../src/widget/contributions';
import { registerTradePanel } from '../desktop/trade-panel';
import type { TradeFeed } from '../desktop/trading';
import { createTradeRouter } from '../desktop/trade-route';

const spec = {
    symbol: 'XAUUSD', digits: 2, tickSize: 0.01, tickValueLoss: 0.01, tickValueProfit: 0.01,
    volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, stopsLevel: 0, bid: 4116.07, ask: 4116.37, currencyProfit: 'USD',
};
const snap = (login: number, mode: string) => ({
    account: { login, server: mode, currency: 'USD', mode, balance: 10_000, equity: 10_000, margin: 0, freeMargin: 10_000, profit: 0, leverage: 100, tradeAllowed: true, tradeBlocked: '' },
    positions: [], orders: [], spec,
});
const filled = () => Promise.resolve({ retcode: 10009, order: 1, deal: 1, price: 1, volume: 0.1 });
const feedOf = (mode: string, placeOrder: ReturnType<typeof vi.fn>) => {
    const listeners = new Set<(s: unknown) => void>();
    const feed = {
        snapshot: snap(1, mode), watch: () => () => {}, specOf: () => spec, refresh() {},
        on: (cb: (s: unknown) => void) => { listeners.add(cb); return () => listeners.delete(cb); },
        trading: { placeOrder },
        emit: () => { for (const cb of listeners) cb(feed.snapshot); },
    };
    return feed as unknown as TradeFeed & { emit(): void };
};

function mount(live: ReturnType<typeof feedOf>) {
    const router = createTradeRouter(live);
    registerTradePanel(router);
    const desc = sidePanels().find((p) => p.id === 'desktop.trade')!;
    const ws = document.createElement('div');
    ws.className = 'vela-workspace';
    const body = document.createElement('div');
    ws.append(body);
    document.body.append(ws);
    const handle = desc.mount({ host: ws, toast() {}, togglePanel() {} } as never, body, { slot: document.createElement('div'), close() {} } as never)!;
    handle.onChart!({ market: { symbol: 'mt5:XAUUSD' }, data: { resolve: () => ({ ticker: 'XAUUSD' }) }, drawings: { all: () => [] }, on: () => () => {} } as never);
    body.querySelectorAll<HTMLButtonElement>('.vt-seg button')[4]!.click(); // size in lots: no stop loss needed
    for (const sw of body.querySelectorAll<HTMLButtonElement>('.vt-switch')) sw.click(); // stop loss and take profit off
    return { router, ws, submit: body.querySelector<HTMLButtonElement>('.vt-submit')! };
}

describe('a confirming click lands on the account the first click armed', () => {
    it('does not send a Buy armed on the replay account to the terminal after the replay ends', async () => {
        const live = vi.fn(filled);
        const demo = vi.fn(filled);
        const { router, ws, submit } = mount(feedOf('real', live));
        router.setPaper(ws, feedOf('demo', demo));
        submit.click();
        expect(submit.dataset.state).toBe('armed');
        router.setPaper(ws, null);
        submit.click();
        await Promise.resolve();
        expect(live).not.toHaveBeenCalled();
        expect(demo).not.toHaveBeenCalled();
        expect(submit.dataset.state).toBe('armed'); // the click re-armed, on the terminal's account
        submit.click();
        await Promise.resolve();
        expect(live).toHaveBeenCalledTimes(1);
    });

    it('disarms when the terminal logs in to another account', async () => {
        const place = vi.fn(filled);
        const feed = feedOf('real', place);
        const { submit } = mount(feed);
        submit.click();
        Object.assign(feed, { snapshot: snap(2, 'real') }); // the terminal logged in elsewhere
        feed.emit();
        submit.click();
        await Promise.resolve();
        expect(place).not.toHaveBeenCalled();
    });
});
