// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { registerLiveSpread } from '../desktop/trading/live-spread';
import { createTradeRouter } from '../desktop/trading/trade-route';
import type { TradeFeed } from '../desktop/trading/trade-feed';

function chart(symbol: string) {
    const handlers = new Map<string, () => void>();
    return {
        market: { symbol: `mt5:${symbol}` },
        data: { resolve: () => ({ ticker: symbol }) },
        renderer: { setSpread: vi.fn() },
        on: (e: string, h: () => void) => { handlers.set(e, h); return () => handlers.delete(e); },
        switchTo(next: string) {
            this.market.symbol = `mt5:${next}`;
            this.data.resolve = () => ({ ticker: next });
            handlers.get('market:changed')?.();
        },
    };
}

describe('live bid and ask spread in Zentra', () => {
    it('gives every chart its symbol\'s spread from the quotes, following them and the symbol', () => {
        const quotes: Record<string, { bid: number; ask: number }> = { EURUSD: { bid: 1.085, ask: 1.0852 }, XAUUSD: { bid: 4116.07, ask: 4116.37 } };
        const listeners = new Set<() => void>();
        const watched: string[] = [];
        const feed = {
            snapshot: {},
            specOf: (s: string) => (quotes[s] ? { ...quotes[s], digits: s === 'EURUSD' ? 5 : 2 } : undefined),
            watch: (s: string) => { watched.push(s); return () => {}; },
            on: (cb: () => void) => { listeners.add(cb); return () => listeners.delete(cb); },
            refresh() {},
            trading: {},
        } as unknown as TradeFeed;
        const router = createTradeRouter(feed);
        const a = chart('EURUSD');
        const events = new Map<string, (p: { id: string }) => void>();
        const root = document.createElement('div');
        registerLiveSpread({ root, cells: () => [{ id: 'c1', chart: a }], cell: () => undefined, on: (e: string, h: (p: { id: string }) => void) => { events.set(e, h); return () => {}; } } as never, router);

        expect(watched).toEqual(['EURUSD']);
        expect(a.renderer.setSpread).toHaveBeenLastCalledWith(0.0002);
        quotes.EURUSD = { bid: 1.085, ask: 1.0855 };
        for (const l of listeners) l();
        expect(a.renderer.setSpread).toHaveBeenLastCalledWith(0.0005);
        a.switchTo('XAUUSD');
        expect(watched).toEqual(['EURUSD', 'XAUUSD']);
        expect(a.renderer.setSpread).toHaveBeenLastCalledWith(0.3);
        const calls = a.renderer.setSpread.mock.calls.length;
        events.get('cell:destroyed')!({ id: 'c1' });
        for (const l of listeners) l();
        expect(a.renderer.setSpread.mock.calls.length).toBe(calls); // let go with its cell
    });
});
