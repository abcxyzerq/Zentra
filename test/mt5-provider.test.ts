import { describe, it, expect, vi, afterEach } from 'vitest';
import { Mt5Provider, Mt5Error, aggregate, normalizeTf, type Mt5ProviderOptions } from '../src/data/providers/mt5/Mt5Provider';
import type { OHLCV } from '../src/core/model/ohlcv';
import { ProviderRegistry } from '../src/data/ProviderRegistry';

const MIN = 60_000;

/** A scripted bridge socket: the test opens it, reads what the provider sent, and answers. */
class FakeSocket {
    static instances: FakeSocket[] = [];
    readyState = 0;
    sent: Record<string, unknown>[] = [];
    onopen: ((ev: Event) => unknown) | null = null;
    onclose: ((ev: CloseEvent) => unknown) | null = null;
    onerror: ((ev: Event) => unknown) | null = null;
    onmessage: ((ev: MessageEvent) => unknown) | null = null;

    constructor(readonly url: string) {
        FakeSocket.instances.push(this);
    }

    send(data: string): void {
        this.sent.push(JSON.parse(data));
    }

    close(): void {
        this.readyState = 3;
        this.onclose?.({} as CloseEvent);
    }

    /** Opens the socket and reports the terminal state, as the bridge does on connect. */
    open(terminal = true): void {
        this.readyState = 1;
        this.onopen?.({} as Event);
        this.push({ ev: 'status', terminal, hello: terminal ? { server: 'Demo-Server', company: 'Demo Ltd' } : undefined });
    }

    push(msg: unknown): void {
        this.onmessage?.({ data: JSON.stringify(msg) } as MessageEvent);
    }

    /** Answers the newest request for `op`. */
    reply(op: string, data: unknown, ok = true): void {
        const req = [...this.sent].reverse().find((m) => m.op === op);
        if (!req) throw new Error(`no ${op} request`);
        this.push(ok ? { id: req.id, ok: true, data } : { id: req.id, ok: false, ...(data as object) });
    }
}

function provider(opts: Mt5ProviderOptions = {}): { p: Mt5Provider; socket: () => FakeSocket } {
    FakeSocket.instances = [];
    const p = new Mt5Provider({ WebSocket: FakeSocket, ...opts });
    return { p, socket: () => FakeSocket.instances[FakeSocket.instances.length - 1]! };
}

const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));
const lastSent = (ws: FakeSocket): Record<string, unknown> | undefined => ws.sent[ws.sent.length - 1];

describe('MetaTrader 5 pure helpers', () => {
    it('normalizes timeframe aliases to canonical keys', () => {
        expect(normalizeTf('1h')).toBe('60');
        expect(normalizeTf('4H')).toBe('240');
        expect(normalizeTf('1d')).toBe('D');
        expect(normalizeTf('45m')).toBe('45');
        expect(normalizeTf('15')).toBe('15');
    });

    it('aggregates ascending sub-bars into epoch-aligned buckets', () => {
        const sub: OHLCV[] = [0, 15, 30, 45].map((m, i) => ({ time: m * MIN, open: 10 + i, high: 20 + i, low: 5 + i, close: 11 + i, volume: 1 }));
        expect(aggregate(sub, 45 * MIN)).toEqual([
            { time: 0, open: 10, high: 22, low: 5, close: 13, volume: 3 },
            { time: 45 * MIN, open: 13, high: 23, low: 8, close: 14, volume: 1 },
        ]);
    });
});

