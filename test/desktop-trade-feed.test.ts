// @vitest-environment jsdom
import { describe, it, expect, vi, afterEach } from 'vitest';
import { createTradeFeed } from '../desktop/trading/trade-feed';
import type { Mt5Provider } from '../src/data/providers/mt5';

/** A terminal that answers every snapshot with the asked symbol's quote. */
function terminal(): { provider: Mt5Provider; asked: string[] } {
    const asked: string[] = [];
    const provider = {
        status: { bridge: true, terminal: true },
        call: async (op: string, params: { symbol?: string }) => {
            if (op !== 'snapshot') throw new Error(op);
            asked.push(params.symbol ?? '');
            return { account: { login: 1 }, positions: [], orders: [], spec: params.symbol ? { symbol: params.symbol, bid: params.symbol.length, ask: params.symbol.length + 1 } : undefined };
        },
    } as unknown as Mt5Provider;
    return { provider, asked };
}

const settle = async (): Promise<void> => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
};

describe('the trade feed', () => {
    afterEach(() => vi.useRealTimers());

    it("keeps every tab's symbol quoted, not only the last one a panel asked for", async () => {
        vi.useFakeTimers();
        const { provider, asked } = terminal();
        const feed = createTradeFeed(provider);
        feed.watch('NAS100');
        const offGold = feed.watch('XAUUSD');
        await settle();
        vi.advanceTimersByTime(1_000);
        await settle();
        expect(asked).toEqual(expect.arrayContaining(['NAS100', 'XAUUSD']));
        expect(feed.specOf('NAS100')?.symbol).toBe('NAS100');
        expect(feed.specOf('xauusd')?.symbol).toBe('XAUUSD');
        offGold();
        expect(feed.specOf('XAUUSD')).toBeUndefined();
        expect(feed.specOf('NAS100')?.symbol).toBe('NAS100');
    });

    it('drops a quote the terminal stopped refreshing, while it still reports itself connected', async () => {
        vi.useFakeTimers();
        const { provider } = terminal();
        const feed = createTradeFeed(provider);
        feed.watch('NAS100');
        await settle();
        expect(feed.specOf('NAS100')?.bid).toBe(6);
        (provider as unknown as { call: () => Promise<never> }).call = () => Promise.reject(new Error('timeout'));
        for (let i = 0; i < 10; i++) {
            vi.advanceTimersByTime(1_000);
            await settle();
        }
        expect(provider.status.terminal).toBe(true);
        expect(feed.specOf('NAS100')).toBeUndefined(); // the panel shows no price instead of a stale one
    });

    it('keeps a symbol two tabs watch until both stop', async () => {
        vi.useFakeTimers();
        const feed = createTradeFeed(terminal().provider);
        const one = feed.watch('NAS100');
        const two = feed.watch('NAS100');
        await settle();
        one();
        one();
        expect(feed.specOf('NAS100')).toBeDefined();
        two();
        expect(feed.specOf('NAS100')).toBeUndefined();
    });
});
