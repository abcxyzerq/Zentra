// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { handleRequest } from '../desktop/agent/bridge';
import { createBacktestTools } from '../desktop/agent/tools-backtest';
import { createBacktestRunner, createBacktestWorkerHandler, type BacktestWorkerReply } from '../desktop/algo/backtest-runner';
import { createScriptStore } from '../desktop/shell/script-store';
import type { ToolEnv } from '../desktop/agent/types';
import type { OHLCV } from '../src/plugin';

const SRC = `
strategy('MA cross', { overlay: true, volume: 0.1 });
const fast = ta.ema(close, input('fast', 5, { min: 1 }));
const slow = ta.ema(close, input('slow', 12, { min: 1 }));
target(close.map((_, i) => (fast[i] > slow[i] ? 1 : -1)));
`;

/** Runs the worker's handler in this thread, replying a microtask later as a real worker would. */
class InlineWorker {
    static spawned = 0;
    onmessage: ((e: { data: BacktestWorkerReply }) => void) | null = null;
    onerror: ((e: unknown) => void) | null = null;
    private handle = createBacktestWorkerHandler((msg) => queueMicrotask(() => this.onmessage?.({ data: msg })));
    constructor() {
        InlineWorker.spawned += 1;
    }
    postMessage(req: unknown): void {
        queueMicrotask(() => void this.handle(req as Parameters<typeof this.handle>[0]));
    }
    terminate(): void {}
}

const H = 3_600_000;
const bars: OHLCV[] = Array.from({ length: 600 }, (_, i) => {
    const p = 1.1 + Math.sin(i / 6) * 0.01;
    return { time: i * H, open: p, high: p + 0.002, low: p - 0.002, close: p, volume: 1 };
});

function harness() {
    vi.stubGlobal('Worker', InlineWorker);
    vi.spyOn(navigator, 'hardwareConcurrency', 'get').mockReturnValue(24);
    InlineWorker.spawned = 0;
    const scripts = createScriptStore();
    scripts.save({ id: 's1', name: 'MA cross', source: SRC }, 'agent');
    const getBars = async (_t: string, _tf: string, o: { from: number; to: number }) => bars.filter((b) => b.time >= o.from && b.time <= o.to);
    const chart = {
        market: { symbol: 'EURUSD', timeframe: '60', bars: 200 },
        data: { resolve: () => ({ provider: 'p', ticker: 'EURUSD' }), providerInstance: () => ({ getBars }) },
        indicators: () => [],
    };
    const cell = { id: 'c1', chart };
    const workspace = { cell: (id: string) => (id === 'c1' ? cell : undefined), active: cell };
    const env = { tabs: () => [{ id: 'a', workspace }], front: () => ({ id: 'a', workspace }), scripts, recordCall: () => undefined } as unknown as ToolEnv;
    const sweeper = createBacktestRunner();
    const tools = createBacktestTools({ run: vi.fn() } as never, sweeper);
    const call = async (args: Record<string, unknown>) => {
        const r = (await handleRequest(tools, env, 'tools/call', { name: 'backtest_sweep', arguments: args })) as { content: Array<{ text: string }>; isError?: boolean };
        return { r, json: () => JSON.parse(r.content[0]!.text) };
    };
    return { call, sweeper };
}

describe('backtest_sweep tool', () => {
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it('tests every combination on several workers and returns the top runs ranked', async () => {
        const h = harness();
        const range = { from: 100 * H, to: 590 * H };
        const out = (await h.call({ id: 's1', ...range, axes: [{ key: 'fast', from: 3, to: 7, step: 1 }, { key: 'slow', values: [12, 20] }], top: 4 })).json();
        expect(out.combinations).toBe(10);
        expect(out.tested).toBe(10);
        expect(out.workers).toBeGreaterThan(1);
        expect(InlineWorker.spawned).toBeGreaterThan(1);
        expect(out.runs).toHaveLength(4);
        const nets = out.runs.map((r: { net: number }) => r.net);
        expect(nets).toEqual([...nets].sort((a, b) => b - a));
        expect(out.best.inputs).toEqual(out.runs[0].inputs);
        expect(out.best.stats.trades).toBeGreaterThan(0);
        h.sweeper.destroy();
    });

    it('checks the axes against the script inputs', async () => {
        const h = harness();
        const nope = await h.call({ id: 's1', axes: [{ key: 'nope', values: [1] }] });
        expect(nope.r.isError).toBe(true);
        expect(nope.r.content[0]!.text).toContain('fast, slow');
        expect((await h.call({ id: 's1', axes: [{ key: 'fast', from: 1, to: 5, step: 0 }] })).r.isError).toBe(true);
        expect((await h.call({ id: 's1', axes: [] })).r.isError).toBe(true);
        h.sweeper.destroy();
    });
});
