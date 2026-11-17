// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { FavoritesBar } from '../src/widget/favorites-bar';
import type { ToolbarDefinition } from '../src/core/drawings';

const def: ToolbarDefinition = {
    groups: [
        { id: 'lines', label: 'Lines', tools: [{ type: 'trendline', label: 'Trend Line', icon: '<svg></svg>' }, { type: 'hline', label: 'Horizontal Line', icon: '<svg></svg>' }] },
        { id: 'shapes', label: 'Shapes', tools: [{ type: 'box', label: 'Rectangle', icon: '<svg></svg>' }] },
    ],
};

describe('FavoritesBar', () => {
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
        expect(el.style.transform).toBe('none'); // no longer centered by the transform
        expect(el.dataset.dragging).toBe('1');
        window.dispatchEvent(new MouseEvent('pointerup'));
        expect(el.dataset.dragging).toBeUndefined();
        bar.setFavorites(['box', 'trendline']); // a re-render keeps the grip and where the bar was left
        expect(el.querySelector('.vela-favbar-grip')).toBe(grip);
        expect(el.style.transform).toBe('none');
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
});
