// @vitest-environment jsdom
import { describe, it, expect, beforeAll } from 'vitest';

// This jsdom build ships no `CSS` global; the style injector only needs `escape`.
(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { VelaWorkspace } from '../src/workspace/VelaWorkspace';
import type { WorkspaceState } from '../src/workspace';
import { onTabContent, snapshot } from '../desktop/shell/layouts';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
});

const ACCOUNT = 'desktop.replay-account';
const shared: Partial<WorkspaceState> = {
    favorites: ['trendline'],
    timeframeFavorites: ['5', '15'],
    symbolFavorites: ['EURUSD'],
    indicatorFavorites: ['rsi'],
    indicatorTemplates: [{ name: 'Trend', indicators: { manifest: [], natives: [{ type: 'rsi', inputs: { length: 9 } }] } }],
    drawingTools: { defaults: { trendline: { style: { lineColor: '#ff0000' } } }, magnet: 'strong', stay: true },
};

describe('desktop presets and the preferences every tab shares', () => {
    it('a preset saves the theme but not the stars, drawing tool settings, indicator templates or demo account settings', () => {
        const ws = {
            getState: (): WorkspaceState => ({
                version: 1,
                layout: '1',
                theme: 'light',
                ...shared,
                charts: [{ id: 'c1', symbol: 'XAUUSD', timeframe: '15' }],
                ext: { [ACCOUNT]: { balance: 5_000, prop: true }, 'desktop.layout': 'Scalp' },
            }),
        } as unknown as VelaWorkspace;
        const saved = snapshot(ws);
        expect(saved.theme).toBe('light');
        expect(saved.charts[0]).toEqual({ id: 'c1', timeframe: '15' });
        for (const key of ['favorites', 'timeframeFavorites', 'symbolFavorites', 'indicatorFavorites', 'drawingTools', 'indicatorTemplates'] as const) expect(saved[key]).toBeUndefined();
        expect(saved.ext).toEqual({ 'desktop.layout': 'Scalp' });
    });

    it('applying a preset saved before keeps the stars and drawing tool settings the tab has now', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const ws = new VelaWorkspace(host, { layout: '1' });
        ws.setSymbolFavorites(['XAUUSD', 'NAS100']);
        ws.setIndicatorTemplates([{ name: 'Mine', indicators: { manifest: [], natives: ['ema'] } }]);
        const before = ws.getState();
        // An older preset carries the stars and tool settings of the day it was saved.
        const preset = { ...before, ...shared, theme: 'light', ext: { [ACCOUNT]: { balance: 50_000, prop: true } } };
        ws.applyState(onTabContent(ws, preset));
        const after = ws.getState();
        expect(ws.symbolFavorites).toEqual(['XAUUSD', 'NAS100']);
        expect(ws.indicatorTemplates.map((t) => t.name)).toEqual(['Mine']);
        expect(after.favorites).toEqual(before.favorites);
        expect(after.timeframeFavorites).toEqual(before.timeframeFavorites);
        expect(after.drawingTools).toEqual(before.drawingTools);
        expect(after.ext?.[ACCOUNT]).toBeUndefined();
        expect(after.theme).toBe('light'); // the preset's theme still applies
        ws.destroy();
    });
});
