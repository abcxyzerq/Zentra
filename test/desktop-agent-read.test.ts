// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { handleRequest } from '../desktop/agent/bridge';
import { readTools } from '../desktop/agent/tools-read';
import type { ToolEnv } from '../desktop/agent/types';

const getBars = vi.fn(async () => [{ time: 1, open: 1, high: 2, low: 0, close: 1, volume: 1 }]);
const chartOf = (symbol: string, shot: string | null) => ({
    market: { symbol, timeframe: '60' },
    inspect: () => ({ of: symbol }),
    indicators: () => [{ id: 'i1', title: 'SMA', inputValues: () => ({ len: 9 }) }],
    drawings: { all: () => [{}, {}] },
    renderer: { screenshot: () => shot },
    data: {
        resolve: (s: string) => (s === 'NOPE' ? null : { provider: 'p', ticker: s }),
        providerInstance: () => ({ getBars }),
    },
});
const workspaceOf = (symbol: string, shot: string | null = 'data:image/png;base64,AAA') => {
    const cell = { id: 'c1', chart: chartOf(symbol, shot) };
    return {
        cells: () => [cell],
        cell: (id: string) => (id === 'c1' ? cell : undefined),
        active: cell,
        chart: cell.chart,
        layout: { id: '1' },
        maximizedCell: null,
        getState: () => (symbol === 'EURUSD' ? { panels: { open: 'script' } } : {}),
        screenshot: () => 'data:image/png;base64,WHOLE',
    };
};
const entries = [
    { id: 'a', workspace: workspaceOf('EURUSD') },
    { id: 'b', workspace: workspaceOf('XAUUSD') },
];
const entriesFor = (list: typeof entries) => {
    let front = list[0]!.id;
    const logEntries = vi.fn(() => []);
    const env = {
        tabs: () => list,
        front: () => list.find((t) => t.id === front),
        selectTab: (id: string) => ((front = id), true),
        log: { entries: logEntries },
        recordCall: () => undefined,
    } as unknown as ToolEnv;
    return { env, logEntries };
};
const call = async (env: ToolEnv, name: string, args: Record<string, unknown> = {}) =>
    (await handleRequest(readTools, env, 'tools/call', { name, arguments: args })) as { content: Array<{ type: string; text?: string; data?: string; mimeType?: string }>; isError?: boolean };
const json = (r: Awaited<ReturnType<typeof call>>) => JSON.parse(r.content[0]!.text!);

describe('read tools', () => {
    it('get_state lists both tabs', async () => {
        const { env } = entriesFor(entries);
        const s = json(await call(env, 'get_state'));
        expect(s.tabs.map((t: { id: string; front: boolean; name: string }) => [t.id, t.front, t.name])).toEqual([
            ['a', true, 'EURUSD · 60'],
            ['b', false, 'XAUUSD · 60'],
        ]);
        expect(s.tabs[0].cells[0]).toEqual({ id: 'c1', symbol: 'EURUSD', timeframe: '60', indicators: [{ id: 'i1', name: 'SMA', inputs: { len: 9 } }], drawings: 2 });
        expect(s.tabs[0]).toMatchObject({ layout: { id: '1' }, active: 'c1', maximized: null, panels: ['script'] });
        expect(s.tabs[1].panels).toEqual([]);
        expect(s.mt5).toBeNull();
        expect(s).toHaveProperty('theme');
        expect(s.window).toHaveProperty('visible');
    });
    it('explicit tab id keeps hitting that tab; a removed tab errors', async () => {
        const { env } = entriesFor(entries);
        expect(json(await call(env, 'inspect_chart', { tab: 'b', cell: 'c1' }))).toEqual({ tab: 'b', cell: 'c1', scene: { of: 'XAUUSD' } });
        const gone = entriesFor(entries.slice(0, 1));
        const r = await call(gone.env, 'inspect_chart', { tab: 'b' });
        expect(r.isError).toBe(true);
        expect(r.content[0]!.text).toBe('no tab b');
        const c = await call(env, 'inspect_chart', { cell: 'zz' });
        expect(c.content[0]!.text).toBe('no cell zz in tab a');
    });
    it('screenshot strips the data prefix', async () => {
        const { env } = entriesFor(entries);
        const img = (await call(env, 'screenshot')).content.find((c) => c.type === 'image');
        expect(img).toEqual({ type: 'image', mimeType: 'image/png', data: 'AAA' });
        const whole = (await call(env, 'screenshot', { whole: true })).content.find((c) => c.type === 'image');
        expect(whole?.data).toBe('WHOLE');
        const none = entriesFor([{ id: 'n', workspace: workspaceOf('X', null) }]);
        const r = await call(none.env, 'screenshot');
        expect(r.isError).toBe(true);
        expect(r.content[0]!.text).toBe('nothing to capture');
    });
    it('get_bars defaults and clamps the limit, passes the range, rejects unknown symbols', async () => {
        const { env } = entriesFor(entries);
        await call(env, 'get_bars');
        expect(getBars).toHaveBeenLastCalledWith('EURUSD', '60', { limit: 500 });
        await call(env, 'get_bars', { limit: 99999, from: 5, to: 9, tab: 'b' });
        expect(getBars).toHaveBeenLastCalledWith('XAUUSD', '60', { limit: 20000, from: 5, to: 9 });
        const bad = entriesFor([{ id: 'n', workspace: workspaceOf('NOPE') }]);
        const r = await call(bad.env, 'get_bars');
        expect(r.isError).toBe(true);
        expect(r.content[0]!.text).toBe('No data provider serves NOPE.');
    });
    it('get_bars reads another symbol and timeframe without changing the chart', async () => {
        const { env } = entriesFor(entries);
        const setSymbol = vi.fn();
        (entries[0]!.workspace.cell('c1') as unknown as { setSymbol: unknown }).setSymbol = setSymbol;
        const r = json(await call(env, 'get_bars', { symbol: 'GBPUSD', timeframe: '15', limit: 5 }));
        expect(getBars).toHaveBeenLastCalledWith('GBPUSD', '15', { limit: 5 });
        expect(r).toMatchObject({ symbol: 'GBPUSD', timeframe: '15' });
        expect(setSymbol).not.toHaveBeenCalled();
        const bad = await call(env, 'get_bars', { symbol: 'NOPE' });
        expect(bad.content[0]!.text).toBe('No data provider serves NOPE.');
    });
    it('get_logs passes since and level through', async () => {
        const { env, logEntries } = entriesFor(entries);
        await call(env, 'get_logs', { since: 7, level: 'warn' });
        expect(logEntries).toHaveBeenCalledWith({ since: 7, level: 'warn' });
    });
});
