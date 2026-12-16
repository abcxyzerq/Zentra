// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { handleRequest } from '../desktop/agent/bridge';
import { scriptTools } from '../desktop/agent/tools-scripts';
import { createScriptStore } from '../desktop/shell/script-store';
import type { ToolEnv } from '../desktop/agent/types';

beforeEach(() => localStorage.clear());

const IND = 'return { plot: [] };';
const harness = () => {
    const scripts = createScriptStore();
    const indicators: Array<{ id: string; updateCode: ReturnType<typeof vi.fn>; on: ReturnType<typeof vi.fn> }> = [];
    const ctx = {
        chart: { indicators: () => indicators },
        addIndicator: vi.fn((e: { id: string }) => {
            indicators.push({ id: e.id, updateCode: vi.fn(async () => ({ error: null })), on: vi.fn((ev: string, cb: (a?: unknown) => void) => { if (ev === 'ready') queueMicrotask(() => cb()); return () => undefined; }) });
        }),
    };
    const cell = { id: 'c1', chart: { indicators: () => indicators, inspect: () => ({ indicators: indicators.map((i) => ({ id: i.id, title: 'T', overlay: true, native: false })) }) } };
    const workspace = { cell: (id: string) => (id === 'c1' ? cell : undefined), active: cell, setActiveCell: vi.fn(), context: () => ctx };
    const env = { tabs: () => [{ id: 'a', workspace }], front: () => ({ id: 'a', workspace }), scripts, recordCall: () => undefined } as unknown as ToolEnv;
    return { env, scripts, indicators, workspace };
};
const call = async (env: ToolEnv, name: string, args: Record<string, unknown> = {}) =>
    (await handleRequest(scriptTools, env, 'tools/call', { name, arguments: args })) as { content: Array<{ text: string }>; isError?: boolean };
const json = (r: Awaited<ReturnType<typeof call>>) => JSON.parse(r.content[0]!.text);

