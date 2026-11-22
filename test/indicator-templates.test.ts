// @vitest-environment jsdom
// Indicator templates: a named set of indicators, each with the inputs and style it carries,
// saved from one chart and applied to any other (it replaces that chart's indicators). They
// are a shared preference of the workspace — saved with its state, announced by an event,
// listed in the top bar's templates menu.
import { describe, it, expect, beforeAll, afterEach } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { VelaWorkspace } from '../src/workspace/VelaWorkspace';
import { decodeState, encodeState, sanitizeState, type IndicatorTemplate, type WorkspaceState } from '../src/workspace';
import { DemoEngine } from '../playground/demo-engine';
import type { OHLCV } from '../src/core/model/ohlcv';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
});

const live: VelaWorkspace[] = [];
afterEach(() => {
    for (const ws of live.splice(0)) ws.destroy();
    document.body.replaceChildren();
});

const bars: OHLCV[] = Array.from({ length: 120 }, (_, i) => ({ time: 1_700_000_000_000 + i * 60_000, open: 100 + i, high: 102 + i, low: 99 + i, close: 101 + i, volume: 10 }));
const SCRIPT = 'title Fast MA\noverlay true\ninput len = 10\nplot sma(close, len) "MA" #f0b90b';

function mountWorkspace(opts: Record<string, unknown> = {}): VelaWorkspace {
    const host = document.createElement('div');
    document.body.append(host);
    const ws = new VelaWorkspace(host, {
        layout: '2h',
        symbol: 'TEST',
        timeframe: '1',
        data: bars,
        live: false,
        animations: false,
        engines: { demo: () => new DemoEngine() },
        indicators: [{ name: 'Fast MA', script: SCRIPT, language: 'demo', enabled: false }],
        ...opts,
    } as never);
    live.push(ws);
    return ws;
}

const until = async (cond: () => boolean): Promise<void> => {
    for (let i = 0; i < 200 && !cond(); i++) await new Promise((r) => setTimeout(r, 5));
    expect(cond()).toBe(true);
};

const ledgerOf = (ws: VelaWorkspace, id: string) => ws.getState().charts.find((c) => c.id === id)?.indicators;
const scriptOf = (ws: VelaWorkspace, id: string) => ws.cell(id)!.chart.indicators().find((h) => h.nativeType === undefined);

const TREND: IndicatorTemplate = {
    name: 'Trend',
    indicators: { manifest: [{ name: 'Fast MA', inputs: { len: 5 } }], natives: [{ type: 'rsi', inputs: { length: 9, color: '#ff0000' } }, 'volume'] },
};

describe('indicator templates in the state document', () => {
    it('round-trip through the codec', () => {
        const doc: WorkspaceState = { version: 1, layout: '1', charts: [], indicatorTemplates: [TREND, { name: 'Empty', indicators: { manifest: [], natives: [] } }] };
        expect(decodeState(encodeState(doc))).toEqual(doc);
    });

    it('drop malformed templates and keep the last of two with the same name', () => {
        const doc = sanitizeState({
            version: 1,
            layout: '1',
            charts: [],
            indicatorTemplates: [
                42,
                null,
                { name: '', indicators: { manifest: [], natives: [] } },
                { name: '   ', indicators: { manifest: [], natives: [] } },
                { name: 'No set' },
                { name: 'Bad set', indicators: 'rsi' },
                { name: 7, indicators: { manifest: [], natives: [] } },
                { name: 'Mixed', indicators: { manifest: [3, 'Fast MA', { inputs: { len: 2 } }], natives: [{ type: 'rsi', inputs: [1] }, { kind: 'ema' }] } },
                { name: 'Trend', indicators: { manifest: [], natives: ['ema'] } },
                TREND,
            ],
        });
        expect(doc!.indicatorTemplates).toEqual([{ name: 'Mixed', indicators: { manifest: ['Fast MA'], natives: ['rsi'] } }, TREND]);
        expect(sanitizeState({ version: 1, layout: '1', charts: [], indicatorTemplates: 'Trend' })!.indicatorTemplates).toBeUndefined();
        expect(sanitizeState({ version: 1, layout: '1', charts: [], indicatorTemplates: [] })!.indicatorTemplates).toBeUndefined();
    });
});

