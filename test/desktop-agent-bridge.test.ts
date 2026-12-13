// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { handleRequest, installAgentBridge, validateParams } from '../desktop/agent/bridge';
import type { AgentTool, JsonSchema, ToolEnv } from '../desktop/agent/types';

const schema: JsonSchema = {
    type: 'object',
    properties: { symbol: { type: 'string' }, limit: { type: 'integer' }, flag: { type: 'boolean' }, any: { type: ['string', 'number'] } },
    required: ['symbol'],
};
const recordCall = vi.fn();
const env = { recordCall } as unknown as ToolEnv;
const tool = (name: string, run: AgentTool['run'], extra: Partial<AgentTool> = {}): AgentTool => ({
    name,
    description: `${name} tool`,
    inputSchema: schema,
    run,
    ...extra,
});
const call = (tools: AgentTool[], name: string, args?: Record<string, unknown>) =>
    handleRequest(tools, env, 'tools/call', { name, arguments: args });

afterEach(() => {
    recordCall.mockClear();
    delete (globalThis as { __TAURI__?: unknown }).__TAURI__;
});

describe('validateParams', () => {
    it('reports a missing required parameter', () => {
        expect(validateParams(schema, {})).toBe('missing required parameter: symbol');
    });
    it('reports a wrong type', () => {
        expect(validateParams(schema, { symbol: 'A', limit: 1.5 })).toBe('parameter limit must be integer');
        expect(validateParams(schema, { symbol: 'A', flag: 'yes' })).toBe('parameter flag must be boolean');
        expect(validateParams(schema, { symbol: 'A', any: true })).toBe('parameter any must be string or number');
    });
    it('ignores unknown keys and accepts valid input', () => {
        expect(validateParams(schema, { symbol: 'A', limit: 2, extra: 1 })).toBeNull();
    });
    it('rejects non-object params', () => {
        expect(validateParams(schema, [])).toBe('arguments must be an object');
    });
});

describe('handleRequest', () => {
    it('lists tools without run', async () => {
        const out = await handleRequest([tool('a', async () => 1)], env, 'tools/list', undefined);
        expect(out).toEqual({ tools: [{ name: 'a', description: 'a tool', inputSchema: schema }] });
    });
    it('throws for an unknown tool and method', async () => {
        await expect(call([], 'x')).rejects.toThrow('unknown tool: x');
        await expect(handleRequest([], env, 'nope', {})).rejects.toThrow('unknown method: nope');
    });
    it('wraps results and errors, and records the call', async () => {
        const tools = [
            tool('ok', async () => ({ n: 1 })),
            tool('raw', async () => ({ content: [{ type: 'text', text: 'hi' }] })),
            tool('boom', async () => {
                throw new Error('bad');
            }),
        ];
        expect(await call(tools, 'ok', { symbol: 'A' })).toEqual({ content: [{ type: 'text', text: '{"n":1}' }] });
        expect(await call(tools, 'raw', { symbol: 'A' })).toEqual({ content: [{ type: 'text', text: 'hi' }] });
        expect(await call(tools, 'boom', { symbol: 'A' })).toEqual({ content: [{ type: 'text', text: 'bad' }], isError: true });
        expect(await call(tools, 'ok', {})).toEqual({
            content: [{ type: 'text', text: 'missing required parameter: symbol' }],
            isError: true,
        });
        expect(recordCall.mock.calls.map((c) => c[0])).toEqual(['ok', 'raw', 'boom', 'ok']);
    });
    it('runs mutating tools one at a time, without blocking readers', async () => {
        const order: string[] = [];
        let release!: () => void;
        const gate = new Promise<void>((r) => (release = r));
        const tools = [
            tool('m1', async () => { await gate; order.push('m1'); }, { mutates: true }),
            tool('m2', async () => { order.push('m2'); }, { mutates: true }),
            tool('r', async () => { order.push('r'); }),
        ];
        const p1 = call(tools, 'm1', { symbol: 'A' });
        const p2 = call(tools, 'm2', { symbol: 'A' });
        await call(tools, 'r', { symbol: 'A' });
        expect(order).toEqual(['r']);
        release();
        await Promise.all([p1, p2]);
        expect(order).toEqual(['r', 'm1', 'm2']);
    });
});

