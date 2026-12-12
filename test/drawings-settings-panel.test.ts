// @vitest-environment jsdom
// The full settings panel a drawing opens from its toolbar's gear: one layout for every tool,
// options that appear only when they apply, live edits that Cancel takes back, and the tool's
// styles one click away.
import { describe, it, expect, beforeAll, afterEach } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { createDrawing, deserializeDrawing, drawingTypes, applyToolDefaults, type Drawing, type FairValueGap, type FibRetracement, type FixedRangeVolumeProfile, type PositionTool, type DrawingToolDefaults, type DrawingToolTemplate, type DrawingTypeKey } from '../src/core/drawings';
import { DARK_THEME } from '../src/core/theme';
import { DrawingSettingsPopup, type SettingsActions } from '../src/renderers/native/drawings/DrawingSettingsPopup';

beforeAll(() => {
    Element.prototype.scrollIntoView ??= function () {}; // an open select scrolls its option into view
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
});

afterEach(() => {
    document.body.replaceChildren();
});

/** The dialog machine opens and closes on its own tick; wait for it. */
const settled = () => new Promise<void>((r) => setTimeout(r, 50));

const ANCHORS = [
    { time: Date.UTC(2026, 0, 5, 10), price: 100 },
    { time: Date.UTC(2026, 0, 5, 14), price: 120 },
    { time: Date.UTC(2026, 0, 5, 18), price: 110 },
    { time: Date.UTC(2026, 0, 5, 22), price: 130 },
    { time: Date.UTC(2026, 0, 6, 2), price: 105 },
];

/** A chart stand-in that, like the renderer, replaces the drawing with a fresh copy after every
 *  edit, and records what the panel asks of it. */
function chart(initial: Drawing) {
    let live = initial;
    const edits: number[] = [];
    const previews: Array<DrawingToolDefaults | null> = [];
    const applied: DrawingToolDefaults[] = [];
    let templates: DrawingToolTemplate[] = [];
    const sync = (): void => {
        live = deserializeDrawing(live.serialize())!;
        edits.push(1);
    };
    const actions: SettingsActions = {
        resolve: () => live,
        patch: (p) => {
            live.applySettings(p);
            sync();
        },
        restore: (doc) => {
            live = deserializeDrawing(doc)!;
            edits.push(1);
        },
        setLocked: () => {},
        reorder: () => {},
        duplicate: () => {},
        resetSettings: () => {},
        remove: () => {},
        templates: () => templates,
        saveTemplate: (name) => {
            templates = [...templates, { name, settings: { style: { ...live.style } } }];
        },
        removeTemplate: (name) => {
            templates = templates.filter((t) => t.name !== name);
        },
        applyToolSettings: (settings) => {
            applied.push(settings);
            applyToolDefaults(live, settings);
            sync();
        },
        preview: (settings) => previews.push(settings),
    };
    return { actions, live: () => live, edits, previews, applied };
}

