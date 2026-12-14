import { describe, expect, it, vi } from 'vitest';
import { Mt5Error } from '../src/data/providers/mt5';
import { createAlgoRunner, liveErrorAction, MAX_TRADE_FAILURES, type LiveStrategy } from '../desktop/algo/runner';
import type { OHLCV } from '../src/plugin';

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

const strategy: LiveStrategy = { id: 's1', name: 'MA cross', source: 'strategy("x"); target([]);', symbol: 'EURUSD', timeframe: '60', magic: 770_000, inputs: {} };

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
