// @vitest-environment jsdom
// The chart settings tabs: Appearance (with the chart type) and Advanced (with the scales and the
// status line) — each group in the tab it belongs to, under the id it had before, and the earlier
// tab names still land.
import { afterEach, beforeAll, describe, expect, it } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { VelaWorkspace } from '../src/workspace/VelaWorkspace';
import { registerSettingsSection } from '../src/plugin';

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
    it('groups the settings into two tabs: how the chart looks, and the rest', async () => {
        const { tabs, tabOf } = await open();
        expect(tabs).toEqual(['Appearance', 'Advanced']);
        expect(tabOf('[data-sd-id="symbol.type"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="canvas.background.color"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="canvas.grid.vertical"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="scales.crosshair.color"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="scales.price-scale.mode"]')).toBe('Advanced');
        expect(tabOf('[data-sd-id="scales.price-scale.bid-ask-lines"]')).toBe('Advanced');
        expect(tabOf('[data-sd-id="canvas.margins.right"]')).toBe('Advanced');
    });

    it('keeps colors and motion in Appearance, and what the chart reads out in Advanced', async () => {
        const { tabOf } = await open();
        expect(tabOf('[data-sd-id="symbol.animation.zoom"]')).toBe('Appearance');
        expect(tabOf('[data-sd-id="scales.price-scale.border-color"]')).toBe('Appearance');
        const advanced = [...document.querySelector('.vela-sd-pane')!.children][1]!;
        const titles = [...advanced.querySelectorAll('.vela-field-section')].map((t) => t.textContent);
        expect(titles.slice(0, 3)).toEqual(['Price scale', 'Price lines', 'Status line']);
    });

    it('still opens on a tab by its earlier name', async () => {
        expect((await open('Canvas')).shown()).toBe('Appearance');
        ws?.destroy();
        expect((await open('Scales and lines')).shown()).toBe('Advanced');
        ws?.destroy();
        expect((await open('Symbol')).shown()).toBe('Appearance');
        ws?.destroy();
        expect((await open('Scales')).shown()).toBe('Advanced');
    });

    it('shows a host text row and commits what the user types once they leave it', async () => {
        let value = 'old';
        const off = registerSettingsSection({
            id: 'test.text',
            title: 'Text test',
            rows: () => [{ kind: 'text', label: 'Token', id: 'token', placeholder: 'paste here', get: () => value, set: (v) => (value = v) }],
        });
        try {
            await open('Text test');
            const input = document.querySelector<HTMLInputElement>('input[placeholder="paste here"]');
            expect(input?.value).toBe('old');
            input!.value = 'new';
            input!.dispatchEvent(new Event('input'));
            expect(value).toBe('old');
            input!.dispatchEvent(new Event('blur'));
            expect(value).toBe('new');
        } finally {
            off();
        }
    });
});
