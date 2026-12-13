// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { linkWindow, type WindowPort } from '../desktop/shell/window-sync';

/** Channels on one name: a message reaches every other port, never its sender, as BroadcastChannel does. */
function hub() {
    const ports = new Set<{ listeners: Set<(e: MessageEvent) => void> }>();
    return () => {
        const self = { listeners: new Set<(e: MessageEvent) => void>() };
        ports.add(self);
        const port: WindowPort = {
            postMessage: (data: unknown) => {
                const copy = structuredClone(data);
                for (const p of ports) if (p !== self) for (const l of p.listeners) l({ data: copy } as MessageEvent);
            },
            addEventListener: ((_: string, l: (e: MessageEvent) => void) => self.listeners.add(l)) as WindowPort['addEventListener'],
            removeEventListener: ((_: string, l: (e: MessageEvent) => void) => self.listeners.delete(l)) as WindowPort['removeEventListener'],
            close: () => ports.delete(self),
        };
        return port;
    };
}

function workspace(symbol: string, links: Record<string, boolean> = {}) {
    const wsEvents = new Map<string, () => void>();
    let crosshair: ((e: { time: number | null; price: number; paneKind: string }) => void) | undefined;
    let config: Record<string, unknown> = { grid: { color: '#111' } };
    let onConfig: (() => void) | undefined;
    const cell = {
        id: 'c1',
        symbol,
        timeframe: '60',
        setSymbol: vi.fn((s: string) => { cell.symbol = s; }),
        setTimeframe: vi.fn((t: string) => { cell.timeframe = t; }),
        chart: {
            renderer: {
                onConfigChanged: (cb: () => void) => { onConfig = cb; return () => {}; },
                onCrosshairMove: (cb: typeof crosshair) => { crosshair = cb; return () => {}; },
                getConfig: () => config,
                applyConfig: vi.fn((patch: Record<string, unknown>) => { config = { ...config, ...patch }; onConfig?.(); }),
                setExternalCrosshair: vi.fn(),
            },
        },
    };
    const root = document.body.appendChild(document.createElement('div'));
    // The favorites lists, each with its setter: a new list raises its change event, the same one is a no-op.
    const lists: Record<string, unknown> = { drawingFavorites: [], timeframeFavorites: [], symbolFavorites: [], indicatorFavorites: [], indicatorTemplates: [], drawingTemplates: {} };
    const setter = (name: string) =>
        vi.fn((next: unknown) => {
            if (JSON.stringify(next) === JSON.stringify(lists[name])) return;
            lists[name] = structuredClone(next);
            wsEvents.get(`${name}:changed`)?.();
        });
    const ws = {
        root,
        active: cell,
        cells: () => [cell],
        cell: () => cell,
        on: (e: string, h: () => void) => { wsEvents.set(e, h); return () => wsEvents.delete(e); },
        sync: { get: (k: string) => links[k] },
        get drawingFavorites() { return lists.drawingFavorites; },
        get timeframeFavorites() { return lists.timeframeFavorites; },
        get symbolFavorites() { return lists.symbolFavorites; },
        get indicatorFavorites() { return lists.indicatorFavorites; },
        get indicatorTemplates() { return lists.indicatorTemplates; },
        get drawingTemplates() { return lists.drawingTemplates; },
        setDrawingFavorites: setter('drawingFavorites'),
        setTimeframeFavorites: setter('timeframeFavorites'),
        setSymbolFavorites: setter('symbolFavorites'),
        setIndicatorFavorites: setter('indicatorFavorites'),
        setIndicatorTemplates: setter('indicatorTemplates'),
        setDrawingTemplates: setter('drawingTemplates'),
    };
    return {
        ws: ws as never,
        fake: ws,
        lists,
        cell,
        changed: () => wsEvents.get('state:changed')?.(),
        point: (time: number | null, price: number) => crosshair?.({ time, price, paneKind: 'price' }),
        restyle: (patch: Record<string, unknown>) => { config = { ...config, ...patch }; onConfig?.(); },
    };
}

