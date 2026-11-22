// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { FavoritesBar } from '../src/widget/favorites-bar';
import type { ToolbarDefinition } from '../src/core/drawings';

const def: ToolbarDefinition = {
    groups: [
        { id: 'lines', label: 'Lines', tools: [{ type: 'trendline', label: 'Trend Line', icon: '<svg></svg>' }, { type: 'hline', label: 'Horizontal Line', icon: '<svg></svg>' }] },
        { id: 'shapes', label: 'Shapes', tools: [{ type: 'box', label: 'Rectangle', icon: '<svg></svg>' }] },
    ],
};

/** jsdom has no layout: give an element a fixed box. */
function box(el: HTMLElement, left: number, top: number, width: number, height: number): void {
    el.getBoundingClientRect = () => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) });
    for (const [k, v] of [['clientWidth', width], ['clientHeight', height], ['offsetWidth', width], ['offsetHeight', height]] as const) {
        Object.defineProperty(el, k, { configurable: true, value: v });
    }
}

/** A 1000×600 shell whose chart grid sits at (50, 40), 900×500 — a 200×36 bar placed by its inline left/top. */
function shell(): { root: HTMLElement; grid: HTMLElement; el: HTMLElement; bar: FavoritesBar } {
    const root = document.createElement('div');
    const grid = document.createElement('div');
    root.append(grid);
    document.body.append(root);
    box(root, 0, 0, 1000, 600);
    box(grid, 50, 40, 900, 500);
    const bar = new FavoritesBar(root, () => {}, null, null, grid);
    const el = root.querySelector<HTMLElement>('.vela-favbar')!;
    box(el, 0, 0, 200, 36);
    el.getBoundingClientRect = () => {
        const left = parseFloat(el.style.left) || 0;
        const top = parseFloat(el.style.top) || 0;
        return { left, top, width: 200, height: 36, right: left + 200, bottom: top + 36, x: left, y: top, toJSON: () => ({}) };
    };
    bar.setDefinition(def);
    return { root, grid, el, bar };
}

function dragGrip(el: HTMLElement, from: [number, number], to: [number, number]): void {
    el.querySelector('.vela-favbar-grip')!.dispatchEvent(new MouseEvent('pointerdown', { button: 0, clientX: from[0], clientY: from[1], bubbles: true }));
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: to[0], clientY: to[1] }));
    window.dispatchEvent(new MouseEvent('pointerup'));
}

const pos = (el: HTMLElement): [number, number] => [parseFloat(el.style.left), parseFloat(el.style.top)];

