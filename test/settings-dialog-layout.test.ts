// @vitest-environment jsdom
// The chart settings tabs: Symbol, Appearance, Status line, Scales, Advanced — each group in
// the tab it belongs to, under the id it had before, and the earlier tab names still land.
import { afterEach, beforeAll, describe, expect, it } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { VelaWorkspace } from '../src/workspace/VelaWorkspace';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
});

const settle = (): Promise<void> => new Promise((r) => setTimeout(r, 0));
let ws: VelaWorkspace | null = null;
afterEach(() => {
    ws?.destroy();
    ws = null;
    document.body.replaceChildren();
});

async function open(section?: string) {
    const host = document.createElement('div');
    document.body.append(host);
    ws = new VelaWorkspace(host, { layout: false } as never);
    const chart = ws.cells()[0]!.chart;
    chart.renderer.openSettings(section);
    await settle();
    const tabs = [...document.querySelectorAll<HTMLElement>('.vela-sd-tab')];
    const panes = [...document.querySelector('.vela-sd-pane')!.children] as HTMLElement[];
    /** The rail label of the tab whose pane holds `selector`. */
    const tabOf = (selector: string): string | undefined => {
        const i = panes.findIndex((p) => p.querySelector(selector));
        return tabs[i]?.textContent ?? undefined;
    };
    const shown = (): string | undefined => tabs[panes.findIndex((p) => p.style.display === 'block')]?.textContent ?? undefined;
    return { chart, tabs: tabs.map((t) => t.textContent), tabOf, shown };
}

describe('chart settings layout', () => {
    it('groups the settings into five tabs by what they change', async () => {
        const { tabs, tabOf } = await open();
        expect(tabs).toEqual(['Symbol', 'Appearance', 'Status line', 'Scales', 'Advanced']);
        expect(tabOf('[data-sd-id="symbol.type"]')).toBe('Symbol');
        expect(tabOf('[data-sd-id="canvas.background.color"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="canvas.grid.vertical"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="scales.crosshair.color"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="scales.price-scale.mode"]')).toBe('Scales');
        expect(tabOf('[data-sd-id="scales.price-scale.bid-ask-lines"]')).toBe('Scales');
        expect(tabOf('[data-sd-id="canvas.margins.right"]')).toBe('Scales');
        expect(tabOf('[data-sd-id="symbol.animation.zoom"]')).toBe('Advanced');
    });

    it('still opens on a tab by its earlier name', async () => {
        expect((await open('Canvas')).shown()).toBe('Appearance');
        ws?.destroy();
        expect((await open('Scales and lines')).shown()).toBe('Scales');
    });
});
