// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { followReplay } from '../desktop/replay/replay-account';
import { createTradeRouter } from '../desktop/trading/trade-route';
import type { TradeFeed } from '../desktop/trading/trade-feed';
import type { WorkspaceWidgetContext } from '../src/workspace';
import type { OHLCV } from '../src/core/model/ohlcv';

const HOUR = 3_600_000;
const T0 = Date.UTC(2024, 0, 1);
const BARS: OHLCV[] = Array.from({ length: 48 }, (_, i) => ({ time: T0 + i * HOUR, open: 100 + i, high: 101 + i, low: 99 + i, close: 100.5 + i }));

const ok = { retcode: 10009, order: 1, deal: 1, price: 0, volume: 0 };
const terminal = (): TradeFeed => ({
    trading: { placeOrder: async () => ok, closePosition: async () => ok, cancelOrder: async () => ok, modifyPosition: async () => ok, modifyOrder: async () => ok },
    snapshot: null,
    watch: () => () => {},
    specOf: (symbol) => ({ symbol, digits: 2, tickSize: 0.01, tickValueLoss: 1, tickValueProfit: 1, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, stopsLevel: 0, bid: 1, ask: 1, currencyProfit: 'USD' }),
    refresh: () => {},
    on: () => () => {},
});

type Handler = (payload?: unknown) => void;
const bus = (): { on: (event: string, cb: Handler) => () => void; emit: (event: string, payload?: unknown) => void } => {
    const handlers = new Map<string, Set<Handler>>();
    return {
        on(event, cb) {
            const set = handlers.get(event) ?? new Set<Handler>();
            handlers.set(event, set.add(cb));
            return () => set.delete(cb);
        },
        emit: (event, payload) => handlers.get(event)?.forEach((cb) => cb(payload)),
    };
};

/** One replaying tab: a chart on EURUSD whose replay stands at `cursor`, and its workspace replay. */
function tab() {
    const host = document.createElement('div');
    host.className = 'vela-workspace';
    const replay = bus();
    const chartBus = bus();
    const at = { cursor: null as number | null };
    const chart = {
        market: { symbol: 'EURUSD', timeframe: '60' },
        data: {
            resolve: (symbol: string) => ({ ticker: symbol, provider: 'sim' }),
            providerInstance: () => ({
                getBars: async (_t: string, _tf: string, r: { from?: number; to: number; limit?: number }) => {
                    const bars = BARS.filter((b) => (r.from == null || b.time >= r.from) && b.time <= r.to);
                    return r.limit != null ? bars.slice(-r.limit) : bars;
                },
            }),
        },
        replay: {
            get state() {
                return { cursorTime: at.cursor };
            },
        },
        on: chartBus.on,
    };
    const toasts: string[] = [];
    const ctx = { host, cells: [{ id: 'a', chart }], replay, toast: (message: string) => toasts.push(message) } as unknown as WorkspaceWidgetContext;
    const start = async (cursor: number): Promise<void> => {
        at.cursor = cursor;
        replay.emit('replay:start', { cursorTime: cursor, remaining: 1 });
        for (let i = 0; i < 8; i++) await Promise.resolve();
    };
    return { host, ctx, replay, start, toasts, at, bar: (b: OHLCV) => chartBus.emit('bar', b) };
}

describe("the replay's demo account", () => {
    it('a restart keeps the tab off the terminal: the next start opens the fresh account', async () => {
        const live = terminal();
        const router = createTradeRouter(live);
        const { host, ctx, start, toasts } = tab();
        const follow = followReplay(ctx, router);

        await start(T0 + 30 * HOUR);
        const first = router.feedFor(host);
        expect(first).not.toBe(live);
        expect(first.specOf('EURUSD')?.bid).toBe(130.5);
        await first.trading.placeOrder({ symbol: 'EURUSD', type: 'buy', volume: 0.01 });

        follow.restart();
        expect(router.feedFor(host)).toBe(first); // still the demo account: never the terminal's while the tab replays

        await start(T0 + 10 * HOUR); // the replay moved back
        const second = router.feedFor(host);
        expect(second).not.toBe(live);
        expect(second).not.toBe(first);
        expect(second.snapshot?.positions).toEqual([]);
        expect(second.specOf('EURUSD')?.bid).toBe(110.5); // priced where the replay stands now
        expect(toasts).toHaveLength(1); // the dropped trades are announced

        follow.stop();
        expect(router.feedFor(host)).toBe(live);
    });

    it('a seek that stays on the session keeps its account and trades', async () => {
        const router = createTradeRouter(terminal());
        const { host, ctx, start } = tab();
        followReplay(ctx, router);
        await start(T0 + 10 * HOUR);
        const first = router.feedFor(host);
        await first.trading.placeOrder({ symbol: 'EURUSD', type: 'buy', volume: 0.01 });

        await start(T0 + 20 * HOUR); // forward: the skipped bars play through the account
        expect(router.feedFor(host)).toBe(first);
        expect(first.snapshot?.positions).toHaveLength(1);
        expect(first.specOf('EURUSD')?.bid).toBe(120.5);
    });

    it('a bar the replay reveals during a seek forward waits for the skipped bars before it', async () => {
        const router = createTradeRouter(terminal());
        const { host, ctx, replay, start, at, bar } = tab();
        followReplay(ctx, router);
        await start(T0 + 10 * HOUR);
        const feed = router.feedFor(host);
        await feed.trading.placeOrder({ symbol: 'EURUSD', type: 'sell_limit', volume: 0.01, price: 115 });

        // A seek to 20:00 while playing: the bar after it lands before the skipped ones are fetched.
        at.cursor = T0 + 20 * HOUR;
        replay.emit('replay:start', { cursorTime: at.cursor, remaining: 1 });
        at.cursor = T0 + 21 * HOUR;
        bar(BARS[21]!);
        for (let i = 0; i < 8; i++) await Promise.resolve();

        // The limit fills on the 14:00 bar that reached it, not on the gap past it at 21:00.
        expect(feed.snapshot?.positions).toMatchObject([{ price: 115, time: T0 + 14 * HOUR }]);
        expect(feed.specOf('EURUSD')?.bid).toBe(121.5);
    });
});