describe('FavoritesBar', () => {
    beforeEach(() => localStorage.clear());
    afterEach(() => vi.unstubAllGlobals());

    it('is hidden until a tool is starred, then lists the starred tools in order', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const bar = new FavoritesBar(host, () => {});
        bar.setDefinition(def);
        const el = host.querySelector<HTMLElement>('.vela-favbar')!;
        expect(el.hidden).toBe(true);
        bar.setFavorites(['box', 'trendline']);
        expect(el.hidden).toBe(false);
        expect([...el.querySelectorAll<HTMLElement>('.vela-favbar-btn')].map((b) => b.dataset.tool)).toEqual(['box', 'trendline']);
        bar.setFavorites([]);
        expect(el.hidden).toBe(true);
    });

    it('arms a tool on press, disarms it on a second press, and marks the armed one', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const armed: Array<string | null> = [];
        const bar = new FavoritesBar(host, (type) => armed.push(type));
        bar.setDefinition(def);
        bar.setFavorites(['hline']);
        const btn = host.querySelector<HTMLButtonElement>('.vela-favbar-btn')!;
        btn.click();
        bar.setActiveTool('hline');
        expect(btn.dataset.active).toBe('1');
        btn.click();
        expect(armed).toEqual(['hline', null]);
    });

    it('skips a starred tool the toolbar does not offer', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const bar = new FavoritesBar(host, () => {});
        bar.setDefinition(def);
        bar.setFavorites(['gannbox']);
        expect(host.querySelector<HTMLElement>('.vela-favbar')!.hidden).toBe(true);
    });

    it('the grip drags the bar off its centered default; a lone grip is not a bar', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const bar = new FavoritesBar(host, () => {});
        bar.setDefinition(def);
        const el = host.querySelector<HTMLElement>('.vela-favbar')!;
        expect(el.hidden).toBe(true);
        bar.setFavorites(['box']);
        const grip = el.querySelector<HTMLElement>('.vela-favbar-grip')!;
        expect(grip).not.toBeNull();
        grip.dispatchEvent(new MouseEvent('pointerdown', { button: 0, clientX: 10, clientY: 10, bubbles: true }));
        window.dispatchEvent(new MouseEvent('pointermove', { clientX: 0, clientY: 0 }));
        expect(el.style.left).toBe('0px');
        expect(el.dataset.dragging).toBe('1');
        window.dispatchEvent(new MouseEvent('pointerup'));
        expect(el.dataset.dragging).toBeUndefined();
        bar.setFavorites(['box', 'trendline']); // a re-render keeps the grip and where the bar was left
        expect(el.querySelector('.vela-favbar-grip')).toBe(grip);
        expect(el.style.left).toBe('0px');
    });

    it('a sideways drag on a tool reorders the bar and reports the order; the release is not a click', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const armed: Array<string | null> = [];
        const orders: string[][] = [];
        const bar = new FavoritesBar(host, (type) => armed.push(type), null, (types) => orders.push(types));
        bar.setDefinition(def);
        bar.setFavorites(['trendline', 'hline', 'box']);
        const el = host.querySelector<HTMLElement>('.vela-favbar')!;
        const btns = [...el.querySelectorAll<HTMLButtonElement>('.vela-favbar-btn')];
        // jsdom has no layout: give each tool a 30px slot.
        btns.forEach((b, i) => {
            b.getBoundingClientRect = () => ({ left: i * 30, width: 30, right: i * 30 + 30, top: 0, bottom: 30, height: 30, x: i * 30, y: 0, toJSON: () => ({}) });
        });
        const first = btns[0]!;
        first.dispatchEvent(new MouseEvent('pointerdown', { button: 0, clientX: 15, clientY: 15, bubbles: true }));
        window.dispatchEvent(new MouseEvent('pointermove', { clientX: 16 })); // inside the slop: still a press
        expect(first.dataset.reordering).toBeUndefined();
        window.dispatchEvent(new MouseEvent('pointermove', { clientX: 80 })); // past the box's midpoint
        expect(el.dataset.reordering).toBe('1');
        window.dispatchEvent(new MouseEvent('pointerup'));
        first.click();
        expect(orders).toEqual([['hline', 'box', 'trendline']]);
        expect(armed).toEqual([]);
        expect(el.dataset.reordering).toBeUndefined();
    });

    it('Alt+Arrow moves the focused tool one place', () => {
        const host = document.createElement('div');
        document.body.append(host);
        const orders: string[][] = [];
        const bar = new FavoritesBar(host, () => {}, null, (types) => orders.push(types));
        bar.setDefinition(def);
        bar.setFavorites(['trendline', 'hline']);
        const second = host.querySelectorAll<HTMLButtonElement>('.vela-favbar-btn')[1]!;
        second.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', altKey: true }));
        second.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', altKey: true })); // already first
        expect(orders).toEqual([['hline', 'trendline']]);
    });

    it('starts centered near the top of the grid, in shell pixels', () => {
        const { el, bar } = shell();
        bar.setFavorites(['box']);
        expect(pos(el)).toEqual([50 + (900 - 200) / 2, 40 + 8]);
    });

    it('drags anywhere in the shell — over the bars outside the grid — and keeps inside it', () => {
        const { el, bar } = shell();
        bar.setFavorites(['box']);
        // Grab 10px into the bar, drop it over the top-left corner: above the grid's top and left of it.
        dragGrip(el, [410, 53], [30, 15]);
        expect(pos(el)).toEqual([20, 10]);
        expect(JSON.parse(localStorage.getItem('vela.favoritesBar.shellPosition')!)).toEqual({ left: 20, top: 10 });
        dragGrip(el, [30, 15], [5000, 5000]);
        expect(pos(el)).toEqual([1000 - 200, 600 - 36]);
    });

    it('a resize pulls the bar back inside the shell; growing back returns it to its spot', () => {
        let onResize = (): void => {};
        vi.stubGlobal(
            'ResizeObserver',
            class {
                constructor(cb: () => void) {
                    onResize = cb;
                }
                observe(): void {}
                disconnect(): void {}
            },
        );
        const { root, el, bar } = shell();
        bar.setFavorites(['box']);
        dragGrip(el, [410, 53], [5000, 5000]);
        expect(pos(el)).toEqual([800, 564]);
        box(root, 0, 0, 500, 300);
        onResize();
        expect(pos(el)).toEqual([300, 264]);
        box(root, 0, 0, 1000, 600);
        onResize();
        expect(pos(el)).toEqual([800, 564]);
    });

    it('a spot saved in grid pixels lands at the same place in the shell', () => {
        localStorage.setItem('vela.favoritesBar.position', JSON.stringify({ left: 100, top: 20 }));
        const { el, bar } = shell();
        bar.setFavorites(['box']);
        expect(pos(el)).toEqual([150, 60]);
    });
});