describe('charts popped out of Zentra', () => {
    it("start with the tab's starred lists and keep them in step both ways, without echoing", () => {
        const open = hub();
        const main = workspace('EURUSD');
        main.lists.drawingFavorites = ['trendline', 'box'];
        main.lists.timeframeFavorites = ['60', 'D'];
        const pop = workspace('EURUSD');
        linkWindow(main.ws, open(), 'main');
        linkWindow(pop.ws, open(), 'popout');
        // The pop-out's hello brings the tab's lists.
        expect(pop.lists.drawingFavorites).toEqual(['trendline', 'box']);
        expect(pop.lists.timeframeFavorites).toEqual(['60', 'D']);

        // A star pressed in the pop-out reaches the tab, once.
        pop.fake.setTimeframeFavorites(['15', '60', 'D']);
        expect(main.lists.timeframeFavorites).toEqual(['15', '60', 'D']);
        expect(main.fake.setTimeframeFavorites).toHaveBeenCalledTimes(1);
        // Applying it in the tab sends nothing back: the pop-out's setter ran for the hello and the star only.
        expect(pop.fake.setTimeframeFavorites).toHaveBeenCalledTimes(2);
        // And a template saved in the tab reaches the pop-out.
        main.fake.setIndicatorTemplates([{ name: 'Sessions', indicators: [] }]);
        expect(pop.lists.indicatorTemplates).toEqual([{ name: 'Sessions', indicators: [] }]);
        main.fake.setSymbolFavorites(['XAUUSD']);
        expect(pop.lists.symbolFavorites).toEqual(['XAUUSD']);
        pop.fake.setIndicatorFavorites(['rsi']);
        expect(main.lists.indicatorFavorites).toEqual(['rsi']);
        // A drawing style saved in the pop-out reaches the tab.
        const styles = { trendline: [{ name: 'Weekly', settings: { style: { lineWidth: 3 } } }] };
        pop.fake.setDrawingTemplates(styles);
        expect(main.lists.drawingTemplates).toEqual(styles);
    });

    it('follow the main window\'s symbol and interval once, without sending them back', () => {
        const open = hub();
        const main = workspace('EURUSD', { symbol: true, timeframe: true });
        const pop = workspace('EURUSD');
        const mainPort = open();
        const sent = vi.spyOn(mainPort, 'postMessage');
        linkWindow(main.ws, mainPort, 'main');
        linkWindow(pop.ws, open(), 'popout');

        main.cell.symbol = 'XAUUSD';
        main.changed();
        expect(pop.cell.setSymbol).toHaveBeenCalledTimes(1);
        expect(pop.cell.symbol).toBe('XAUUSD');
        pop.changed(); // the remote switch saving its state is not the user's change
        expect(main.cell.setSymbol).not.toHaveBeenCalled();

        pop.cell.timeframe = '15';
        pop.changed();
        expect(main.cell.setTimeframe).toHaveBeenCalledWith('15');
        main.changed();
        expect(pop.cell.setTimeframe).not.toHaveBeenCalled();
        expect(sent.mock.calls.filter(([m]) => (m as { kind: string }).kind === 'timeframe')).toHaveLength(0);
    });

    it('send nothing the main window does not link, and apply nothing it does not link', () => {
        const open = hub();
        const main = workspace('EURUSD', { timeframe: true });
        const pop = workspace('EURUSD');
        linkWindow(main.ws, open(), 'main');
        linkWindow(pop.ws, open(), 'popout');
        pop.cell.symbol = 'GBPUSD';
        pop.changed();
        main.cell.symbol = 'USDJPY';
        main.changed();
        expect(main.cell.setSymbol).not.toHaveBeenCalled();
        expect(pop.cell.setSymbol).not.toHaveBeenCalled();
        pop.point(1000, 1.1);
        expect(main.cell.chart.renderer.setExternalCrosshair).not.toHaveBeenCalled();
    });

    it('mirror the crosshair as a ghost one way, with the price only on the same symbol', () => {
        const open = hub();
        const main = workspace('EURUSD', { crosshair: true });
        const pop = workspace('GBPUSD');
        linkWindow(main.ws, open(), 'main');
        linkWindow(pop.ws, open(), 'popout');
        main.point(1000, 1.1);
        expect(pop.cell.chart.renderer.setExternalCrosshair).toHaveBeenCalledWith(1000, null);
        expect(main.cell.chart.renderer.setExternalCrosshair).not.toHaveBeenCalled();
        pop.cell.symbol = 'EURUSD';
        main.point(2000, 1.2);
        expect(pop.cell.chart.renderer.setExternalCrosshair).toHaveBeenLastCalledWith(2000, 1.2);
    });

    it('take the main window\'s chart style and settle without a loop', () => {
        const open = hub();
        const main = workspace('EURUSD', { style: true });
        const pop = workspace('EURUSD');
        linkWindow(main.ws, open(), 'main');
        linkWindow(pop.ws, open(), 'popout');
        main.restyle({ grid: { color: '#222' } });
        expect(pop.cell.chart.renderer.applyConfig).toHaveBeenCalledTimes(1);
        expect(pop.cell.chart.renderer.getConfig()).toMatchObject({ grid: { color: '#222' } });
        expect(main.cell.chart.renderer.applyConfig).not.toHaveBeenCalled();
    });
});
