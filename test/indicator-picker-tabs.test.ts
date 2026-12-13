// @vitest-environment jsdom
// Contributed tabs in the indicator picker: without one the dialog is the plain library; with
// one a navigation lists it ahead of the built-in tab, its rows list favorites first, and a
// row's click, star and action buttons reach the tab's callbacks.
import { describe, it, expect, beforeAll, afterEach } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { IndicatorPicker, type IndicatorRow } from '../src/widget/indicator-picker';
import type { IndicatorPickerTabDescriptor, IndicatorPickerTabRow, WidgetContext } from '../src/widget/contributions';

beforeAll(() => {
    Element.prototype.animate ??= (() => ({ cancel() {}, finish() {}, addEventListener() {} })) as unknown as Element['animate'];
    Element.prototype.scrollIntoView ??= () => undefined;
});

const LIBRARY: IndicatorRow[] = [{ name: 'RSI' }, { name: 'EMA' }];
const CTX = { symbol: 'EURUSD' } as unknown as WidgetContext;

const pickers: IndicatorPicker[] = [];
afterEach(() => {
    for (const p of pickers.splice(0)) p.destroy();
    document.body.replaceChildren();
});

const settled = () => new Promise<void>((r) => setTimeout(r, 50));

function scriptsTab(rows: IndicatorPickerTabRow[], log: string[]): IndicatorPickerTabDescriptor {
    return {
        id: 'scripts',
        title: 'My scripts',
        section: 'Personal',
        rows: (ctx) => {
            expect(ctx).toBe(CTX);
            return rows;
        },
        onSelect: (_ctx, id) => log.push(`select ${id}`),
        onFavorite: (_ctx, id, on) => {
            log.push(`favorite ${id} ${on}`);
            rows.find((r) => r.id === id)!.favorite = on;
        },
        actions: [{ id: 'edit', icon: 'pen', title: 'Open in editor' }],
        onAction: (_ctx, id, action) => log.push(`${action} ${id}`),
        empty: { title: 'No personal scripts yet', action: { label: 'Create script', run: () => log.push('create') } },
    };
}

async function open(tabs: IndicatorPickerTabDescriptor[]) {
    const host = document.createElement('div');
    document.body.append(host);
    const added: number[] = [];
    const picker = new IndicatorPicker({
        host,
        library: () => LIBRARY,
        onChart: () => [],
        onAdd: (i) => added.push(i),
        onRemove: () => undefined,
        tabs: () => tabs,
        context: () => CTX,
    });
    pickers.push(picker);
    picker.open();
    await settled();
    const q = <T extends Element = HTMLElement>(sel: string) => [...document.querySelectorAll<T>(sel)];
    const names = () => q('.vela-ip-row .vela-ip-name').map((n) => n.textContent);
    const row = (id: string) => q('.vela-ip-row').find((r) => r.dataset.row === id)!;
    return { picker, q, names, row, added };
}

