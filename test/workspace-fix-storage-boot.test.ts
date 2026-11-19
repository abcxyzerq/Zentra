// @vitest-environment jsdom
import { describe, it, expect, beforeAll, afterEach, vi } from 'vitest';

// This jsdom build ships no `CSS` global; the style injector only needs `escape`.
(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { VelaWorkspace } from '../src/workspace/VelaWorkspace';
import { encodeState } from '../src/state/document';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
});
afterEach(() => vi.useRealTimers());

const mount = (opts: Record<string, unknown>): VelaWorkspace => {
    const host = document.createElement('div');
    document.body.append(host);
    return new VelaWorkspace(host, { layout: '1', persist: 'ws', ...opts } as never);
};
const saved = encodeState({ version: 1, layout: '1', timezone: 'Asia/Tokyo', sync: {}, charts: [{ id: 'c1', symbol: 'ETHUSDT', timeframe: '15' }] });

describe('booting a workspace from its storage', () => {
    it('a saved document with every link off keeps them off over the host default', () => {
        const ws = mount({ storage: { get: () => saved, set: () => {} }, sync: { crosshair: true } });
        expect(ws.getState().sync?.crosshair).toBeFalsy();
        ws.destroy();
    });

    it('writes nothing while an async read is pending, then saves the document it read', async () => {
        vi.useFakeTimers();
        let resolve!: (raw: string | null) => void;
        const set = vi.fn();
        const ws = mount({ storage: { get: () => new Promise<string | null>((r) => (resolve = r)), set } });
        ws.setTimezone('Europe/Paris'); // an edit while the saved layout is still loading
        vi.advanceTimersByTime(1_000);
        expect(set).not.toHaveBeenCalled();
        resolve(saved);
        await vi.advanceTimersByTimeAsync(1_000);
        expect(set).toHaveBeenCalled();
        expect(JSON.parse(set.mock.lastCall![1] as string).timezone).toBe('Asia/Tokyo');
        ws.destroy();
    });

    it('a failed read keeps the defaults and never writes them over the saved layout', async () => {
        vi.useFakeTimers();
        const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
        const set = vi.fn();
        const ws = mount({ storage: { get: () => Promise.reject(new Error('disk')), set } });
        await vi.advanceTimersByTimeAsync(0);
        ws.setTimezone('Europe/Paris');
        await vi.advanceTimersByTimeAsync(1_000);
        ws.setTimezone('Europe/Berlin');
        ws.destroy(); // flushes the pending edit
        expect(set).not.toHaveBeenCalled();
        warn.mockRestore();
    });
});
