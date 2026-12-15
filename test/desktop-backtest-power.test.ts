import { afterEach, describe, expect, it, vi } from 'vitest';
import { createBacktestRunner, createBacktestWorkerHandler, type BacktestWorkerReply, type SweepRequest } from '../desktop/algo/backtest-runner';
import { fallbackSpec } from '../desktop/indicators/script/engine';
import type { OHLCV } from '../src/plugin';

const SRC = `
strategy('MA cross', { overlay: true, volume: 0.1 });
const fast = ta.ema(close, input('fast', 5, { min: 1 }));
const slow = ta.ema(close, input('slow', 12, { min: 1 }));
target(close.map((_, i) => (fast[i] > slow[i] ? 1 : -1)));
`;

/** Runs the worker's handler in this thread, replying a microtask later as a real worker would. */
class InlineWorker {
    onmessage: ((e: { data: BacktestWorkerReply }) => void) | null = null;
    onerror: ((e: unknown) => void) | null = null;
    private handle = createBacktestWorkerHandler((msg) => queueMicrotask(() => this.onmessage?.({ data: msg })));
    postMessage(req: unknown): void {
        queueMicrotask(() => void this.handle(req as Parameters<typeof this.handle>[0]));
    }
    terminate(): void {}
}

function request(): SweepRequest {
    const start = Date.UTC(2026, 0, 1);
    const bars: OHLCV[] = Array.from({ length: 120 }, (_, i) => {
        const p = 1.1 + Math.sin(i / 6) * 0.01;
        return { time: start + i * 3_600_000, open: p, high: p + 0.002, low: p - 0.002, close: p, volume: 1 };
    });
    return {
        source: SRC, name: 'MA cross', barsKey: 'k', bars, combos: [{ fast: 5, slow: 12 }, { fast: 3, slow: 20 }],
        spec: fallbackSpec('EURUSD', bars), propValues: {}, start: bars[20]!.time, symbol: 'EURUSD', rankBy: 'net', curvePoints: 20,
    };
}

describe('backtest sweeps and power saving', () => {
    afterEach(() => {
        vi.useRealTimers();
        vi.unstubAllGlobals();
    });

    it('holds efficiency mode across back-to-back sweeps and releases it after the last one', async () => {
        vi.useFakeTimers();
        const calls: boolean[] = [];
        vi.stubGlobal('Worker', InlineWorker);
        vi.stubGlobal('__TAURI__', { core: { invoke: async (cmd: string, args: { on: boolean }) => void (cmd === 'power_saving' && calls.push(args.on)) } });
        const runner = createBacktestRunner();

        await runner.sweep(request());
        await runner.sweep(request());
        expect(calls).toEqual([true, true]);
        vi.advanceTimersByTime(999);
        expect(calls).toEqual([true, true]);
        vi.advanceTimersByTime(1);
        expect(calls).toEqual([true, true, false]);
        runner.destroy();
    });
});