describe('Mt5Provider requests', () => {
    afterEach(() => vi.useRealTimers());

    it('waits for the terminal, then maps bar rows to sorted, de-duplicated bars', async () => {
        const { p, socket } = provider();
        const bars = p.getBars('EURUSD', '1h', { limit: 3 });
        await flush();
        const ws = socket();
        expect(ws.sent).toEqual([]); // nothing goes out before the terminal is known
        ws.open();
        await flush();
        expect(ws.sent[0]).toMatchObject({ op: 'bars', symbol: 'EURUSD', tf: '60', limit: 3 });
        ws.reply('bars', [[2 * MIN, 2, 3, 1, 2.5, 7], [MIN, 1, 2, 0.5, 1.5, 4], [2 * MIN, 2, 3, 1, 2.6, 8]]);
        expect(await bars).toEqual([
            { time: MIN, open: 1, high: 2, low: 0.5, close: 1.5, volume: 4 },
            { time: 2 * MIN, open: 2, high: 3, low: 1, close: 2.6, volume: 8 },
        ]);
        p.dispose();
    });

    it('retries while the terminal is still downloading history', async () => {
        vi.useFakeTimers();
        const { p, socket } = provider();
        const bars = p.getBars('EURUSD', '60', { limit: 1 });
        await vi.advanceTimersByTimeAsync(0);
        socket().open();
        await vi.advanceTimersByTimeAsync(0);
        socket().reply('bars', { error: 'history-loading', message: 'downloading' }, false);
        await vi.advanceTimersByTimeAsync(600);
        expect(socket().sent.filter((m) => m.op === 'bars')).toHaveLength(2);
        socket().reply('bars', [[0, 1, 1, 1, 1, 1]]);
        expect(await bars).toHaveLength(1);
        p.dispose();
    });

    it('keeps retrying a seconds timeframe while a month of ticks downloads', async () => {
        vi.useFakeTimers();
        const { p, socket } = provider();
        const bars = p.getBars('EURUSD', '15S', { limit: 1 });
        await vi.advanceTimersByTimeAsync(0);
        socket().open();
        await vi.advanceTimersByTimeAsync(0);
        // Past the 20 retries a minute timeframe gets.
        for (let i = 0; i < 40; i++) {
            socket().reply('bars', { error: 'history-loading', message: 'downloading' }, false);
            await vi.advanceTimersByTimeAsync(600);
        }
        socket().reply('bars', [[0, 1, 1, 1, 1, 1]]);
        expect(await bars).toHaveLength(1);
        p.dispose();
    });

    it('builds timeframes the terminal lacks from a dividing native timeframe', async () => {
        const { p, socket } = provider();
        const bars = p.getBars('EURUSD', '45', { limit: 1 });
        await flush();
        socket().open();
        await flush();
        expect(socket().sent[0]).toMatchObject({ op: 'bars', tf: '15', limit: 6 });
        socket().reply('bars', [0, 15, 30, 45, 60, 75].map((m) => [m * MIN, 1, 2, 0, 1, 1]));
        expect((await bars).map((b) => b.time)).toEqual([45 * MIN]);
        p.dispose();
    });

    it('asks for a minute-timeframe window as the bars from its start, and cuts the answer at its end', async () => {
        // A window before the terminal's oldest bar would hold the bridge for seconds; one from its start answers at once.
        const { p, socket } = provider();
        const bars = p.getBars('NAS100', '5', { from: 60 * MIN, to: 75 * MIN - 1 });
        await flush();
        socket().open();
        await flush();
        const sent = lastSent(socket())!;
        expect(sent).toMatchObject({ op: 'bars', tf: '5', from: 60 * MIN, limit: 4 });
        expect(sent.to).toBeUndefined();
        socket().reply('bars', [60, 65, 70, 75].map((m) => [m * MIN, 1, 2, 0, 1, 1]));
        expect((await bars).map((b) => b.time)).toEqual([60 * MIN, 65 * MIN, 70 * MIN]);

        const daily = p.getBars('NAS100', 'D', { from: 60 * MIN, to: 75 * MIN });
        await flush();
        expect(lastSent(socket())).toMatchObject({ tf: 'D', from: 60 * MIN, to: 75 * MIN });
        socket().reply('bars', []);
        await daily;
        p.dispose();
    });

    it('pages forward through a window longer than one request serves', async () => {
        // The bridge answers one request with at most its own bar cap, the newest bars: a 5-year 5m range needs pages.
        const { p, socket } = provider();
        const to = 25_000 * 5 * MIN;
        const bars = p.getBars('NAS100', '5', { from: 5 * MIN, to });
        await flush();
        socket().open();
        const pages: number[] = [];
        for (;;) {
            await flush();
            const sent = lastSent(socket())!;
            if (pages.includes(sent.from as number)) break;
            pages.push(sent.from as number);
            expect(sent).toMatchObject({ op: 'bars', tf: '5', limit: 10_000 });
            expect(sent.to).toBeUndefined();
            // Bars run to 2,000 past `to`, as the terminal holds bars up to now.
            const first = Math.ceil((sent.from as number) / (5 * MIN));
            const n = Math.min(10_000, 27_000 - first + 1);
            socket().reply('bars', Array.from({ length: n }, (_, i) => [(first + i) * 5 * MIN, 1, 2, 0, 1, 1]));
            if (n < 10_000 || (first + n - 1) * 5 * MIN >= to) break;
        }
        const got = await bars;
        expect(pages).toEqual([5 * MIN, 10_000 * 5 * MIN + 1, 20_000 * 5 * MIN + 1]);
        expect(got.length).toBe(25_000);
        expect(got[0]!.time).toBe(5 * MIN);
        expect(got[got.length - 1]!.time).toBe(to);
        p.dispose();
    });

    it('asks the bridge for second bars as they are, and names the bridge update an older one needs', async () => {
        const { p, socket } = provider();
        const bars = p.getBars('NAS100', '15s', { from: 60_000, to: 120_000 });
        await flush();
        socket().open();
        await flush();
        expect(lastSent(socket())).toMatchObject({ op: 'bars', tf: '15S', from: 60_000, to: 120_000 });
        socket().reply('bars', [[60_000, 1, 2, 0, 1, 3], [75_000, 1, 2, 0, 1, 2]]);
        expect((await bars).map((b) => b.time)).toEqual([60_000, 75_000]);

        const old = p.getBars('NAS100', '30S', { limit: 10 });
        await flush();
        socket().reply('bars', { error: 'unsupported-timeframe', message: '30S' }, false);
        await expect(old).rejects.toMatchObject({ code: 'unsupported-timeframe', message: expect.stringContaining('ZentraBridge 1.14') });
        p.dispose();
    });

    it('surfaces terminal errors with their code, and an unknown symbol has no info', async () => {
        const { p, socket } = provider();
        const bars = p.getBars('NOPE', '60', { limit: 1 });
        const info = p.getSymbolInfo('NOPE');
        await flush();
        socket().open();
        await flush();
        socket().reply('bars', { error: 'unknown-symbol', message: 'NOPE' }, false);
        socket().reply('info', { error: 'unknown-symbol', message: 'NOPE' }, false);
        await expect(bars).rejects.toMatchObject({ code: 'unknown-symbol' });
        expect(await info).toBeUndefined();
        p.dispose();
    });

    it('fails with terminal-offline when no terminal connects in time', async () => {
        vi.useFakeTimers();
        const { p, socket } = provider({ terminalWaitMs: 1_000 });
        const bars = p.getBars('EURUSD', '60', { limit: 1 });
        const settled = expect(bars).rejects.toBeInstanceOf(Mt5Error);
        await vi.advanceTimersByTimeAsync(0);
        socket().open(false);
        await vi.advanceTimersByTimeAsync(1_000);
        await settled;
        await expect(bars).rejects.toMatchObject({ code: 'terminal-offline' });
        p.dispose();
    });

    it('maps symbol info, using the tick size for precision', async () => {
        const { p, socket } = provider();
        const info = p.getSymbolInfo('USDJPY');
        await flush();
        socket().open();
        await flush();
        socket().reply('info', { ticker: 'USDJPY', description: 'US Dollar vs Japanese Yen', type: 'forex', digits: 3, tickSize: 0.001, currencyBase: 'USD', currencyProfit: 'JPY' });
        expect(await info).toMatchObject({ ticker: 'USDJPY', tickerid: 'MT5:USDJPY', type: 'forex', mintick: 0.001, pricescale: 1000, basecurrency: 'USD', currency: 'JPY' });
        p.dispose();
    });

    it('passes the spread on, so the chart can place the ask line', async () => {
        const { p, socket } = provider();
        const info = p.getSymbolInfo('EURUSD');
        await flush();
        socket().open();
        await flush();
        socket().reply('info', { ticker: 'EURUSD', digits: 5, tickSize: 0.00001, spread: 0.00012 });
        expect(await info).toMatchObject({ spread: 0.00012 });
        p.dispose();
    });

    it('lists symbols and resolves bare tickers through the registry in the terminal’s spelling', async () => {
        const { p, socket } = provider();
        const registry = new ProviderRegistry();
        const settled = registry.register('mt5', p);
        await flush();
        socket().open();
        await flush();
        socket().reply('symbols', [{ ticker: 'XAUUSD', description: 'Gold vs US Dollar', type: 'commodity', path: 'Metals\\XAUUSD' }]);
        await settled;
        expect(registry.resolve('xauusd')).toEqual({ provider: 'mt5', ticker: 'xauusd' });
        const pending = p.getBars('xauusd', '60', { limit: 1 }).catch((err: Mt5Error) => err.code);
        await flush();
        expect(lastSent(socket())).toMatchObject({ op: 'bars', symbol: 'XAUUSD' });
        p.dispose();
        expect(await pending).toBe('disposed');
    });
});