describe('script tools', () => {
    it('save_script without id creates an agent script and reports syntax and kind', async () => {
        const h = harness();
        const r = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        expect(r).toMatchObject({ kind: 'indicator', syntax: { ok: true } });
        expect(h.scripts.get(r.id)).toMatchObject({ name: 'A', author: 'agent' });
        const s = json(await call(h.env, 'save_script', { name: 'S', source: 'strategy("x");' }));
        expect(s.kind).toBe('strategy');
    });
    it('save_script updates an agent script in place', async () => {
        const h = harness();
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        const r = json(await call(h.env, 'save_script', { id, name: 'A', source: 'return 2;' }));
        expect(r.id).toBe(id);
        expect(h.scripts.list()).toHaveLength(1);
        expect(h.scripts.get(id)).toMatchObject({ source: 'return 2;', author: 'agent' });
    });
    it('save_script copies a user script and leaves the original', async () => {
        const h = harness();
        h.scripts.save({ id: 'u', name: 'Mine', source: 'old' });
        const r = json(await call(h.env, 'save_script', { id: 'u', source: 'new' }));
        expect(r.id).not.toBe('u');
        expect(h.scripts.get('u')).toMatchObject({ source: 'old' });
        expect(h.scripts.get('u')!.author).toBeUndefined();
        expect(h.scripts.get(r.id)).toMatchObject({ name: 'Mine (agent)', source: 'new', author: 'agent' });
    });
    it('save_script copies an agent script that has a draft and keeps the draft', async () => {
        const h = harness();
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        h.scripts.setDraft(id, 'typing');
        const r = json(await call(h.env, 'save_script', { id, source: 'new' }));
        expect(r.id).not.toBe(id);
        expect(h.scripts.get(id)!.source).toBe(IND);
        expect(h.scripts.draft(id)).toBe('typing');
    });
    it('save_script reports a syntax error and still saves', async () => {
        const h = harness();
        const r = json(await call(h.env, 'save_script', { name: 'Bad', source: 'return (;' }));
        expect(r.syntax.ok).toBe(false);
        expect(typeof r.syntax.message).toBe('string');
        expect(h.scripts.get(r.id)).toBeDefined();
    });
    it('delete_script only removes agent scripts', async () => {
        const h = harness();
        h.scripts.save({ id: 'u', name: 'Mine', source: 'x' });
        const bad = await call(h.env, 'delete_script', { id: 'u' });
        expect(bad.isError).toBe(true);
        expect(bad.content[0]!.text).toBe('only scripts an agent wrote can be deleted');
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        await call(h.env, 'delete_script', { id });
        expect(h.scripts.get(id)).toBeUndefined();
        expect(h.scripts.get('u')).toBeDefined();
    });
    it('delete_script refuses an agent script the user has a draft of', async () => {
        const h = harness();
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        h.scripts.setDraft(id, 'typing');
        const r = await call(h.env, 'delete_script', { id });
        expect(r.isError).toBe(true);
        expect(r.content[0]!.text).toBe('the user is editing this script; it cannot be deleted');
        expect(h.scripts.get(id)).toBeDefined();
        expect(h.scripts.draft(id)).toBe('typing');
    });
    it('list_scripts and read_script', async () => {
        const h = harness();
        h.scripts.save({ id: 'u', name: 'Mine', source: 'x' });
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        const list = json(await call(h.env, 'list_scripts'));
        expect(list.find((s: { id: string }) => s.id === 'u')).toMatchObject({ name: 'Mine', kind: 'indicator', author: 'user' });
        expect(list.find((s: { id: string }) => s.id === id)).toMatchObject({ author: 'agent' });
        expect(json(await call(h.env, 'read_script', { id })).source).toBe(IND);
        expect((await call(h.env, 'read_script', { id: 'zz' })).isError).toBe(true);
    });
    describe('per-session ownership', () => {
        const as = async (env: ToolEnv, session: string | undefined, name: string, args: Record<string, unknown> = {}) =>
            (await handleRequest(scriptTools, env, 'tools/call', { name, arguments: args }, session ? { session } : {})) as Awaited<ReturnType<typeof call>>;

        it('a script is mine only for the session that created it', async () => {
            const h = harness();
            const { id } = json(await as(h.env, 'A', 'save_script', { name: 'S', source: IND }));
            expect(h.scripts.get(id)!.owner).toBe('A');
            expect(json(await as(h.env, 'A', 'list_scripts'))[0].mine).toBe(true);
            expect(json(await as(h.env, 'B', 'list_scripts'))[0].mine).toBe(false);
        });
        it("save_script copies another session's script and leaves it as it is", async () => {
            const h = harness();
            const { id } = json(await as(h.env, 'A', 'save_script', { name: 'S', source: IND }));
            const r = json(await as(h.env, 'B', 'save_script', { id, source: 'return 2;' }));
            expect(r.id).not.toBe(id);
            expect(h.scripts.get(id)).toMatchObject({ source: IND, owner: 'A' });
            expect(h.scripts.get(r.id)).toMatchObject({ name: 'S (agent)', owner: 'B' });
        });
        it("delete_script refuses another session's script", async () => {
            const h = harness();
            const { id } = json(await as(h.env, 'A', 'save_script', { name: 'S', source: IND }));
            const r = await as(h.env, 'B', 'delete_script', { id });
            expect(r.isError).toBe(true);
            expect(r.content[0]!.text).toBe('another agent wrote this script; it cannot be deleted');
            await as(h.env, 'A', 'delete_script', { id });
            expect(h.scripts.get(id)).toBeUndefined();
        });
        it('an agent script without an owner stays editable by every session and keeps no owner', async () => {
            const h = harness();
            h.scripts.save({ id: 'old', name: 'Old', source: IND }, 'agent');
            expect(json(await as(h.env, 'B', 'save_script', { id: 'old', source: 'return 2;' })).id).toBe('old');
            expect(h.scripts.get('old')!.owner).toBeUndefined();
            expect(json(await as(h.env, 'C', 'list_scripts'))[0].mine).toBe(true);
        });
        it('a user script is never mine', async () => {
            const h = harness();
            h.scripts.save({ id: 'u', name: 'Mine', source: IND });
            expect(json(await as(h.env, 'A', 'list_scripts'))[0].mine).toBe(false);
            expect(json(await call(h.env, 'list_scripts'))[0].mine).toBe(false);
        });
        it('a user save clears the owner', () => {
            const h = harness();
            h.scripts.save({ id: 's', name: 'S', source: IND }, 'agent', 'A');
            h.scripts.save({ ...h.scripts.get('s')!, source: 'edited' });
            expect(h.scripts.get('s')!.owner).toBeUndefined();
        });
    });
    it('run_script adds the script to the cell and returns its indicator summary', async () => {
        const h = harness();
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        const r = json(await call(h.env, 'run_script', { id }));
        expect(r).toMatchObject({ tab: 'a', cell: 'c1', error: null, indicator: { id: `script:${id}` } });
        expect(typeof r.ms).toBe('number');
        expect(h.workspace.setActiveCell).toHaveBeenCalledWith('c1');
    });
    it('run_script reports a script error', async () => {
        const h = harness();
        const { id } = json(await call(h.env, 'save_script', { name: 'A', source: IND }));
        await call(h.env, 'run_script', { id });
        h.indicators[0]!.updateCode.mockResolvedValue({ error: new Error('boom') });
        const r = json(await call(h.env, 'run_script', { id }));
        expect(r.error).toEqual({ message: 'boom' });
    });
});

describe('save_preset', () => {
    it('saves a preset the Backtest panel lists, and refuses an indicator', async () => {
        const { listPresets } = await import('../desktop/shell/backtest-presets');
        const h = harness();
        const { id } = json(await call(h.env, 'save_script', { name: 'S', source: 'strategy("x");' }));
        const r = json(await call(h.env, 'save_preset', { id, name: ' XAU 1h ', inputs: { stopAtr: 3 }, properties: { order_size: 1, order_size_type: '% of equity' } }));
        expect(r.name).toBe('XAU 1h');
        const [p] = listPresets(id);
        expect(p).toMatchObject({ name: 'XAU 1h', inputs: { stopAtr: 3 }, props: { order_size: 1, order_size_type: '% of equity' } });
        const ind = json(await call(h.env, 'save_script', { name: 'I', source: IND }));
        expect((await call(h.env, 'save_preset', { id: ind.id, name: 'x', inputs: {} })).isError).toBe(true);
        expect((await call(h.env, 'save_preset', { id, name: 'x', inputs: { a: [1] } })).isError).toBe(true);
        expect(json(await call(h.env, 'delete_preset', { id, name: 'XAU 1h' }))).toEqual({ removed: 'XAU 1h', left: [] });
        expect((await call(h.env, 'delete_preset', { id, name: 'XAU 1h' })).isError).toBe(true);
    });
});
