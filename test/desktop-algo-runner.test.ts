import { describe, expect, it, vi } from 'vitest';
import { Mt5Error } from '../src/data/providers/mt5';
import { createAlgoRunner, liveErrorAction, MAX_TRADE_FAILURES, type LiveStrategy } from '../desktop/algo/runner';
import type { OHLCV } from '../src/plugin';

const script = vi.hoisted(() => ({ target: null as unknown }));
vi.mock('../desktop/indicators/script/engine', () => ({
    createScriptRunner: () => ({ run: () => Promise.resolve({ target: script.target }), destroy() {} }),
}));

describe('live error policy', () => {
    it('stops on script errors and on refusals only the user can fix', () => {
        expect(liveErrorAction(new Error('Line 3: x is not defined'), 0)).toBe('stop');
        for (const code of ['bad-magic', 'too-large', 'trading-off', 'symbol-busy', 'unknown-symbol', 'bad-side', 'bad-volume', 'unknown-op', 'unsupported-timeframe']) {
            expect(liveErrorAction(new Mt5Error(code, code), 1)).toBe('stop');
        }
    });

    it('waits out the connection', () => {
        for (const code of ['timeout', 'bridge-offline', 'terminal-offline', 'disposed', 'history-loading']) {
            expect(liveErrorAction(new Mt5Error(code, code), 0)).toBe('wait');
        }
    });

    it('retries broker refusals and unknown codes until the limit', () => {
        for (const code of ['trade-failed', 'error', 'something-new']) {
            expect(liveErrorAction(new Mt5Error(code, code), MAX_TRADE_FAILURES - 1)).toBe('retry');
            expect(liveErrorAction(new Mt5Error(code, code), MAX_TRADE_FAILURES)).toBe('stop');
        }
    });
});

const strategy: LiveStrategy = { key: 's1', since: 0, id: 's1', name: 'MA cross', source: 'strategy("x"); target([]);', symbol: 'EURUSD', timeframe: '60', magic: 770_000, inputs: {} };

/** A provider whose bar requests fail with `errors`, in turn; `push` delivers a live bar. */
function fakeProvider(errors: Error[]) {
    let onBar: (bar: OHLCV) => void = () => {};
    const provider = {
        call: vi.fn(),
        getBars: vi.fn(() => Promise.reject(errors.shift() ?? new Error('no more errors'))),
        subscribe: (_s: string, _tf: string, cb: (bar: OHLCV) => void) => {
            onBar = cb;
            return () => {};
        },
        onStatusChange: (cb: (s: { bridge: boolean; terminal: boolean }) => void) => {
            cb({ bridge: true, terminal: true });
            return () => {};
        },
    };
    const push = async (time: number) => {
        onBar({ time, open: 1, high: 1, low: 1, close: 1, volume: 0 });
        await new Promise((r) => setTimeout(r, 0));
    };
    return { provider, push };
}

describe('algo runner', () => {
    it('keeps a strategy through connection errors and stops it after repeated broker refusals', async () => {
        const failed = () => new Mt5Error('trade-failed', 'Market is closed');
        const { provider, push } = fakeProvider([new Mt5Error('timeout', 'slow'), failed(), failed(), new Mt5Error('terminal-offline', 'gone'), failed()]);
        const stopped = vi.fn();
        const runner = createAlgoRunner(provider as never, stopped);
        runner.start(strategy);
        await push(1); // timeout: waits
        await push(2); // refusal 1
        await push(3); // refusal 2
        await push(4); // offline: neither counts nor resets
        expect(runner.list()).toHaveLength(1);
        expect(runner.list()[0]!.error).toBe('gone');
        expect(stopped).not.toHaveBeenCalled();
        await push(5); // refusal 3
        expect(runner.list()).toHaveLength(0);
        expect(stopped).toHaveBeenCalledWith(expect.objectContaining({ strategy }), 'Market is closed');
    });

    it('reruns at once with new inputs or code, and keeps the market and magic', async () => {
        const { provider, push } = fakeProvider([new Mt5Error('timeout', 'slow'), new Mt5Error('timeout', 'slow')]);
        const runner = createAlgoRunner(provider as never);
        runner.start(strategy);
        await push(1);
        expect(provider.getBars).toHaveBeenCalledTimes(1);
        runner.update('s1', { inputs: { fast: 5 }, source: 'strategy("y"); target([]);' });
        await new Promise((r) => setTimeout(r, 0));
        expect(provider.getBars).toHaveBeenCalledTimes(2);
        expect(runner.list()[0]!.strategy).toEqual({ ...strategy, inputs: { fast: 5 }, source: 'strategy("y"); target([]);' });
        runner.update('missing', { inputs: {} });
        expect(runner.list()).toHaveLength(1);
    });

    it('stops at once on a refusal the user must fix', async () => {
        const { provider, push } = fakeProvider([new Mt5Error('bad-magic', 'Magic 5 is outside 770000 to 779999')]);
        const stopped = vi.fn();
        const runner = createAlgoRunner(provider as never, stopped);
        runner.start(strategy);
        await push(1);
        expect(runner.list()).toHaveLength(0);
        expect(stopped).toHaveBeenCalledOnce();
    });
});

