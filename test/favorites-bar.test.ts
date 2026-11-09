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
});