function setup(drawing: Drawing, opts: { barMs?: number } = {}) {
    const host = document.createElement('div');
    document.body.append(host);
    const popup = new DrawingSettingsPopup(host, DARK_THEME, { chartBarMs: () => opts.barMs ?? 5 * 60_000, timeZone: () => 'UTC' });
    const c = chart(drawing);
    popup.open([drawing], null, c.actions);
    const $ = <T extends Element = HTMLElement>(sel: string): T | null => host.querySelector<T>(sel);
    const $$ = <T extends Element = HTMLElement>(sel: string): T[] => [...host.querySelectorAll<T>(sel)];
    const panel = (): HTMLElement | null => $('.vela-dsp');
    const openPanel = async (): Promise<void> => {
        $<HTMLButtonElement>('.vela-dpop [data-tip="Settings"]')!.click();
        await settled();
    };
    const tab = (title: string): HTMLButtonElement | undefined => $$<HTMLButtonElement>('.vela-dsp-tabs .vela-tab').find((b) => b.textContent === title && !b.hidden);
    /** Show a settings tab; its content is the panel's scroll area. */
    const openTab = async (title: string): Promise<HTMLElement> => {
        tab(title)!.click();
        await settled();
        return $<HTMLElement>('.vela-dsp-scroll')!;
    };
    const segButton = (group: string, label: string): HTMLButtonElement =>
        $$<HTMLButtonElement>(`.vela-dsp-seg[aria-label="${group}"] button`).find((b) => b.textContent === label || b.getAttribute('aria-label') === label)!;
    /** Open a line button's popover (color, width, dash) by the line's name. */
    const lineMenu = (title: string): void => $<HTMLButtonElement>(`.vela-dsp-lb[aria-label="${title}"]`)!.click();
    /** Pick an option of the select on the row with this label. */
    const choose = (rowLabel: string, option: string): void => {
        const r = $$('.vela-dsp-row').find((x) => x.querySelector('.vela-dsp-lab')?.textContent === rowLabel)!;
        r.querySelector<HTMLButtonElement>('.vela-select button')!.click();
        [...document.querySelectorAll<HTMLElement>('[data-slot~="select-item"]')].find((i) => i.textContent?.includes(option))!.click();
    };
    const footer = (label: string): HTMLButtonElement => $$<HTMLButtonElement>('.vela-dsp .vela-dialog-footer button').find((b) => b.textContent === label)!;
    return { host, popup, ...c, $, $$, panel, openPanel, tab, openTab, segButton, lineMenu, choose, footer };
}

const make = (type: DrawingTypeKey, extra: Partial<Parameters<typeof createDrawing>[1]> = {}): Drawing =>
    createDrawing(type, { id: 'd', paneId: 'price', anchors: ANCHORS.slice(0, 2), ...extra })!;

function type(field: HTMLTextAreaElement, value: string): void {
    for (let i = 1; i <= value.length; i += 1) {
        field.value = value.slice(0, i);
        field.dispatchEvent(new Event('input'));
    }
    field.dispatchEvent(new Event('blur'));
}

