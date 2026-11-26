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
    const ws = {
        root,
        active: cell,
        cells: () => [cell],
        cell: () => cell,
        on: (e: string, h: () => void) => { wsEvents.set(e, h); return () => wsEvents.delete(e); },
        sync: { get: (k: string) => links[k] },
    };
    return {
        ws: ws as never,
        cell,
        changed: () => wsEvents.get('state:changed')?.(),
        point: (time: number | null, price: number) => crosshair?.({ time, price, paneKind: 'price' }),
        restyle: (patch: Record<string, unknown>) => { config = { ...config, ...patch }; onConfig?.(); },
    };
}

describe('charts popped out of Zentra', () => {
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
