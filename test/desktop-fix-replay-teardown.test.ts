// @vitest-environment jsdom
import { describe, it, expect, vi, beforeAll } from 'vitest';
import { registerReplay, replayShortcuts } from '../desktop/replay/replay';
import { KeymapManager } from '../src/ui/keymap';
import { createTradeRouter } from '../desktop/trading/trade-route';
import type { TradeFeed } from '../desktop/trading/trade-feed';
import { widgetActions, widgetAttachments } from '../src/widget/contributions';
import type { VelaWorkspace, WorkspaceWidgetContext } from '../src/workspace';

beforeAll(() => {
    Element.prototype.checkVisibility ??= () => true;
});

type Handler = (payload?: unknown) => void;
const bus = () => {
    const handlers = new Map<string, Set<Handler>>();
    return {
        on(event: string, cb: Handler) {
            const set = handlers.get(event) ?? new Set<Handler>();
            handlers.set(event, set.add(cb));
            return () => set.delete(cb);
        },
        emit: (event: string, payload?: unknown) => handlers.get(event)?.forEach((cb) => cb(payload)),
    };
};

const T0 = Date.UTC(2024, 0, 1);

describe('closing a tab while its replay strip is open', () => {
    it('tears the strip down: the tab leaves its demo account, its quote watches and the replay keys', async () => {
        let watching = 0;
        const live: TradeFeed = {
            trading: {} as TradeFeed['trading'],
            snapshot: null,
            watch: () => {
                watching += 1;
                return () => (watching -= 1);
            },
            specOf: () => undefined,
            refresh: () => {},
            on: () => () => {},
        };
        const router = createTradeRouter(live);
        registerReplay(router);

        const host = document.createElement('div');
        host.className = 'vela-workspace';
        document.body.append(host);
        const replayBus = bus();
        const state = { active: true, playing: false, cursorTime: T0 as number | null, remaining: 5, nextTime: null, intervalMs: 1_000 };
        const replay = {
            bounds: { first: T0 - 10 * 3_600_000, last: T0 + 10 * 3_600_000 },
            get state() {
                return state;
            },
            on: replayBus.on,
            start: vi.fn(async () => {}),
            stop: vi.fn(),
            play: vi.fn(),
            pause: vi.fn(),
            stepUpdate: vi.fn(),
            setUpdateInterval: vi.fn(),
        };
        const chart = {
            market: { symbol: 'EURUSD', timeframe: '60' },
            data: { resolve: (s: string) => ({ ticker: s, provider: 'sim' }), providerInstance: () => ({ getBars: async () => [] }) },
            replay: { state: { cursorTime: T0 } },
            renderer: { onClick: () => () => {}, getConfig: () => ({}) },
            on: bus().on,
        };
        const ctx = {
            host,
            chart,
            cells: [{ id: 'c1', chart }],
            replay,
            toast: () => {},
            togglePanel: vi.fn(),
            dockStrip: (el: HTMLElement) => {
                host.append(el);
                return () => el.remove();
            },
        } as unknown as WorkspaceWidgetContext;

        const keymap = new KeymapManager({ platform: 'other' });
        for (const b of replayShortcuts({ root: host, keymap, context: () => ctx } as unknown as VelaWorkspace)) keymap.register(b);

        // What the workspace does: attachments mount when it is built and are disposed when it is destroyed.
        const disposers = widgetAttachments().map((att) => att.mount(ctx));
        widgetActions('topbar').find((a) => a.id === 'desktop.replay')!.run(ctx);
        replayBus.emit('replay:start', { cursorTime: T0, remaining: 5 });
        await Promise.resolve();
        expect(router.feedFor(host)).not.toBe(live);
        expect(watching).toBe(1);
        expect(host.hasAttribute('data-vd-replay')).toBe(true); // the Account button shows

        const shiftDown = () => keymap.handleKeydown(new KeyboardEvent('keydown', { key: 'ArrowDown', shiftKey: true, bubbles: true }));
        shiftDown();
        expect(replay.play).toHaveBeenCalledTimes(1);

        for (const dispose of disposers) dispose();

        expect(router.feedFor(host)).toBe(live);
        expect(watching).toBe(0);
        expect(host.hasAttribute('data-vd-replay')).toBe(false);
        expect(ctx.togglePanel).toHaveBeenCalledWith('desktop.account', false);
        expect(host.querySelector('.vr-bar')).toBeNull();
        expect(shiftDown()).toBe(false); // the key is free again for whatever else uses it
        expect(replay.play).toHaveBeenCalledTimes(1);
    });
});