describe('workspace indicator templates', () => {
    it('save the active chart’s indicators and apply them to another chart with the same inputs and styles', async () => {
        const ws = mountWorkspace();
        const doc = ws.getState();
        doc.charts[0]!.indicators = TREND.indicators;
        doc.charts[1]!.indicators = { manifest: [], natives: ['macd', 'ema'] };
        ws.applyState(doc);
        await until(() => (scriptOf(ws, 'c1')?.inputs.length ?? 0) > 0);

        ws.setActiveCell('c1');
        ws.saveIndicatorTemplate('Trend');
        expect(ws.indicatorTemplates).toEqual([{ name: 'Trend', indicators: ledgerOf(ws, 'c1') }]);
        expect(ws.indicatorTemplates[0]).toEqual(TREND);

        ws.setActiveCell('c2');
        expect(ws.applyIndicatorTemplate('Trend')).toBe(true);
        const chart = ws.cell('c2')!.chart;
        const natives = chart.indicators().filter((h) => h.nativeType !== undefined);
        expect(natives.map((h) => h.nativeType).sort()).toEqual(['rsi', 'volume']);
        expect(natives.find((h) => h.nativeType === 'rsi')!.inputValues()).toMatchObject({ length: 9, color: '#ff0000' });
        await until(() => (scriptOf(ws, 'c2')?.inputs.length ?? 0) > 0);
        expect(scriptOf(ws, 'c2')!.inputValues()).toMatchObject({ len: 5 });
        const applied = ledgerOf(ws, 'c2')!;
        expect(applied.manifest).toEqual(TREND.indicators.manifest);
        expect(applied.natives).toEqual(expect.arrayContaining(TREND.indicators.natives));
        expect(applied.natives).toHaveLength(TREND.indicators.natives.length);
        // The chart it was saved from keeps its own.
        expect(ledgerOf(ws, 'c1')).toEqual(TREND.indicators);
        expect(ws.applyIndicatorTemplate('Nope')).toBe(false);
    });

    it('saving under an existing name replaces that template in place', () => {
        const ws = mountWorkspace();
        ws.setIndicatorTemplates([TREND, { name: 'Other', indicators: { manifest: [], natives: ['ema'] } }]);
        ws.saveIndicatorTemplate('  Trend ');
        expect(ws.indicatorTemplates.map((t) => t.name)).toEqual(['Trend', 'Other']);
        expect(ws.indicatorTemplates[0]!.indicators).toEqual(ledgerOf(ws, ws.getState().activeCellId!));
    });

    it('ride the state, come back on boot and on applyState, and announce each change once', () => {
        const ws = mountWorkspace();
        const seen: string[][] = [];
        ws.on('indicatorTemplates:changed', ({ templates }) => seen.push(templates.map((t) => t.name)));
        ws.setIndicatorTemplates([TREND]);
        ws.setIndicatorTemplates([TREND]); // the same list: no event
        ws.setIndicatorTemplates([...ws.indicatorTemplates, { name: 'Bad', indicators: 'x' } as never]); // dropped: no change
        expect(seen).toEqual([['Trend']]);
        const saved = ws.getState();
        expect(saved.indicatorTemplates).toEqual([TREND]);
        // The document is a copy: editing it leaves the workspace's templates alone.
        (saved.indicatorTemplates![0]!.indicators.natives as unknown[]).push('ema');
        expect(ws.indicatorTemplates).toEqual([TREND]);

        const booted = mountWorkspace({ persist: 'k', storage: { get: () => encodeState({ ...saved, indicatorTemplates: [TREND] }), set: () => undefined } });
        expect(booted.indicatorTemplates).toEqual([TREND]);

        const other = mountWorkspace();
        other.applyState({ ...other.getState(), indicatorTemplates: [TREND, { name: 7 }] });
        expect(other.indicatorTemplates).toEqual([TREND]);

        // Deleting one is setting the list without it.
        ws.setIndicatorTemplates([]);
        expect(seen).toEqual([['Trend'], []]);
        expect(ws.getState().indicatorTemplates).toBeUndefined();
    });
});

describe('the top bar’s indicator templates menu', () => {
    const trigger = (ws: VelaWorkspace) => ws.root.querySelector<HTMLButtonElement>('.vela-widget-indicator-templates')!;
    const rows = () => [...document.querySelectorAll<HTMLElement>('[data-slot~="dropdown-menu-content"]:not([hidden]) [data-slot~="dropdown-menu-item"]')];
    const row = (label: string) => rows().find((r) => r.textContent?.trim() === label);
    const settled = (): Promise<void> => new Promise((r) => setTimeout(r, 50));
    /** A pointer highlights the row it hovers; the click picks the highlighted row. */
    const pick = async (el: HTMLElement): Promise<void> => {
        el.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, pointerType: 'mouse', clientX: 5, clientY: 5 }));
        await settled();
        el.click();
        await settled();
    };

    it('sits next to the Indicators button and shows an empty state', async () => {
        const ws = mountWorkspace();
        const btn = trigger(ws);
        expect(btn).not.toBeNull();
        expect(btn.previousElementSibling?.classList.contains('vela-widget-indicators')).toBe(true);
        btn.click();
        await until(() => row('Save indicator template…') !== undefined);
        expect(row('No saved templates')!.hasAttribute('data-disabled')).toBe(true);
    });

    it('lists the saved templates; choosing one applies it to the active chart', async () => {
        const ws = mountWorkspace();
        await ws.cell('c2')!.chart.ready();
        ws.setIndicatorTemplates([TREND, { name: 'Clean', indicators: { manifest: [], natives: [] } }]);
        ws.setActiveCell('c2');
        trigger(ws).click();
        await until(() => row('Clean') !== undefined);
        expect(row('Trend')).toBeDefined();
        await pick(row('Clean')!);
        expect(ledgerOf(ws, 'c2')).toEqual({ manifest: [], natives: [] });
        expect(ws.cell('c2')!.chart.indicators()).toHaveLength(0);
        expect(ledgerOf(ws, 'c1')!.natives).toContain('volume'); // the other chart is untouched
    });

    it('saves under the name typed in the dialog, and deletes from the Delete submenu', async () => {
        const ws = mountWorkspace();
        trigger(ws).click();
        await until(() => row('Save indicator template…') !== undefined);
        await pick(row('Save indicator template…')!);
        await until(() => document.querySelector('[data-vela-template-name] input') !== null);
        const input = document.querySelector<HTMLInputElement>('[data-vela-template-name] input')!;
        input.value = 'Mine';
        input.dispatchEvent(new Event('input'));
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        expect(ws.indicatorTemplates.map((t) => t.name)).toEqual(['Mine']);
        await settled();

        trigger(ws).click();
        await until(() => row('Mine') !== undefined);
        await pick(row('Delete template')!);
        const mine = () => rows().filter((r) => r.textContent?.trim() === 'Mine');
        await until(() => mine().length > 1);
        await pick(mine()[1]!); // the submenu's row, after the applying one
        expect(ws.indicatorTemplates).toEqual([]);
    });
});