describe('the drawing settings panel', () => {
    it("every tool's toolbar has a settings button that opens the tool's full settings", () => {
        for (const meta of drawingTypes()) {
            const s = setup(createDrawing(meta.type, { id: meta.type, paneId: 'price', anchors: ANCHORS })!);
            s.$<HTMLButtonElement>('.vela-dpop [data-tip="Settings"]')!.click();
            expect(s.panel(), meta.type).not.toBeNull();
            expect(s.$('.vela-dsp .vela-dialog-title')?.textContent).toBe(meta.label);
            expect(s.tab('Visibility'), meta.type).toBeDefined();
            s.popup.destroy();
            document.body.replaceChildren();
        }
    }, 20_000); // walks every drawing type: seconds of DOM work, slower under a parallel run

    it('the Text tab leads with the look, then the words, then one alignment row once there are words', async () => {
        const s = setup(make('trendline'));
        await s.openPanel();
        const tab = await s.openTab('Text');
        const rows = [...tab.querySelector('.vela-dsp-block')!.children];
        expect(rows[0]!.querySelector('.vela-dsp-chip')).not.toBeNull(); // B and I sit in the first row
        expect(rows[1]!.querySelector('textarea')).not.toBeNull();
        const align = (): HTMLElement => s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === 'Alignment')!;
        expect(align().hidden).toBe(true);
        expect(align().querySelectorAll('.vela-select')).toHaveLength(2);

        const edits = s.edits.length;
        type(s.$<HTMLTextAreaElement>('.vela-dsp textarea')!, 'Weekly support');
        expect(s.live().text?.value).toBe('Weekly support');
        expect(s.edits.length - edits).toBe(1); // one undo step for the label, not one per key
        expect(align().hidden).toBe(false);

        s.choose('Alignment', 'Bottom');
        expect(s.live().text).toMatchObject({ vAlign: 'bottom' });
        const [, horizontal] = align().querySelectorAll<HTMLElement>('.vela-select');
        horizontal!.querySelector('button')!.click();
        [...document.querySelectorAll<HTMLElement>('[data-slot~="select-item"]')].find((i) => i.textContent?.includes('Right'))!.click();
        expect(s.live().text).toMatchObject({ hAlign: 'right', vAlign: 'bottom' });
        s.popup.destroy();
    });

    it('the timeframe list appears only for a custom choice, and All shows the drawing everywhere again', async () => {
        const s = setup(make('hline', { anchors: ANCHORS.slice(0, 1) }));
        await s.openPanel();
        const show = await s.openTab('Visibility');
        const grid = (): HTMLElement => show.querySelector('.vela-dsp-tf')!;
        expect(grid().hidden).toBe(true);

        s.segButton('Show on', '1H and up').click();
        expect(s.live().showOn).toEqual(['60', '240', 'D', 'W', 'M']);
        expect(grid().hidden).toBe(true);
        // The chart is on 5 minutes: the drawing is now hidden here, and the panel says so.
        expect(show.querySelector<HTMLElement>('.vela-dsp-note')!.hidden).toBe(false);

        s.segButton('Show on', 'Custom').click();
        expect(grid().hidden).toBe(false);
        const band = (label: string): HTMLButtonElement => [...grid().querySelectorAll('button')].find((b) => b.textContent === label)!;
        expect(band('5m').hasAttribute('data-here')).toBe(true);
        band('W').click();
        expect(s.live().showOn).toEqual(['60', '240', 'D', 'M']);

        s.segButton('Show on', 'All').click();
        expect(s.live().showOn).toBeUndefined();
        expect(grid().hidden).toBe(true);
        s.popup.destroy();
    });

    it('the timeframe choice follows a change made outside the panel, such as an undo', async () => {
        const s = setup(make('hline', { anchors: ANCHORS.slice(0, 1) }));
        await s.openPanel();
        const show = await s.openTab('Visibility');
        s.segButton('Show on', 'Intraday').click();
        expect(s.segButton('Show on', 'Intraday').getAttribute('aria-pressed')).toBe('true');

        s.actions.patch({ showOn: undefined });
        s.popup.syncPanel();
        expect(s.segButton('Show on', 'All').getAttribute('aria-pressed')).toBe('true');

        s.actions.patch({ showOn: ['D', 'W'] });
        s.popup.syncPanel();
        expect(s.segButton('Show on', 'Custom').getAttribute('aria-pressed')).toBe('true');
        s.popup.destroy();
    });

    it("a point's price can be typed, and its time reads like the time axis", async () => {
        const s = setup(make('trendline'));
        await s.openPanel();
        const points = await s.openTab('Coordinates');
        expect(points.querySelector('.vela-dsp-pt-t')?.textContent).toBe("Mon 5 Jan '26 10:00");
        const price = points.querySelector<HTMLInputElement>('input')!;
        price.value = '101.5';
        price.dispatchEvent(new Event('blur'));
        expect(s.live().anchors[0]!.price).toBe(101.5);
        s.popup.destroy();
    });

    it('Cancel puts back the look, the points and the timeframes the drawing had when the panel opened', async () => {
        const s = setup(make('trendline', { style: { lineColor: '#2962ff', lineWidth: 1, lineStyle: 'solid' } }));
        await s.openPanel();
        await s.openTab('Style');
        s.lineMenu('Line');
        s.segButton('Line width', '3px').click();
        s.choose('Extend', 'Extend right');
        await s.openTab('Visibility');
        s.segButton('Show on', 'Intraday').click();
        const price = (await s.openTab('Coordinates')).querySelector<HTMLInputElement>('input')!;
        price.value = '90';
        price.dispatchEvent(new Event('blur'));
        expect(s.live().style).toMatchObject({ lineWidth: 3, extendRight: true });

        s.footer('Cancel').click();
        await settled();
        expect(s.panel()).toBeNull();
        expect(s.live().style.lineWidth).toBe(1);
        expect(s.live().style.extendRight).toBeFalsy();
        expect(s.live().showOn).toBeUndefined();
        expect(s.live().anchors[0]!.price).toBe(100);
        s.popup.destroy();
    });

    it('lays the settings out in Style, Text, Coordinates and Visibility tabs, and reopens on the last one', async () => {
        const s = setup(make('box'));
        await s.openPanel();
        await s.openTab('Style');
        const visible = s.$$<HTMLButtonElement>('.vela-dsp-tabs .vela-tab').filter((b) => !b.hidden).map((b) => b.textContent);
        expect(visible).toEqual(['Style', 'Text', 'Coordinates', 'Visibility']);
        expect(s.$('.vela-dsp-lb[aria-label="Line"]')).not.toBeNull();
        const coords = await s.openTab('Coordinates');
        expect(coords.querySelectorAll('.vela-dsp-pt')).toHaveLength(2);
        expect(s.$('.vela-dsp-lb[aria-label="Line"]')).toBeNull();
        // The template menu sits at the footer's start, ahead of Cancel and OK.
        expect([...s.$('.vela-dsp .vela-dialog-footer')!.children].map((c) => c.textContent)).toEqual(['Template', '', 'Cancel', 'OK']);
        s.footer('OK').click();
        await settled();
        await s.openPanel();
        expect(s.$('.vela-dsp-scroll')!.querySelectorAll('.vela-dsp-pt')).toHaveLength(2);
        await s.openTab('Style');
        s.popup.destroy();
    });

    it('OK keeps the edits', async () => {
        const s = setup(make('box'));
        await s.openPanel();
        s.lineMenu('Line');
        s.segButton('Line style', 'Dashed').click();
        s.footer('OK').click();
        await settled();
        expect(s.panel()).toBeNull();
        expect(s.live().style.lineStyle).toBe('dashed');
        s.popup.destroy();
    });

    it("one button holds a line's color, width and dash, and draws them", async () => {
        const s = setup(make('trendline', { style: { lineColor: '#2962ff', lineWidth: 1, lineStyle: 'solid' } }));
        await s.openPanel();
        await s.openTab('Style');
        const btn = s.$<HTMLButtonElement>('.vela-dsp-lb[aria-label="Line"]')!;
        expect(btn.querySelector('path')?.getAttribute('stroke-width')).toBe('1');
        expect(s.$('.vela-dsp-seg[aria-label="Line width"]')).toBeNull();
        s.lineMenu('Line');
        const pop = s.$('.vela-dsp-lpop')!;
        expect(pop.querySelector('.vela-dsp-seg[aria-label="Line width"]')).not.toBeNull();
        expect(pop.querySelector('.vela-dsp-seg[aria-label="Line style"]')).not.toBeNull();
        s.segButton('Line width', '3px').click();
        s.segButton('Line style', 'Dashed').click();
        expect(s.live().style).toMatchObject({ lineWidth: 3, lineStyle: 'dashed' });
        expect(btn.querySelector('path')?.getAttribute('stroke-width')).toBe('3');
        expect(btn.querySelector('path')?.getAttribute('stroke-dasharray')).not.toBe('0');
        s.popup.destroy();
    });

    it("a rectangle's middle line is one row: its checkbox, its name and its line button", async () => {
        const s = setup(make('box'));
        await s.openPanel();
        await s.openTab('Style');
        const mid = s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === 'Middle line')!;
        expect(mid.hasAttribute('data-toggle')).toBe(true);
        expect(mid.firstElementChild?.classList.contains('vela-switch')).toBe(true);
        expect(mid.querySelectorAll('.vela-dsp-lb')).toHaveLength(1);
        const on = (s.live().serialize().props as { midline?: boolean }).midline;
        mid.querySelector<HTMLElement>('.vela-dsp-lab')!.click();
        expect((s.live().serialize().props as { midline?: boolean }).midline).toBe(!on);
        s.lineMenu('Middle line');
        s.segButton('Line width', '2px').click();
        expect((s.live().serialize().props as { midWidth?: number }).midWidth).toBe(2);
        s.popup.destroy();
    });

    it("a line's arrowheads sit on its Line row", async () => {
        const s = setup(make('trendline'));
        await s.openPanel();
        await s.openTab('Style');
        const line = s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === 'Line')!;
        const end = line.querySelector<HTMLButtonElement>('.vela-dsp-end[aria-label="Arrow"]')!;
        end.click();
        expect(s.live().style.arrowRight).toBe(true);
        expect(end.getAttribute('aria-pressed')).toBe('true');
        s.popup.destroy();
    });

    it("a volume profile's counting sits on an Inputs tab ahead of Style, and its levels are checkbox rows", async () => {
        const s = setup(make('fixedrangevp'));
        await s.openPanel();
        const visible = s.$$<HTMLButtonElement>('.vela-dsp-tabs .vela-tab').filter((b) => !b.hidden).map((b) => b.textContent);
        expect(visible[0]).toBe('Inputs');
        const labels = (): string[] => s.$$('.vela-dsp-scroll .vela-dsp-lab').map((l) => l.textContent ?? '');
        const inputs = await s.openTab('Inputs');
        expect(labels()).toEqual(['Row size', 'Volume', 'Value area %']);
        expect(inputs.querySelector('.vela-dsp-lb')).toBeNull();
        await s.openTab('Style');
        for (const l of ['Volume profile', 'Width %', 'Placement', 'Up/Down', 'Value area', 'Values', 'POC', 'VAH', 'VAL', 'Developing POC', 'Developing VA', 'Labels on price scale']) expect(labels()).toContain(l);
        expect(labels()).not.toContain('Row size');
        const vah = s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === 'VAH')!;
        expect(vah.hasAttribute('data-toggle')).toBe(true);
        s.lineMenu('VAH');
        s.segButton('Line style', 'Dotted').click();
        expect((s.live() as FixedRangeVolumeProfile).frvp.vahStyle).toBe('dotted');
        const values = s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === 'Values')!;
        const was = (s.live() as FixedRangeVolumeProfile).frvp.showValues;
        values.querySelector<HTMLElement>('.vela-switch')!.click();
        expect((s.live() as FixedRangeVolumeProfile).frvp.showValues).toBe(!was);
        s.popup.destroy();
    });

    it("a position's sizing sits on Inputs, and its stats are one dropdown of checkboxes", async () => {
        const s = setup(createDrawing('position', { id: 'p', paneId: 'price', anchors: ANCHORS.slice(0, 2) })!);
        await s.openPanel();
        const inputs = await s.openTab('Inputs');
        expect(inputs.textContent).toContain('Account size');
        expect(inputs.textContent).not.toContain('Compact stats mode');
        const style = await s.openTab('Style');
        expect(style.textContent).not.toContain('Account size');
        expect(style.textContent).toContain('Compact stats mode');
        const stats = s.$<HTMLButtonElement>('.vela-dsp-multi[aria-label="Stats"]')!;
        const before = stats.textContent;
        stats.click();
        const checks = s.$$('.vela-dsp-checks .vela-dsp-row');
        expect(checks).toHaveLength(11);
        const first = checks[0]!;
        const on = (s.live() as PositionTool).stats.tpPrice;
        first.querySelector<HTMLElement>('.vela-dsp-lab')!.click();
        expect((s.live() as PositionTool).stats.tpPrice).toBe(!on);
        expect(stats.textContent).not.toBe(before);
        s.popup.destroy();
    });

    it('hovering a style previews it without an edit, and clicking it applies it', async () => {
        const s = setup(make('trendline'));
        await s.openPanel();
        s.$<HTMLButtonElement>('.vela-dsp-style')!.click();
        const item = (name: string): HTMLElement => s.$$('.vela-dsp-mi').find((m) => m.textContent?.includes(name))!;
        const edits = s.edits.length;
        item('Resistance').dispatchEvent(new Event('pointerenter'));
        expect(s.previews[s.previews.length - 1]?.style?.lineWidth).toBe(2);
        item('Resistance').dispatchEvent(new Event('pointerleave'));
        expect(s.previews[s.previews.length - 1]).toBeNull();
        expect(s.edits.length).toBe(edits);

        item('Resistance').click();
        expect(s.applied).toHaveLength(1);
        expect(s.$('.vela-dsp-style')?.title).toBe('Style: Resistance');
        s.popup.destroy();
    });

    it('saves the current look under a name from the template dialog, and offers it in the menu', async () => {
        const s = setup(make('trendline', { style: { lineColor: '#ff8800', lineWidth: 2, lineStyle: 'solid' } }));
        await s.openPanel();
        s.$<HTMLButtonElement>('.vela-dsp-style')!.click();
        const rows = (): string[] => s.$$('.vela-dsp-menu[role="menu"] .vela-dsp-mi-t').map((n) => n.textContent ?? '');
        expect(rows().slice(0, 2)).toEqual(['Save drawing template as…', 'Apply default drawing template']);
        s.$$<HTMLButtonElement>('.vela-dsp-mi').find((m) => m.textContent === 'Save drawing template as…')!.click();
        const name = document.querySelector<HTMLInputElement>('.vela-dsp-tname input')!;
        const save = [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent === 'Save')!;
        expect(save.disabled).toBe(true); // nothing typed yet
        name.value = 'Weekly';
        name.dispatchEvent(new Event('input'));
        expect(save.disabled).toBe(false);
        name.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
        s.$<HTMLButtonElement>('.vela-dsp-style')!.click();
        expect(rows()).toContain('Weekly');
        expect(s.$('.vela-dsp-style')?.title).toBe('Style: Weekly');
        s.popup.destroy();
    });

    it('asks before a saved name replaces its template, and suggests the saved names as you type', async () => {
        const s = setup(make('trendline'));
        await s.openPanel();
        const saveAs = (typed: string): HTMLInputElement => {
            s.$<HTMLButtonElement>('.vela-dsp-style')!.click();
            s.$$<HTMLButtonElement>('.vela-dsp-mi').find((m) => m.textContent === 'Save drawing template as…')!.click();
            const all = document.querySelectorAll<HTMLInputElement>('.vela-dsp-tname input');
            const name = all[all.length - 1]!;
            name.value = typed;
            name.dispatchEvent(new Event('input'));
            return name;
        };
        const button = (text: string): HTMLButtonElement => [...document.querySelectorAll<HTMLButtonElement>('button')].filter((b) => b.textContent === text).pop()!;
        saveAs('Daily POI').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
        const name = saveAs('poi');
        expect([...document.querySelectorAll('.vela-dsp-tname-list .vela-dsp-mi-t')].map((n) => n.textContent)).toContain('Daily POI');
        name.value = 'Daily POI';
        name.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
        expect(document.querySelector('.vela-dsp-tname-msg')?.textContent).toBe('Drawing template "Daily POI" already exists. Do you really want to replace it?');
        button('No').click();
        expect(name.isConnected).toBe(true); // back to the name
        name.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
        button('Yes').click();
        s.$<HTMLButtonElement>('.vela-dsp-style')!.click();
        // The test store appends on every save, so a second row is the replace going through.
        expect(s.$$('.vela-dsp-menu[role="menu"] .vela-dsp-mi-t').filter((n) => n.textContent === 'Daily POI')).toHaveLength(2);
        s.popup.destroy();
    });

    it("a fib's settings list every level in two columns, the ones that are off included", async () => {
        const s = setup(make('fibretracement'));
        await s.openPanel();
        const cells = s.$$('.vela-dsp-lv-c');
        expect(cells.length).toBe((s.live() as FibRetracement).levels.length);
        expect(cells.filter((c) => !c.hasAttribute('data-off')).length).toBe(7);
        // jsdom does not apply rules inside `@layer`, so read the rule the panel declares.
        expect(document.getElementById('vela-dsp-styles')?.textContent).toMatch(/\.vela-dsp-lv\s*\{[^}]*grid-template-columns:\s*repeat\(2/);
        s.popup.destroy();
    });

    it('exposes the retracement log-price setting and applies it to the drawing', async () => {
        const s = setup(make('fibretracement'));
        await s.openPanel();
        const setting = s.$$('.vela-dsp-row').find((r) =>
            r.querySelector('.vela-dsp-lab')?.textContent === 'Fib levels based on log scale',
        )!;
        expect(setting).toBeDefined();
        expect((s.live() as FibRetracement).logScale).toBe(false);

        setting.querySelector<HTMLButtonElement>('.vela-switch')!.click();
        expect((s.live() as FibRetracement).logScale).toBe(true);
        expect(s.live().serialize().props?.logScale).toBe(true);
        s.popup.destroy();
    });

    it('choosing OTE swaps which levels are on, and editing a level clears the choice', async () => {
        const s = setup(make('fibretracement'));
        await s.openPanel();
        const pressed = (): string[] => s.$$('.vela-dsp-seg[aria-label="Level set"] button[aria-pressed="true"]').map((b) => b.textContent ?? '');
        expect(pressed()).toEqual(['Classic']);

        s.segButton('Level set', 'OTE').click();
        expect(pressed()).toEqual(['OTE']);
        const on = (): number[] => (s.live() as FibRetracement).levels.filter((l) => l.enabled).map((l) => l.ratio);
        expect(on()).toContain(0.705);
        expect(s.$$('.vela-dsp-lv-c').filter((c) => !c.hasAttribute('data-off')).length).toBe(on().length);

        // Switch a level off from the grid: the set is no longer the ready-made one.
        s.$<HTMLButtonElement>('.vela-dsp-lv-c:not([data-off]) .vela-switch')!.click();
        expect(pressed()).toEqual([]);
        s.popup.destroy();
    });

    it('a level edited in the grid keeps its controls, so a color picker open on one stays put', async () => {
        const s = setup(make('fibretracement'));
        await s.openPanel();
        const first = s.$('.vela-dsp-lv-c')!;
        first.querySelector<HTMLButtonElement>('.vela-color-field')!.click();
        const pick = document.querySelector<HTMLButtonElement>('.vela-color-field-pop button[data-c]')!;
        pick.focus(); // the picker portals outside the grid
        pick.click();
        expect((s.live() as FibRetracement).levels[0]!.color.toLowerCase()).toBe(pick.dataset.c!.toLowerCase());
        expect(s.$('.vela-dsp-lv-c')).toBe(first);
        expect(first.isConnected).toBe(true);

        s.segButton('Level set', 'OTE').click(); // a change from outside the grid rebuilds it
        expect(s.$('.vela-dsp-lv-c')).not.toBe(first);
        s.popup.destroy();
    });

    it('Gann Box settings keep time levels separate from price levels and persist angle toggles', async () => {
        const s = setup(make('gannbox'));
        await s.openPanel();
        const row = (label: string): HTMLElement => s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === label)!;
        row('Time level 0.25').querySelector<HTMLButtonElement>('.vela-switch')!.click();
        row('Angles').querySelector<HTMLButtonElement>('.vela-switch')!.click();
        const props = s.live().serialize().props!;
        expect(props.showAngles).toBe(true);
        expect((props.levels as Array<{ timeEnabled?: boolean }>)[1]!.timeEnabled).toBe(true);
        s.popup.destroy();
    });

    it('a retracement level can be set beyond the swing, as a negative ratio', async () => {
        const s = setup(make('fibretracement'));
        await s.openPanel();
        // The level's ratio field (each level's switch holds a checkbox too).
        const input = s.$$<HTMLInputElement>('.vela-dsp-lv-c input:not([type="checkbox"])')[1]!;
        input.value = '-0.5';
        input.dispatchEvent(new Event('blur'));
        expect((s.live() as FibRetracement).levels[1]!.ratio).toBe(-0.5);
        s.popup.destroy();
    });

    it('an option that matters only in one mode appears only in that mode', async () => {
        const s = setup(make('fairvaluegap', { anchors: ANCHORS.slice(0, 1) }));
        await s.openPanel();
        const flip = (): HTMLElement => s.$$('.vela-dsp-row').find((r) => r.querySelector('.vela-dsp-lab')?.textContent === 'Flip on close')!;
        expect(flip().hidden).toBe(false);
        s.actions.patch({ 'gap.extend': 'half' });
        s.popup.syncPanel();
        expect((s.live() as FairValueGap).gap.extend).toBe('half');
        expect(flip().hidden).toBe(true);
        s.actions.patch({ 'gap.extend': 'filled' });
        s.popup.syncPanel();
        expect(flip().hidden).toBe(false);
        s.popup.destroy();
    });

    it('a tool with several drawings selected has no settings panel', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const popup = new DrawingSettingsPopup(host, DARK_THEME);
        const a = make('trendline');
        const b = createDrawing('trendline', { id: 'e', paneId: 'price', anchors: ANCHORS.slice(0, 2) })!;
        popup.open([a, b], null, chart(a).actions);
        expect(host.querySelector('.vela-dpop [data-tip="Settings"]')).toBeNull();
        expect(popup.openPanel()).toBe(false);
        popup.destroy();
    });

    describe('where the panel opens', () => {
        /** A 1000 × 600 chart with the toolbar's box at `bar` and the panel measuring 360 × 360. */
        function laidOut(bar: { x: number; y: number }) {
            const restore: Array<() => void> = [];
            const stub = (proto: object, key: string, get: (el: HTMLElement) => number): void => {
                const prev = Object.getOwnPropertyDescriptor(proto, key);
                Object.defineProperty(proto, key, { configurable: true, get() { return get(this as HTMLElement); } });
                restore.push(() => (prev ? Object.defineProperty(proto, key, prev) : delete (proto as Record<string, unknown>)[key]));
            };
            const isHost = (el: HTMLElement): boolean => el.dataset.host != null;
            stub(HTMLElement.prototype, 'clientWidth', (el) => (isHost(el) ? 1000 : 0));
            stub(HTMLElement.prototype, 'clientHeight', (el) => (isHost(el) ? 600 : 0));
            stub(HTMLElement.prototype, 'offsetWidth', (el) => (el.classList.contains('vela-dsp') ? 360 : 0));
            stub(HTMLElement.prototype, 'offsetHeight', (el) => (el.classList.contains('vela-dsp') ? 360 : 0));
            const rect = Element.prototype.getBoundingClientRect;
            Element.prototype.getBoundingClientRect = function (this: Element) {
                if (this.classList.contains('vela-dpop')) return { left: bar.x, top: bar.y, width: 330, height: 40, right: bar.x + 330, bottom: bar.y + 40, x: bar.x, y: bar.y } as DOMRect;
                return rect.call(this);
            };
            restore.push(() => (Element.prototype.getBoundingClientRect = rect));
            return () => restore.forEach((fn) => fn());
        }

        async function openAt(bar: { x: number; y: number }, drawing: { x: number; y: number; w: number; h: number }) {
            const undo = laidOut(bar);
            try {
                const host = document.createElement('div');
                host.dataset.host = '';
                document.body.append(host);
                const popup = new DrawingSettingsPopup(host, DARK_THEME, { chartBarMs: () => 5 * 60_000, timeZone: () => 'UTC' });
                popup.open([make('trendline')], drawing, chart(make('trendline')).actions);
                host.querySelector<HTMLButtonElement>('.vela-dpop [data-tip="Settings"]')!.click();
                await settled();
                const panel = host.querySelector<HTMLElement>('.vela-dsp')!;
                const at = { left: panel.style.left, top: panel.style.top, bottom: panel.style.bottom };
                popup.destroy();
                return at;
            } finally {
                undo();
            }
        }

        it("opens right under the drawing's toolbar when the toolbar sits at the top of the chart", async () => {
            const at = await openAt({ x: 40, y: 20 }, { x: 200, y: 120, w: 400, h: 80 });
            expect(at).toEqual({ left: '40px', top: '68px', bottom: '' });
        });

        it('opens above the toolbar, clear of the drawing, when the toolbar sits above a drawing low on the chart', async () => {
            const at = await openAt({ x: 300, y: 420 }, { x: 300, y: 480, w: 300, h: 80 });
            expect(at).toEqual({ left: '300px', top: '', bottom: '188px' });
        });

        it('stays inside the chart when the toolbar is near its right edge', async () => {
            const at = await openAt({ x: 900, y: 20 }, { x: 800, y: 120, w: 150, h: 80 });
            expect(at.left).toBe('636px');
        });
    });
});
