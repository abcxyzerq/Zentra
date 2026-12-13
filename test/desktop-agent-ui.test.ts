// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { handleRequest } from '../desktop/agent/bridge';
import { TRADE_PANEL_IDS, uiTools } from '../desktop/agent/tools-ui';
import { registerNativeIndicator } from '../src/core/native-indicators';
import type { ToolEnv } from '../desktop/agent/types';

registerNativeIndicator({ type: 'sma', title: 'SMA', paneHint: 'price', overlay: true } as never);

const harness = () => {
    const indicators: Array<{ id: string; title: string; inputs: unknown[]; setInputs: ReturnType<typeof vi.fn>; remove: ReturnType<typeof vi.fn>; inputValues: () => unknown }> = [];
    const addInd = (id: string) => indicators.push({ id, title: id, inputs: [{ key: 'len', type: 'int', defval: 9 }, { key: 'src', type: 'string', defval: 'close', options: ['close', 'open'] }], setInputs: vi.fn(), remove: vi.fn(() => { indicators.splice(indicators.findIndex((i) => i.id === id), 1); }), inputValues: () => ({}) });
    const drawings = {
        add: vi.fn(() => ({ id: 'd1' })),
        remove: vi.fn(),
        all: () => [{ id: 'd1', type: 'hline', anchors: [], style: {} }],
    };
    const chart = { market: { symbol: 'EURUSD', timeframe: '60' }, indicators: () => indicators, drawings };
    const cell = { id: 'c1', chart, symbol: 'EURUSD', timeframe: '60', setSymbol: vi.fn((s: string) => { cell.symbol = s; }), setTimeframe: vi.fn((t: string) => { cell.timeframe = t; }) };
    const ctx = {
        addIndicator: vi.fn((e: { name: string }) => addInd(`script:${e.name}`)),
        addNativeIndicator: vi.fn((t: string) => { if (t === 'sma') addInd('sma-1'); }),
        togglePanel: vi.fn(),
    };
    const workspace = {
        cell: (id: string) => (id === 'c1' ? cell : undefined),
        active: cell,
        setActiveCell: vi.fn(),
        setLayout: vi.fn(),
        maximizeCell: vi.fn(),
        context: () => ctx,
    };
    const selectTab = vi.fn((id: string) => id === 'a');
    const env = {
        tabs: () => [{ id: 'a', workspace }],
        front: () => ({ id: 'a', workspace }),
        selectTab,
        scripts: { list: () => [{ id: 's1', name: 'My script' }] },
        recordCall: () => undefined,
    } as unknown as ToolEnv;
    return { env, cell, ctx, drawings, workspace, indicators, selectTab };
};
const call = async (env: ToolEnv, name: string, args: Record<string, unknown> = {}) =>
    (await handleRequest(uiTools, env, 'tools/call', { name, arguments: args })) as { content: Array<{ text: string }>; isError?: boolean };
const json = (r: Awaited<ReturnType<typeof call>>) => JSON.parse(r.content[0]!.text);

