// @vitest-environment jsdom
// Layout presets the grid canvas cannot express show as glyph tiles, three to a row, with the
// label as the tooltip; a preset without a glyph keeps the picker on labeled rows.
import { describe, it, expect, afterEach } from 'vitest';
import { LayoutPicker } from '../src/widget/layout-picker';

afterEach(() => document.body.replaceChildren());

function picker(presets: Array<{ id: string; label: string; checked: boolean; glyph?: string }>, picked: string[] = []): HTMLElement {
    const host = document.createElement('div');
    const trigger = document.createElement('button');
    host.appendChild(trigger);
    document.body.appendChild(host);
    const p = new LayoutPicker({
        trigger,
        host,
        shape: () => ({ rows: 1, cols: 1 }),
        presets: () => presets,
        onSelectGrid: () => {},
        onSelectPreset: (id) => picked.push(id),
        syncs: () => [],
        onToggleSync: () => {},
    });
    p.open();
    return host;
}

describe('layout picker presets', () => {
    it('renders glyph presets as labeled tiles that pick their layout', () => {
        const picked: string[] = [];
        const host = picker(
            [
                { id: '3-left', label: 'Big left, 2 right', checked: true, glyph: '<svg viewBox="0 0 16 16"></svg>' },
                { id: '3-top', label: 'Big top, 2 bottom', checked: false, glyph: '<svg viewBox="0 0 16 16"></svg>' },
            ],
            picked,
        );
        const list = host.querySelector<HTMLElement>('.vela-lp-presets')!;
        expect(list.dataset.tiles).toBe('1');
        const tiles = [...list.querySelectorAll<HTMLButtonElement>('.vela-lp-preset')];
        expect(tiles.map((b) => b.title)).toEqual(['Big left, 2 right', 'Big top, 2 bottom']);
        expect(tiles.map((b) => b.getAttribute('aria-label'))).toEqual(['Big left, 2 right', 'Big top, 2 bottom']);
        expect(tiles.every((b) => b.querySelector('svg') && b.textContent === '')).toBe(true);
        expect(tiles[0]!.dataset.checked).toBe('1');
        tiles[1]!.click();
        expect(picked).toEqual(['3-top']);
    });

    it('keeps text rows when a preset has no glyph', () => {
        const host = picker([{ id: 'custom', label: 'Custom', checked: false }]);
        const list = host.querySelector<HTMLElement>('.vela-lp-presets')!;
        expect(list.dataset.tiles).toBeUndefined();
        expect(list.querySelector('.vela-lp-preset')!.textContent).toBe('Custom');
    });
});