describe('Mt5Provider.subscribe', () => {
    it('streams one subscription per symbol and timeframe, and drops it after the last listener', async () => {
        const { p, socket } = provider();
        const a: OHLCV[] = [];
        const b: OHLCV[] = [];
        const offA = p.subscribe('EURUSD', '1m', (bar) => a.push(bar));
        const offB = p.subscribe('EURUSD', '1', (bar) => b.push(bar));
        socket().open();
        expect(socket().sent.filter((m) => m.op === 'subscribe')).toEqual([{ op: 'subscribe', symbol: 'EURUSD', tf: '1' }]);
        socket().push({ ev: 'bar', symbol: 'EURUSD', tf: '1', bar: [MIN, 1, 2, 0.5, 1.5, 3] });
        socket().push({ ev: 'bar', symbol: 'GBPUSD', tf: '1', bar: [MIN, 9, 9, 9, 9, 9] });
        expect(a).toEqual([{ time: MIN, open: 1, high: 2, low: 0.5, close: 1.5, volume: 3 }]);
        expect(b).toEqual(a);
        offA();
        expect(socket().sent.some((m) => m.op === 'unsubscribe')).toBe(false);
        offB();
        expect(lastSent(socket())).toEqual({ op: 'unsubscribe', symbol: 'EURUSD', tf: '1' });
        p.dispose();
    });

    it('polls a built timeframe with the bucket that just closed as well as the forming one', async () => {
        vi.useFakeTimers();
        const { p, socket } = provider();
        const seen: OHLCV[] = [];
        p.subscribe('EURUSD', '45', (bar) => seen.push(bar));
        await vi.advanceTimersByTimeAsync(1_000); // the first poll connects
        socket().open();
        await vi.advanceTimersByTimeAsync(0);
        expect(lastSent(socket())).toMatchObject({ op: 'bars', tf: '15', limit: 9 });
        socket().reply('bars', [0, 15, 30, 45, 60, 75, 90, 105, 120].map((m) => [m * MIN, 1, 2, 0, 1, 1]));
        await vi.advanceTimersByTimeAsync(0);
        expect(seen.map((b) => b.time)).toEqual([45 * MIN, 90 * MIN]);
        expect(seen[0]!.volume).toBe(3); // the closed bucket carries all its trades
        p.dispose();
        vi.useRealTimers();
    });

    it('resubscribes after the bridge connection drops and comes back', async () => {
        vi.useFakeTimers();
        const { p, socket } = provider();
        const statuses: boolean[] = [];
        p.onStatusChange((s) => statuses.push(s.terminal));
        p.subscribe('EURUSD', '60', () => {});
        const first = socket();
        first.open();
        first.close();
        await vi.advanceTimersByTimeAsync(1_000);
        const second = socket();
        expect(second).not.toBe(first);
        second.open();
        expect(second.sent).toEqual([{ op: 'subscribe', symbol: 'EURUSD', tf: '60' }]);
        expect(statuses).toEqual([true, false, true]);
        p.dispose();
        vi.useRealTimers();
    });
});

