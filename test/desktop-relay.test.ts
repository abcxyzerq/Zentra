import { afterEach, describe, expect, it, vi } from 'vitest';
import { relayToken, relayUrl } from '../desktop/lib/relay';
import { Mt5Provider } from '../src/data/providers/mt5';

afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    vi.useRealTimers();
});

describe('relayUrl', () => {
    it('puts the token in the query', () => {
        expect(relayUrl('ws://127.0.0.1:18766', 'ab12')).toBe('ws://127.0.0.1:18766/?token=ab12');
    });
    it('leaves the URL alone without a token', () => {
        expect(relayUrl('ws://127.0.0.1:18766', null)).toBe('ws://127.0.0.1:18766');
    });
});

describe('relayToken', () => {
    it('is null outside the desktop shell', async () => {
        expect(await relayToken()).toBeNull();
    });
    it('is what the shell returns', async () => {
        const invoke = vi.fn().mockResolvedValue('tok');
        vi.stubGlobal('__TAURI__', { core: { invoke } });
        expect(await relayToken()).toBe('tok');
        expect(invoke).toHaveBeenCalledWith('relay_token');
    });
    it('is null when the invoke fails', async () => {
        vi.stubGlobal('__TAURI__', { core: { invoke: vi.fn().mockRejectedValue(new Error('denied')) } });
        expect(await relayToken()).toBeNull();
    });
});

describe('a failing connection', () => {
    it('shows the token nowhere', async () => {
        vi.useFakeTimers();
        const logs = ['log', 'info', 'warn', 'error', 'debug'].map((m) => vi.spyOn(console, m as 'log').mockImplementation(() => {}));
        const urls: string[] = [];
        class FailingSocket {
            readyState = 3;
            onopen = null;
            onmessage = null;
            onerror: ((e: Event) => unknown) | null = null;
            onclose: ((e: CloseEvent) => unknown) | null = null;
            constructor(url: string) {
                urls.push(url);
                queueMicrotask(() => this.onclose?.({} as CloseEvent));
            }
            send() {}
            close() {}
        }
        const provider = new Mt5Provider({ url: relayUrl('ws://127.0.0.1:18766', 'secret'), WebSocket: FailingSocket as never });
        const seen: string[] = [];
        provider.onStatusChange((s) => seen.push(JSON.stringify(s)));
        const failing = provider.listSymbols().then(() => '', (e: Error) => `${e.name} ${e.message}`);
        await vi.advanceTimersByTimeAsync(200_000);
        const failure = await failing;
        expect(urls[0]).toContain('secret');
        expect(failure).not.toBe('');
        const visible = [...seen, failure, ...logs.flatMap((l) => l.mock.calls.map((c) => c.join(' ')))].join('\n');
        expect(visible).not.toContain('secret');
        provider.dispose();
    });
});