describe('runs per link', () => {
    const bars = [1, 2].map((time) => ({ time, open: 1, high: 1, low: 1, close: 1, volume: 0 }));
    const tradingProvider = () => {
        const { provider, push } = fakeProvider([]);
        provider.getBars = vi.fn(() => Promise.resolve(bars)) as never;
        provider.call.mockResolvedValue(undefined);
        return { provider, push };
    };

    it('runs two links of one strategy side by side', () => {
        const { provider } = fakeProvider([]);
        const runner = createAlgoRunner(provider as never);
        runner.start({ ...strategy, key: 'a' });
        runner.start({ ...strategy, key: 'b', symbol: 'GBPUSD', magic: 770_001 });
        expect(runner.list().map((l) => l.strategy.key)).toEqual(['a', 'b']);
        runner.stop('a');
        expect(runner.list().map((l) => l.strategy.key)).toEqual(['b']);
    });

    it('loads runs saved before links under the strategy id', () => {
        const store = new Map<string, string>([['zentra.algo.live', JSON.stringify([{ id: 's9', name: 'Old', source: 'x', symbol: 'EURUSD', timeframe: '60', magic: 770_009, inputs: {} }])]]);
        vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) });
        try {
            const { provider } = fakeProvider([]);
            const [run] = createAlgoRunner(provider as never).list();
            expect(run!.strategy.key).toBe('s9');
            expect(typeof run!.strategy.since).toBe('number');
        } finally {
            vi.unstubAllGlobals();
        }
    });

    it('sizes a new signal once and sends the pyramiding', async () => {
        script.target = { signal: [1, null], volume: [0.1, 0.1], sl: [null, null], tp: [null, null], sized: false };
        const { provider, push } = tradingProvider();
        const sizer = vi.fn(() => Promise.resolve(0.3));
        const runner = createAlgoRunner(provider as never, undefined, sizer);
        runner.start({ ...strategy, sizing: { size: 1, sizing: 'risk', pyramiding: 2, fromScript: false } });
        await push(3);
        await push(4);
        expect(sizer).toHaveBeenCalledOnce();
        expect(provider.call).toHaveBeenLastCalledWith('target', expect.objectContaining({ side: 'long', volume: 0.3, pyramiding: 2, entry: 1 }));
    });

    it('keeps the script volume when sizing from the script', async () => {
        script.target = { signal: [1, null], volume: [0.2, 0.2], sl: [null, null], tp: [null, null], sized: false };
        const { provider, push } = tradingProvider();
        const sizer = vi.fn(() => Promise.resolve(0.3));
        const runner = createAlgoRunner(provider as never, undefined, sizer);
        runner.start({ ...strategy, sizing: { size: 1, sizing: 'lots', pyramiding: 1, fromScript: true } });
        await push(3);
        expect(sizer).not.toHaveBeenCalled();
        expect(provider.call).toHaveBeenLastCalledWith('target', expect.objectContaining({ volume: 0.2, pyramiding: 1 }));
    });

    it('stops with the sizing error as its reason', async () => {
        script.target = { signal: [1, null], volume: [0.1, 0.1], sl: [null, null], tp: [null, null], sized: false };
        const { provider, push } = tradingProvider();
        const stopped = vi.fn();
        const runner = createAlgoRunner(provider as never, stopped, () => Promise.reject(new Error('% risk sizing needs a stop loss: give target() an sl.')));
        runner.start({ ...strategy, sizing: { size: 1, sizing: 'risk', pyramiding: 1, fromScript: false } });
        await push(3);
        expect(runner.list()).toHaveLength(0);
        expect(stopped).toHaveBeenCalledWith(expect.anything(), '% risk sizing needs a stop loss: give target() an sl.');
    });
});