describe('hung tools', () => {
    it('times out a mutating tool; a later arrival still runs, one past its own budget does not', async () => {
        vi.useFakeTimers();
        try {
            const late = vi.fn(async () => 'ok');
            const stale = vi.fn(async () => 'stale');
            const tools = [
                tool('hang', () => new Promise(() => {}), { mutates: true }),
                tool('stale', stale, { mutates: true }),
                tool('late', late, { mutates: true }),
            ];
            const p1 = call(tools, 'hang', { symbol: 'A' });
            const p2 = call(tools, 'stale', { symbol: 'A' });
            await vi.advanceTimersByTimeAsync(10_000);
            const p3 = call(tools, 'late', { symbol: 'A' });
            await vi.advanceTimersByTimeAsync(20_000);
            const timedOut = { content: [{ type: 'text', text: 'Zentra did not answer in time' }], isError: true };
            expect(await p1).toEqual(timedOut);
            expect(await p2).toEqual(timedOut);
            expect(stale).not.toHaveBeenCalled();
            expect(await p3).toEqual({ content: [{ type: 'text', text: '"ok"' }] });
        } finally {
            vi.useRealTimers();
        }
    });
});

describe('installAgentBridge', () => {
    it('is a no-op without a Tauri bridge', () => {
        expect(typeof installAgentBridge([], env)).toBe('function');
    });
    it('answers requests through agent_reply', async () => {
        let handler!: (e: { payload: unknown }) => void;
        const unlisten = vi.fn();
        const invoke = vi.fn(async () => undefined);
        (globalThis as { __TAURI__?: unknown }).__TAURI__ = {
            core: { invoke },
            event: { listen: vi.fn(async (_n: string, h: typeof handler) => ((handler = h), unlisten)) },
        };
        const stop = installAgentBridge([tool('a', async () => 1)], env);
        await vi.waitFor(() => expect(handler).toBeDefined());
        handler({ payload: { id: 1, method: 'tools/list', params: {} } });
        handler({ payload: { id: 2, method: 'tools/call', params: { name: 'zzz' } } });
        await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(2));
        expect(invoke).toHaveBeenCalledWith('agent_reply', { id: 1, result: { tools: expect.any(Array) } });
        expect(invoke).toHaveBeenCalledWith('agent_reply', { id: 2, error: 'unknown tool: zzz' });
        stop();
        await vi.waitFor(() => expect(unlisten).toHaveBeenCalled());
    });
    it('refuses queued mutations once the bridge is stopped', async () => {
        let handler!: (e: { payload: unknown }) => void;
        const invoke = vi.fn(async () => undefined);
        (globalThis as { __TAURI__?: unknown }).__TAURI__ = {
            core: { invoke },
            event: { listen: vi.fn(async (_n: string, h: typeof handler) => ((handler = h), vi.fn())) },
        };
        let release!: () => void;
        const gate = new Promise<void>((r) => (release = r));
        const queued = vi.fn(async () => 'ran');
        const stop = installAgentBridge([tool('slow', () => gate, { mutates: true }), tool('queued', queued, { mutates: true })], env);
        await vi.waitFor(() => expect(handler).toBeDefined());
        handler({ payload: { id: 1, method: 'tools/call', params: { name: 'slow', arguments: { symbol: 'A' } } } });
        handler({ payload: { id: 2, method: 'tools/call', params: { name: 'queued', arguments: { symbol: 'A' } } } });
        stop();
        release();
        await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(2));
        expect(queued).not.toHaveBeenCalled();
        expect(invoke).toHaveBeenCalledWith('agent_reply', { id: 2, result: { content: [{ type: 'text', text: 'agent bridge turned off' }], isError: true } });
    });
});