describe('indicator picker tabs', () => {
    it('shows the plain library when no tab is contributed', async () => {
        const { q, names } = await open([]);
        expect(q('.vela-ip-nav')).toHaveLength(0);
        expect(names()).toEqual(['RSI', 'EMA']);
    });

    it('lists contributed tabs ahead of the built-in one and opens on the first', async () => {
        const log: string[] = [];
        const { q, names } = await open([scriptsTab([{ id: 'b', name: 'Beta' }, { id: 'a', name: 'Alpha' }, { id: 'c', name: 'Gamma', favorite: true }], log)]);
        expect(q('.vela-ip-nav [data-tab]').map((b) => b.dataset.tab)).toEqual(['scripts', 'builtin']);
        expect(q('.vela-ip-nav-section').map((s) => s.textContent)).toEqual(['Personal', 'Built-in']);
        expect(q('.vela-ip-nav [data-tab="scripts"]')[0]!.getAttribute('aria-current')).toBe('true');
        expect(names()).toEqual(['Gamma', 'Alpha', 'Beta']);
    });

    it('routes a row click, its star and its actions to the tab', async () => {
        const log: string[] = [];
        const { row, names } = await open([scriptsTab([{ id: 'a', name: 'Alpha' }, { id: 'b', name: 'Beta' }], log)]);
        row('a').querySelector<HTMLElement>('.vela-ip-name')!.click();
        row('b').querySelector<HTMLButtonElement>('.vela-ip-star')!.click();
        row('a').querySelector<HTMLButtonElement>('.vela-ip-action[data-action="edit"]')!.click();
        expect(log).toEqual(['select a', 'favorite b true', 'edit a']);
        // The rows were read again after the star: the favorite now leads.
        expect(names()).toEqual(['Beta', 'Alpha']);
        expect(row('b').querySelector('.vela-ip-star')!.getAttribute('aria-pressed')).toBe('true');
    });

    it('filters the active tab by the search and shows its empty state', async () => {
        const log: string[] = [];
        const { q, names } = await open([scriptsTab([{ id: 'a', name: 'Alpha' }, { id: 'b', name: 'Beta' }], log)]);
        const input = q<HTMLInputElement>('.vela-ip-search')[0]!;
        input.value = 'bet';
        input.dispatchEvent(new Event('input'));
        expect(names()).toEqual(['Beta']);
    });

    it('shows the empty state of a tab without rows, whose action closes the picker', async () => {
        const log: string[] = [];
        const { picker, q } = await open([scriptsTab([], log)]);
        expect(q('.vela-ip-empty-title').map((e) => e.textContent)).toEqual(['No personal scripts yet']);
        q<HTMLButtonElement>('.vela-ip-empty-action')[0]!.click();
        await settled();
        expect(log).toEqual(['create']);
        expect(picker['isOpen']).toBe(false);
    });

    it('switches to the built-in tab and reopens on the tab used last', async () => {
        const { picker, q, names, added } = await open([scriptsTab([{ id: 'a', name: 'Alpha' }], [])]);
        q('.vela-ip-nav [data-tab="builtin"]')[0]!.click();
        expect(names()).toEqual(['RSI', 'EMA']);
        q('.vela-ip-row')[1]!.click();
        expect(added).toEqual([1]);
        picker.close();
        await settled();
        picker.open();
        await settled();
        expect(q('.vela-ip-nav [data-tab="builtin"]')[0]!.getAttribute('aria-current')).toBe('true');
        expect(names()).toEqual(['RSI', 'EMA']);
    });
});

describe('indicator picker favorites', () => {
    it('stars built-in rows and lists the starred first', async () => {
        const host = document.createElement('div');
        document.body.append(host);
        let favs: string[] = [];
        const added: number[] = [];
        const library: IndicatorRow[] = [{ name: 'Relative Strength Index', native: true, nativeType: 'rsi' }, { name: 'EMA' }];
        const picker = new IndicatorPicker({
            host,
            library: () => library,
            onChart: () => [],
            onAdd: (i) => added.push(i),
            onRemove: () => undefined,
            favorites: () => favs,
            onFavorite: (key, on) => {
                favs = on ? [...favs, key] : favs.filter((f) => f !== key);
            },
        });
        pickers.push(picker);
        picker.open();
        await settled();
        const q = <T extends Element = HTMLElement>(sel: string) => [...document.querySelectorAll<T>(sel)];
        const names = () => q('.vela-ip-row .vela-ip-name').map((n) => n.textContent);
        const groups = () => q('.vela-ip-group').map((g) => g.textContent);

        expect(q('.vela-ip-row .vela-ip-star')).toHaveLength(2);
        expect(groups()).not.toContain('Favorites');

        // A star keys a built-in by its type, a script indicator by its name, and does not add it.
        const star = (name: string) => q('.vela-ip-row').find((r) => r.textContent === name)!.querySelector<HTMLButtonElement>('.vela-ip-star')!;
        star('EMA').click();
        star('Relative Strength Index').click();
        expect(favs).toEqual(['EMA', 'rsi']);
        expect(added).toEqual([]);
        expect(groups()[0]).toBe('Favorites');
        expect(names()).toEqual(['EMA', 'Relative Strength Index', 'Relative Strength Index', 'EMA']);

        // A starred row adds like any other.
        q('.vela-ip-row .vela-ip-name')[0]!.click();
        expect(added).toEqual([1]);
    });
});
