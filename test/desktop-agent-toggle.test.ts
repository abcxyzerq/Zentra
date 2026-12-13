// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';

let rows: Array<{ set(v: boolean): void; get(): boolean }> = [];
vi.mock('../src/plugin', () => ({ registerSettingsSection: (s: { rows(): typeof rows }) => void (rows = s.rows()) }));
const { installAgents } = await import('../desktop/agent');

const flush = () => new Promise((r) => setTimeout(r, 0));

describe('Allow agents toggle', () => {
    let enables: Array<{ on: boolean; done(): void }>;
    let listeners: number;
    let unlistened: number;
    beforeEach(() => {
        localStorage.clear();
        enables = [];
        listeners = 0;
        unlistened = 0;
        (globalThis as { __TAURI__?: unknown }).__TAURI__ = {
            core: {
                invoke: (cmd: string, args?: { on: boolean }) =>
                    cmd === 'agent_enable' ? new Promise((res) => enables.push({ on: args!.on, done: () => res(18769) })) : Promise.resolve(null),
            },
            event: { listen: async () => (listeners++, () => void unlistened++) },
        };
        installAgents({ tabs: () => undefined, scripts: {} as never, titlebar: document.createElement('div') });
    });

    it('on then off quickly ends off, with no bridge and false persisted', async () => {
        rows[0]!.set(true);
        rows[0]!.set(false);
        await flush();
        enables[0]!.done();
        await flush();
        enables[1]!.done();
        await flush();
        expect(enables.map((e) => e.on)).toEqual([true, false]);
        expect(listeners).toBe(unlistened);
        expect(rows[0]!.get()).toBe(false);
        expect(localStorage.getItem('zentra.agents.enabled')).toBe('false');
    });

    it('on twice installs the bridge once', async () => {
        rows[0]!.set(true);
        rows[0]!.set(true);
        await flush();
        enables[0]!.done();
        await flush();
        expect(enables).toHaveLength(1);
        expect(listeners).toBe(1);
    });
});
