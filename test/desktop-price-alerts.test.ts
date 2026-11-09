// @vitest-environment jsdom
import { describe, it, expect, beforeEach } from 'vitest';
import { registerPriceAlerts } from '../desktop/price-alerts';

type Handler = (payload: never) => void;

function fakeChart(symbol: string) {
    const handlers = new Map<string, Handler>();
    return {
        market: { symbol },
        data: { resolve: () => ({ ticker: symbol }) },
        on: (event: string, h: Handler) => { handlers.set(event, h); return () => handlers.delete(event); },
        emit: (event: string, payload: unknown) => handlers.get(event)?.(payload as never),
    };
}

describe('price alerts from a position', () => {
    beforeEach(() => localStorage.clear());

    it('toasts once when a tick crosses the entry, then forgets the alert', () => {
        const chart = fakeChart('EURUSD');
        const toasts: string[] = [];
        registerPriceAlerts({ cells: () => [{ chart }], on: () => () => {}, toast: (m: string) => toasts.push(m) } as never);
        chart.emit('drawing:position-alert', { id: 'p', side: 'buy', price: 1.1, time: 0 });
        expect(toasts).toEqual(['Alert set: EURUSD at 1.1.']);
        chart.emit('bar', { close: 1.09 }); // first tick: sets the baseline
        chart.emit('bar', { close: 1.095 });
        expect(toasts).toHaveLength(1);
        chart.emit('bar', { close: 1.101 }); // crosses 1.1
        expect(toasts[1]).toBe('Alert: EURUSD crossed 1.1.');
        chart.emit('bar', { close: 1.09 }); // fired alerts do not ring again
        expect(toasts).toHaveLength(2);
        expect(JSON.parse(localStorage.getItem('vela-desktop-price-alerts')!)).toEqual([]);
    });

    it('keeps an alert across a restart and ignores other symbols', () => {
        const first = fakeChart('EURUSD');
        registerPriceAlerts({ cells: () => [{ chart: first }], on: () => () => {}, toast: () => {} } as never);
        first.emit('drawing:position-alert', { id: 'p', side: 'sell', price: 1.2, time: 0 });
        const other = fakeChart('GBPUSD');
        const toasts: string[] = [];
        registerPriceAlerts({ cells: () => [{ chart: other }], on: () => () => {}, toast: (m: string) => toasts.push(m) } as never);
        other.emit('bar', { close: 1.19 });
        other.emit('bar', { close: 1.21 });
        expect(toasts).toEqual([]); // the saved alert is on EURUSD
        expect(JSON.parse(localStorage.getItem('vela-desktop-price-alerts')!)).toHaveLength(1);
    });
});
