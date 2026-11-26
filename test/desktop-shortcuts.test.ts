// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { KeymapManager, chordOfEvent } from '../src/ui/keymap';
import { installShortcuts, setShortcut } from '../desktop/shell/shortcuts';
import type { VelaWorkspace } from '../src/workspace';

const press = (key: string, mods: { ctrl?: boolean; alt?: boolean; shift?: boolean } = {}): KeyboardEvent =>
    ({ key, code: '', ctrlKey: !!mods.ctrl, altKey: !!mods.alt, shiftKey: !!mods.shift, metaKey: false, preventDefault: vi.fn(), stopPropagation: vi.fn() }) as unknown as KeyboardEvent;

describe('recording a shortcut', () => {
    it('spells the keystroke as a chord, and waits past a modifier pressed alone', () => {
        expect(chordOfEvent(press('1', { alt: true }))).toBe('alt+1');
        expect(chordOfEvent(press(' ', { ctrl: true }))).toBe('ctrl+space');
        expect(chordOfEvent(press('R', { alt: true, shift: true }))).toBe('alt+shift+r');
        expect(chordOfEvent(press('Alt', { alt: true }))).toBeNull();
        expect(chordOfEvent(press('Control', { ctrl: true }))).toBeNull();
    });

    it('a recorded chord fires its action', () => {
        const km = new KeymapManager({ platform: 'other' });
        const run = vi.fn();
        km.register({ id: 'a', keys: 'f9', label: 'A', run });
        km.rebind('a', chordOfEvent(press(' ', { ctrl: true }))!);
        expect(km.handleKeydown(press(' ', { ctrl: true }))).toBe(true);
        expect(run).toHaveBeenCalledTimes(1);
    });
});

describe('desktop shortcuts', () => {
    const tab = (): VelaWorkspace => ({ keymap: new KeymapManager({ platform: 'other' }) }) as unknown as VelaWorkspace;
    const bindings = (play: () => void, select: () => void) => [
        { id: 'play', keys: ['alt+1', 'shift+arrowdown'], label: 'Play', run: play },
        { id: 'select', keys: 'alt+2', label: 'Select', run: select },
    ];

    it('a key set in one tab works in every tab, and a chord moves off the shortcut that had it', () => {
        localStorage.clear();
        const tabs = [tab(), tab()];
        const play = vi.fn();
        const select = vi.fn();
        for (const t of tabs) installShortcuts(t, bindings(play, select));

        setShortcut(tabs, 'select', 'alt+1');
        expect(tabs[1]!.keymap.handleKeydown(press('1', { alt: true }))).toBe(true);
        expect(select).toHaveBeenCalledTimes(1);
        expect(play).not.toHaveBeenCalled();
        // Play keeps its other key.
        expect(tabs[0]!.keymap.bindings().find((b) => b.id === 'play')?.keys).toEqual(['shift+arrowdown']);
        expect(JSON.parse(localStorage.getItem('vela-desktop-shortcuts')!)).toEqual({ select: ['alt+1'], play: ['shift+arrowdown'] });
    });

    it('a tab opened later takes the saved keys; a reset brings the default back, and none leaves it keyless', () => {
        const later = tab();
        const select = vi.fn();
        installShortcuts(later, bindings(vi.fn(), select));
        expect(later.keymap.bindings().find((b) => b.id === 'select')?.keys).toEqual(['alt+1']);

        setShortcut([later], 'select', null);
        expect(later.keymap.bindings().find((b) => b.id === 'select')?.keys).toEqual(['alt+2']);

        setShortcut([later], 'select', '');
        expect(later.keymap.handleKeydown(press('2', { alt: true }))).toBe(false);
        expect(select).not.toHaveBeenCalled();
    });
});
