// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { dropTerminalInks, installFrameShade, nameSavedThemes, spring, DESKTOP_THEME } from '../desktop/shell/theme';
import { DARK_THEME } from '../src';
import { checkTheme } from '../src/ui';

const points = (easing: string): number[] => easing.slice('linear('.length, -1).split(', ').map(Number);

describe('desktop spring easing', () => {
    it('starts at rest and ends on its target', () => {
        for (const bounce of [0, 0.35]) {
            const p = points(spring(bounce));
            expect(p[0]).toBe(0);
            expect(p[p.length - 1]).toBe(1);
        }
    });

    it('never passes its target without bounce', () => {
        const p = points(spring(0));
        expect(Math.max(...p)).toBeLessThanOrEqual(1);
        for (let i = 1; i < p.length; i += 1) expect(p[i]).toBeGreaterThanOrEqual(p[i - 1]!);
    });

    it('passes its target, then settles, with bounce', () => {
        const p = points(spring(0.35));
        expect(Math.max(...p)).toBeGreaterThan(1.02);
        expect(Math.abs(p[p.length - 2]! - 1)).toBeLessThan(0.01);
    });
});

describe('desktop pastel theme', () => {
    it('names only tokens and parts the kit has, with readable contrast', () => {
        expect(checkTheme({ ...DESKTOP_THEME.ui, base: DESKTOP_THEME })).toEqual([]);
    });
});

const memory = (value: string | null) => {
    const store = { value, writes: 0 };
    return {
        store,
        storage: {
            get: () => store.value,
            set: (_key: string, next: string) => {
                store.value = next;
                store.writes++;
            },
        },
    };
};

const terminalChart = {
    rendererConfig: {
        layout: { background: '#0b0e13', textColor: '#8f98a6', fontFamily: "'IBM Plex Sans Variable', sans-serif", fontSize: 11 },
        grid: { vertLines: { visible: true, color: '#141920' } },
        candles: { upColor: '#12b886', downColor: '#ff00ff', bodyVisible: true },
        line: { color: '#3b82f6' },
    },
    drawings: { drawings: [{ style: { color: '#12b886' } }] },
};

describe('dropping the earlier dark look from saved presets', () => {
    it('drops its colors and font from every saved chart and keeps the rest', async () => {
        const { store, storage } = memory(JSON.stringify({ charts: [terminalChart], presets: [{ state: { charts: [terminalChart] } }] }));
        await dropTerminalInks(storage, 'k');
        const doc = JSON.parse(store.value!);
        for (const chart of [doc.charts[0], doc.presets[0].state.charts[0]]) {
            expect(chart.rendererConfig.layout).toEqual({ fontSize: 11 });
            expect(chart.rendererConfig.grid).toEqual({ vertLines: { visible: true } });
            // A color the user chose stays.
            expect(chart.rendererConfig.candles).toEqual({ downColor: '#ff00ff', bodyVisible: true });
            expect(chart.rendererConfig.line).toEqual({ color: '#3b82f6' });
            // Drawings are the user's own, whatever their color.
            expect(chart.drawings.drawings[0].style.color).toBe('#12b886');
        }
    });

    it('leaves a preset without the dark look, or one it cannot read, untouched', async () => {
        for (const value of [null, JSON.stringify({ charts: [{ rendererConfig: { layout: { background: DESKTOP_THEME.background } } }] }), '{#0b0e13']) {
            const { store, storage } = memory(value);
            await dropTerminalInks(storage, 'k');
            expect(store.writes).toBe(0);
            expect(store.value).toBe(value);
        }
    });

    it('drops the first Pastel palette too, so saved charts take the current one', async () => {
        const chart = { rendererConfig: { layout: { background: '#f4f4f6', fontSize: 11 }, candles: { upColor: '#2fb383', downColor: '#ec6a8c' } } };
        const { store, storage } = memory(JSON.stringify({ charts: [chart] }));
        await dropTerminalInks(storage, 'k');
        expect(JSON.parse(store.value!).charts[0].rendererConfig).toEqual({ layout: { fontSize: 11 }, candles: {} });
    });

    it('drops the second Pastel palette, so saved charts take the redesigned one', async () => {
        const chart = { rendererConfig: { layout: { background: '#eff5fb', textColor: '#62707f' }, grid: { vertLines: { color: '#e0e9f3' } }, candles: { upColor: '#6cc6b8', downColor: '#123456' } } };
        const { store, storage } = memory(JSON.stringify({ charts: [chart] }));
        await dropTerminalInks(storage, 'k');
        expect(JSON.parse(store.value!).charts[0].rendererConfig).toEqual({ layout: {}, grid: { vertLines: {} }, candles: { downColor: '#123456' } });
    });
});

describe('naming the theme of a workspace saved before themes were saved', () => {
    it('takes the theme its first chart’s background belongs to, in the workspace and in saved layouts', async () => {
        const state = { version: 1, layout: '1', charts: [{ id: 'c1', rendererConfig: { layout: { background: DARK_THEME.background } } }] };
        const { store, storage } = memory(JSON.stringify({ ...state, presets: [{ name: 'a', state }] }));
        await nameSavedThemes(storage, 'k');
        const doc = JSON.parse(store.value!);
        expect(doc.theme).toBe('dark');
        expect(doc.presets[0].state.theme).toBe('dark');
    });

    it('leaves a named theme, an unknown background and an unreadable preset alone', async () => {
        const docs = [
            JSON.stringify({ version: 1, theme: 'light', charts: [{ rendererConfig: { layout: { background: DARK_THEME.background } } }] }),
            JSON.stringify({ version: 1, charts: [{ rendererConfig: { layout: { background: '#777777' } } }] }),
            '{oops',
        ];
        for (const value of docs) {
            const { store, storage } = memory(value);
            await nameSavedThemes(storage, 'k');
            expect(store.writes).toBe(0);
        }
    });
});

describe('the Pastel frame as glass in the desktop app', () => {
    afterEach(() => {
        delete (globalThis as { __TAURI__?: unknown }).__TAURI__;
        document.documentElement.removeAttribute('data-vd-glass');
        document.body.replaceChildren();
    });

    const mount = (background: string): HTMLElement => {
        const shell = document.createElement('div');
        shell.style.backgroundColor = background;
        document.body.appendChild(shell);
        return shell;
    };

    it('asks the window for its acrylic backdrop on Pastel, clears the frame once it has it, and drops both on another theme', async () => {
        const setEffects = vi.fn(() => Promise.resolve());
        const clearEffects = vi.fn(() => Promise.resolve());
        (globalThis as { __TAURI__?: unknown }).__TAURI__ = { window: { getCurrentWindow: () => ({ setEffects, clearEffects }) } };
        const shell = mount(DESKTOP_THEME.background);
        installFrameShade(shell);
        expect(setEffects).toHaveBeenCalledWith(expect.objectContaining({ effects: ['acrylic'] }));
        await Promise.resolve();
        expect(document.documentElement.hasAttribute('data-vd-glass')).toBe(true);

        shell.style.backgroundColor = '#ffffff';
        shell.setAttribute('data-vela-theme', 'light');
        await new Promise((r) => setTimeout(r));
        expect(clearEffects).toHaveBeenCalled();
        expect(document.documentElement.hasAttribute('data-vd-glass')).toBe(false);
    });

    it('keeps the painted frame where the window cannot show a backdrop', async () => {
        const shell = mount(DESKTOP_THEME.background);
        installFrameShade(shell);
        await Promise.resolve();
        expect(document.documentElement.hasAttribute('data-vd-glass')).toBe(false);
    });
});