describe('Mt5Provider account switches', () => {
    it('reports a login to another account once, and re-reads the symbol list for it', async () => {
        const { p, socket } = provider();
        const switches: Array<number | undefined> = [];
        p.onAccountChange((status) => switches.push(status.login));
        const ws = socket();
        ws.readyState = 1;
        ws.onopen?.({} as Event);
        ws.push({ ev: 'status', terminal: true, hello: { server: 'Broker-Demo', login: 111, connected: true } });
        const first = p.listSymbols();
        await flush();
        ws.reply('symbols', [{ ticker: 'EURUSD' }]);
        await first;
        // The same account again (a reconnect) and a hello sent mid-login are not switches.
        ws.push({ ev: 'status', terminal: false });
        ws.push({ ev: 'status', terminal: true, hello: { server: 'Broker-Demo', login: 111, connected: true } });
        ws.push({ ev: 'status', terminal: true, hello: { server: 'Other-Live', login: 222, connected: false } });
        expect(switches).toEqual([]);
        ws.push({ ev: 'status', terminal: true, hello: { server: 'Other-Live', login: 222, connected: true } });
        expect(switches).toEqual([222]);
        const second = p.listSymbols();
        await flush();
        expect(lastSent(ws)).toMatchObject({ op: 'symbols' });
        ws.reply('symbols', [{ ticker: 'EURUSD.m' }]);
        expect((await second).map((s) => s.ticker)).toEqual(['EURUSD.m']);
        p.dispose();
    });
});
