// @vitest-environment jsdom
// The color theme is workspace state: a pick rides `getState()` by id, a saved document brings
// it back on boot and on `applyState()`, and the document's own chart colors still win over it.
import { describe, it, expect, beforeAll, afterEach } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { VelaWorkspace } from '../src/workspace/VelaWorkspace';
import { DARK_THEME, LIGHT_THEME, registerTheme } from '../src/core/theme';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
});

const live: VelaWorkspace[] = [];
afterEach(() => {
    for (const ws of live.splice(0)) ws.destroy();
});

function mountWorkspace(opts: Record<string, unknown>): VelaWorkspace {
    const host = document.createElement('div');
    document.body.append(host);
    const ws = new VelaWorkspace(host, opts as never);
    live.push(ws);
    return ws;
}

const background = (ws: VelaWorkspace) => (ws.cell('c1')!.chart.renderer.getConfig() as { layout: { background: string } }).layout.background;

describe('the workspace color theme', () => {
    it('is saved by id, including a registered theme picked inside a chart', () => {
        const off = registerTheme({ id: 'sea', label: 'Sea', theme: { ...LIGHT_THEME, background: '#e0f0ff' } });
        try {
            const ws = mountWorkspace({ layout: '1' });
            expect(ws.getState().theme).toBe('dark');
            ws.setTheme('light');
            expect(ws.getState().theme).toBe('light');
            // A pick in a chart's settings reaches the workspace as the resolved theme object.
            ws.cell('c1')!.chart.setTheme('sea');
            expect(ws.getState().theme).toBe('sea');
            // A theme switch leaves the chart's own background.
            expect(background(ws)).toBe(DARK_THEME.background);
        } finally {
            off();
        }
    });

    it('comes back on boot under the document’s own chart colors', () => {
        const first = mountWorkspace({ layout: '1' });
        first.setTheme('light');
        first.cell('c1')!.chart.renderer.applyConfig({ layout: { background: '#777777' } });
        const saved = JSON.stringify(first.getState());

        const ws = mountWorkspace({ layout: '1', persist: 'k', storage: { get: () => saved, set: () => undefined } });
        expect(ws.getState().theme).toBe('light');
        expect(background(ws)).toBe('#777777');
    });

    it('applies before the charts of an applied document, which keep their colors', () => {
        const ws = mountWorkspace({ layout: '1' });
        const doc = ws.getState();
        doc.theme = 'light';
        (doc.charts[0]!.rendererConfig as { layout: { background: string } }).layout.background = '#777777';
        ws.applyState(doc);
        expect(ws.getState().theme).toBe('light');
        expect(background(ws)).toBe('#777777');
        // An unknown id leaves the theme alone.
        ws.applyState({ ...ws.getState(), theme: 'nope' });
        expect(ws.getState().theme).toBe('light');
    });
});

describe('the workspace starred symbols', () => {
    it('ride the state, come back on applyState and announce a change once', () => {
        const ws = mountWorkspace({ layout: '1' });
        const seen: string[][] = [];
        ws.on('symbolFavorites:changed', ({ favorites }) => seen.push(favorites));
        ws.setSymbolFavorites(['mt5:XAUUSD', 'mt5:EURUSD', 'mt5:XAUUSD']);
        ws.setSymbolFavorites(['mt5:XAUUSD', 'mt5:EURUSD']);
        expect(seen).toEqual([['mt5:XAUUSD', 'mt5:EURUSD']]);
        const doc = ws.getState();
        expect(doc.symbolFavorites).toEqual(['mt5:XAUUSD', 'mt5:EURUSD']);

        const other = mountWorkspace({ layout: '1' });
        other.applyState({ ...doc, symbolFavorites: ['mt5:GBPUSD', 42] });
        expect(other.symbolFavorites).toEqual(['mt5:GBPUSD']);
    });
});

describe('starred indicators', () => {
    it('ride the state, come back on applyState and announce a change once', () => {
        const ws = mountWorkspace({ layout: '1' });
        const seen: string[][] = [];
        ws.on('indicatorFavorites:changed', ({ favorites }) => seen.push(favorites));
        ws.setIndicatorFavorites(['rsi', 'macd', 'rsi']);
        ws.setIndicatorFavorites(['rsi', 'macd']);
        expect(seen).toEqual([['rsi', 'macd']]);
        const doc = ws.getState();
        expect(doc.indicatorFavorites).toEqual(['rsi', 'macd']);

        const other = mountWorkspace({ layout: '1' });
        other.applyState({ ...doc, indicatorFavorites: ['bb', 42] as never });
        expect(other.indicatorFavorites).toEqual(['bb']);
    });
});