describe('ui tools', () => {
    it('set_symbol and set_timeframe go through the cell and return the market', async () => {
        const h = harness();
        expect(json(await call(h.env, 'set_symbol', { symbol: 'XAUUSD' }))).toMatchObject({ tab: 'a', cell: 'c1', symbol: 'XAUUSD', timeframe: '60' });
        expect(h.cell.setSymbol).toHaveBeenCalledWith('XAUUSD');
        expect(json(await call(h.env, 'set_timeframe', { timeframe: '15' }))).toMatchObject({ symbol: 'XAUUSD', timeframe: '15' });
        expect(h.cell.setTimeframe).toHaveBeenCalledWith('15');
    });
    it('add_indicator uses the context on the cell and returns the id; unknown type errors', async () => {
        const h = harness();
        const r = json(await call(h.env, 'add_indicator', { type: 'sma', inputs: { len: 9 } }));
        expect(r).toMatchObject({ tab: 'a', cell: 'c1', id: 'sma-1' });
        expect(h.workspace.setActiveCell).toHaveBeenCalledWith('c1');
        expect(h.ctx.addNativeIndicator).toHaveBeenCalledWith('sma');
        expect(h.indicators[0]!.setInputs).toHaveBeenCalledWith({ len: 9 });
        const bad = await call(h.env, 'add_indicator', { type: 'nope' });
        expect(bad.isError).toBe(true);
        expect(bad.content[0]!.text).toContain('nope');
        expect(h.ctx.addNativeIndicator).toHaveBeenCalledTimes(1);
    });
    it('rejects bad inputs; a failed add leaves no indicator', async () => {
        const h = harness();
        h.indicators.length = 0;
        for (const [inputs, msg] of [[{ nope: 1 }, 'unknown input nope'], [{ len: 'x' }, 'input len must be an integer'], [{ src: 'high' }, 'input src must be one of close, open']] as const) {
            const r = await call(h.env, 'add_indicator', { type: 'sma', inputs });
            expect(r.isError).toBe(true);
            expect(r.content[0]!.text).toBe(msg);
        }
        expect(h.ctx.addNativeIndicator).toHaveBeenCalledTimes(3);
        expect(h.indicators).toHaveLength(0);
        await call(h.env, 'add_indicator', { type: 'sma' });
        const u = await call(h.env, 'update_indicator', { id: 'sma-1', inputs: { len: 1.5 } });
        expect(u.isError).toBe(true);
        expect(h.indicators[0]!.setInputs).not.toHaveBeenCalled();
        const gone = await call(h.env, 'update_indicator', { id: 'zz', inputs: {} });
        expect(gone.content[0]!.text).toBe('no indicator zz');
    });
    it('a setInputs that throws during add removes the indicator', async () => {
        const h = harness();
        const remove = vi.fn(() => { h.indicators.pop(); });
        h.ctx.addNativeIndicator.mockImplementationOnce(() => {
            h.indicators.push({ id: 'sma-1', title: 'sma-1', inputs: [{ key: 'len', type: 'int', defval: 9 }], setInputs: vi.fn(() => { throw new Error('boom'); }), remove, inputValues: () => ({}) });
        });
        const r = await call(h.env, 'add_indicator', { type: 'sma', inputs: { len: 5 } });
        expect(r.isError).toBe(true);
        expect(r.content[0]!.text).toBe('boom');
        expect(remove).toHaveBeenCalledTimes(1);
        expect(h.indicators).toHaveLength(0);
    });
    it('add_indicator never touches a script that is already on the chart', async () => {
        for (const inputs of [{ nope: 1 }, { len: 5 }]) {
            const h = harness();
            const existing = { id: 'script:s1', title: 'My script', inputs: [{ key: 'len', type: 'int', defval: 9 }], setInputs: vi.fn(), remove: vi.fn(), inputValues: () => ({ len: 9 }) };
            h.indicators.push(existing);
            h.ctx.addIndicator.mockImplementationOnce(() => 0); // the chart refuses a second add
            const r = await call(h.env, 'add_indicator', { type: 'script:s1', inputs });
            expect(r.isError).toBe(true);
            expect(r.content[0]!.text).toContain('already on the chart');
            expect(existing.remove).not.toHaveBeenCalled();
            expect(existing.setInputs).not.toHaveBeenCalled();
            expect(h.indicators).toEqual([existing]);
        }
    });
    it('update_indicator and remove_indicator act on the handle', async () => {
        const h = harness();
        await call(h.env, 'add_indicator', { type: 'sma' });
        const ind = h.indicators[0]!;
        await call(h.env, 'update_indicator', { id: 'sma-1', inputs: { len: 20 } });
        expect(ind.setInputs).toHaveBeenLastCalledWith({ len: 20 });
        await call(h.env, 'remove_indicator', { id: 'sma-1' });
        expect(ind.remove).toHaveBeenCalled();
        expect((await call(h.env, 'remove_indicator', { id: 'zz' })).isError).toBe(true);
    });
    it('add_drawing, list_drawings and remove_drawing use chart.drawings', async () => {
        const h = harness();
        const pts = [{ time: 1, price: 2 }];
        expect(json(await call(h.env, 'add_drawing', { type: 'hline', points: pts, style: { color: '#f00' } }))).toMatchObject({ id: 'd1' });
        expect(h.drawings.add).toHaveBeenCalledWith('hline', { anchors: pts, style: { color: '#f00' } });
        expect(json(await call(h.env, 'list_drawings')).drawings).toHaveLength(1);
        await call(h.env, 'remove_drawing', { id: 'd1' });
        expect(h.drawings.remove).toHaveBeenCalledWith('d1');
    });
    it('toggle_panel refuses the Trade panel and toggles others', async () => {
        const h = harness();
        for (const id of TRADE_PANEL_IDS) {
            const r = await call(h.env, 'toggle_panel', { id });
            expect(r.isError).toBe(true);
            expect(r.content[0]!.text).toBe('the Trade panel is not available to agents');
        }
        expect(h.ctx.togglePanel).not.toHaveBeenCalled();
        await call(h.env, 'toggle_panel', { id: 'desktop.script', open: true });
        expect(h.ctx.togglePanel).toHaveBeenCalledWith('desktop.script', true);
    });
    it('set_active_tab errors on an unknown id', async () => {
        const h = harness();
        expect((await call(h.env, 'set_active_tab', { id: 'zz' })).isError).toBe(true);
        expect((await call(h.env, 'set_active_tab', { id: 'a' })).isError).toBeUndefined();
    });
    it('list_indicator_types lists saved scripts', async () => {
        const h = harness();
        const r = json(await call(h.env, 'list_indicator_types'));
        expect(r.scripts).toEqual([{ type: 'script:s1', name: 'My script' }]);
        expect(Array.isArray(r.builtin)).toBe(true);
    });
    it('layout tools', async () => {
        const h = harness();
        await call(h.env, 'set_layout', { layout: '2x1' });
        expect(h.workspace.setLayout).toHaveBeenCalledWith('2x1');
        await call(h.env, 'set_active_cell', { cell: 'c1' });
        expect(h.workspace.setActiveCell).toHaveBeenCalledWith('c1');
        await call(h.env, 'maximize_cell', { cell: 'c1' });
        expect(h.workspace.maximizeCell).toHaveBeenCalledWith('c1');
        await call(h.env, 'maximize_cell', { restore: true });
        expect(h.workspace.maximizeCell).toHaveBeenLastCalledWith(null);
    });
});
