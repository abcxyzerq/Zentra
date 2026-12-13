// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { handleRequest } from '../desktop/agent/bridge';
import { createBacktestTools } from '../desktop/agent/tools-backtest';
import { createScriptStore, scriptIndicatorId } from '../desktop/shell/script-store';
import type { ScriptResult, ScriptTarget } from '../desktop/indicators/script/runtime';
import type { OHLCV } from '../src/plugin';
import type { ToolEnv } from '../desktop/agent/types';

beforeEach(() => localStorage.clear());

const H = 3_600_000;
const N = 1500;
const bars: OHLCV[] = Array.from({ length: N }, (_, i) => {
    const p = 1.1 + Math.sin(i / 3) * 0.01;
    return { time: i * H, open: p, high: p + 0.001, low: p - 0.001, close: p + 0.0005, volume: 1 };
});
// Flips every bar: many trades.
const target: ScriptTarget = { signal: bars.map((_, i) => (i % 2 ? 1 : -1)), volume: bars.map(() => 0.1), sl: bars.map(() => 0), tp: bars.map(() => 0) };
const ok = { target, strategy: { volume: 0.1 } } as unknown as ScriptResult;

const harness = (run: (src: string, b: OHLCV[], inputs: Record<string, unknown>) => Promise<ScriptResult> = async () => ok) => {
    const scripts = createScriptStore();
    const getBars = vi.fn(async (_t: string, _tf: string, o: { from: number; to: number }) => bars.filter((b) => b.time >= o.from && b.time <= o.to));
    const handle = { id: '', inputValues: () => ({ len: 5 }), propValues: () => ({ initial_capital: 5000 }) };
    const chart = {
        market: { symbol: 'EURUSD', timeframe: '60', bars: 200 },
        data: { resolve: () => ({ provider: 'p', ticker: 'EURUSD' }), providerInstance: () => ({ getBars }) },
        indicators: () => [handle],
    };
    const cell = { id: 'c1', chart };
    const workspace = { cell: (id: string) => (id === 'c1' ? cell : undefined), active: cell };
    const env = { tabs: () => [{ id: 'a', workspace }], front: () => ({ id: 'a', workspace }), scripts, recordCall: () => undefined } as unknown as ToolEnv;
    const runner = { run: vi.fn(run) };
    const tools = createBacktestTools(runner as never);
    const call = async (args: Record<string, unknown>) => {
        const r = (await handleRequest(tools, env, 'tools/call', { name: 'backtest', arguments: args })) as { content: Array<{ text: string }>; isError?: boolean };
        return { r, json: () => JSON.parse(r.content[0]!.text) };
    };
    return { scripts, runner, getBars, handle, call };
};
const T = (to: number) => ({ to, from: to - 1000 * H });

describe('backtest tool', () => {
    it('runs a saved script on the active chart, defaulting to its loaded span, with the chart\'s inputs', async () => {
        const h = harness();
        h.scripts.save({ id: 's1', name: 'S', source: 'strategy("x")' }, 'agent');
        h.handle.id = scriptIndicatorId('s1');
        const to = 1400 * H;
        const { json } = await h.call({ id: 's1', to });
        const out = json();
        expect(out).toMatchObject({ tab: 'a', cell: 'c1', symbol: 'EURUSD', timeframe: '60', range: { from: (1400 - 200) * H, to } });
        expect(out.props.capital).toBe(5000);
        expect(h.runner.run.mock.calls[0]![2]).toEqual({ len: 5 });
        expect(out.stats.trades).toBeGreaterThan(0);
        expect(out.trades).toBeUndefined();
    });
    it('runs unsaved source, lets inputs and properties override, and checks the choice of id or source', async () => {
        const h = harness();
        const { json } = await h.call({ source: 'strategy("x")', ...T(1400 * H), inputs: { len: 9 }, properties: { initial_capital: 1234 } });
        expect(json().props.capital).toBe(1234);
        expect(h.runner.run.mock.calls[0]![2]).toEqual({ len: 9 });
        expect((await h.call({})).r.isError).toBe(true);
        expect((await h.call({ id: 'x', source: 'y' })).r.isError).toBe(true);
        const bad = await h.call({ source: 'y', properties: { nope: 1 } });
        expect(bad.r.isError).toBe(true);
    });
    it('includes at most 1000 trades only when asked', async () => {
        const h = harness();
        const out = (await h.call({ source: 's', trades: true, from: 100 * H, to: 1400 * H })).json();
        expect(out.stats.trades).toBeGreaterThan(1000);
        expect(out.trades).toHaveLength(1000);
        expect(out.tradesTruncated).toBe(true);
    });
    it('returns the worker timeout message as an error', async () => {
        const msg = 'The script ran longer than 20 s and was stopped. Look for an endless loop.';
        const h = harness(async () => { throw new Error(msg); });
        const { r } = await h.call({ source: 's', ...T(1400 * H) });
        expect(r.isError).toBe(true);
        expect(r.content[0]!.text).toContain(msg);
    });
});
