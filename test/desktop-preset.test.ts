// @vitest-environment jsdom
import { describe, it, expect, beforeEach, afterEach } from 'vitest';
import { loadPresetStorage } from '../desktop/shell/preset';

type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;
const withTauri = (invoke: Invoke): void => {
    (globalThis as { __TAURI__?: unknown }).__TAURI__ = { core: { invoke } };
};

describe('the chart preset store', () => {
    beforeEach(() => localStorage.clear());
    afterEach(() => delete (globalThis as { __TAURI__?: unknown }).__TAURI__);

    it('reads the saved file before the chart is built and writes every change back to it', async () => {
        const calls: Array<[string, Record<string, unknown> | undefined]> = [];
        withTauri(async (command, args) => {
            calls.push([command, args]);
            return command === 'read_preset' ? '{"layout":"1"}' : undefined;
        });
        const storage = await loadPresetStorage('vela-desktop-mt5');
        expect(storage.get('vela-desktop-mt5')).toBe('{"layout":"1"}'); // synchronous: no flash of defaults
        await storage.set('vela-desktop-mt5', '{"layout":"2"}');
        expect(calls).toEqual([
            ['read_preset', { key: 'vela-desktop-mt5' }],
            ['write_preset', { key: 'vela-desktop-mt5', value: '{"layout":"2"}' }],
        ]);
        expect(storage.get('vela-desktop-mt5')).toBe('{"layout":"2"}');
    });

    it('migrates what the webview stored before the file existed', async () => {
        localStorage.setItem('vela-desktop-mt5', '{"layout":"4"}');
        withTauri(async () => null);
        const storage = await loadPresetStorage('vela-desktop-mt5');
        expect(storage.get('vela-desktop-mt5')).toBe('{"layout":"4"}');
    });

    it('falls back to local storage when the file cannot be written, and works without the desktop shell', async () => {
        withTauri(async (command) => {
            if (command === 'write_preset') throw new Error('disk full');
            return null;
        });
        const storage = await loadPresetStorage('k');
        await storage.set('k', 'v');
        expect(localStorage.getItem('k')).toBe('v');
        delete (globalThis as { __TAURI__?: unknown }).__TAURI__;
        const plain = await loadPresetStorage('k2');
        await plain.set('k2', 'w');
        expect(localStorage.getItem('k2')).toBe('w');
        expect(plain.get('k2')).toBe('w');
    });
});
