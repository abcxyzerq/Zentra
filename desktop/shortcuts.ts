import { registerSettingsSection, type SettingsSectionRow } from '../src/plugin';
import type { VelaWorkspace } from '../src/workspace';
import type { KeyBindingDescriptor } from '../src/ui/keymap';
import type { Tabs } from './tabs';

const KEY = 'vela-desktop-shortcuts';

/** The keys the user set per shortcut id ([] for none); a shortcut absent keeps its default. */
type Rebinds = Record<string, string[]>;

function load(): Rebinds {
    try {
        const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null') as unknown;
        const out: Rebinds = {};
        if (raw && typeof raw === 'object') {
            for (const [id, keys] of Object.entries(raw)) if (Array.isArray(keys) && keys.every((k) => typeof k === 'string')) out[id] = keys;
        }
        return out;
    } catch {
        return {};
    }
}

let rebinds: Rebinds | null = null;
const stored = (): Rebinds => (rebinds ??= load());

/** The tab shortcuts; `tabs` is read when one fires (the first tabs are built before it exists). */
export function tabShortcuts(tabs: () => Tabs | undefined): KeyBindingDescriptor[] {
    const category = 'Tabs';
    return [
        { id: 'desktop.tabs.new', keys: 'mod+t', label: 'New tab', category, run: () => tabs()?.add() },
        { id: 'desktop.tabs.close', keys: 'mod+w', label: 'Close tab', category, run: () => tabs()?.close() },
        { id: 'desktop.tabs.next', keys: ['ctrl+tab', 'ctrl+pagedown'], label: 'Next tab', category, run: () => tabs()?.cycle(1) },
        { id: 'desktop.tabs.previous', keys: ['ctrl+shift+tab', 'ctrl+pageup'], label: 'Previous tab', category, run: () => tabs()?.cycle(-1) },
    ];
}

/** Adds `bindings` to `workspace`'s shortcuts and puts the user's own keys on all of them. */
export function installShortcuts(workspace: VelaWorkspace, bindings: readonly KeyBindingDescriptor[]): void {
    for (const b of bindings) workspace.keymap.register(b);
    for (const [id, keys] of Object.entries(stored())) workspace.keymap.rebind(id, keys);
}

/**
 * Sets shortcut `id` to `chord` in every tab and keeps it across restarts: '' leaves it with
 * no keys, null takes it back to its default. A chord is one action's: it comes off any other
 * shortcut that had it.
 */
export function setShortcut(workspaces: readonly VelaWorkspace[], id: string, chord: string | null): void {
    const map = stored();
    const touched = new Set([id]);
    if (chord === null) delete map[id];
    else map[id] = chord ? [chord] : [];
    const keymap = workspaces[0]?.keymap;
    if (keymap && chord) {
        keymap.rebind(id, [chord]);
        const all = keymap.bindings();
        const shown = all.find((b) => b.id === id)?.display[0];
        for (const b of all) {
            if (b.id === id || !b.display.includes(shown ?? '')) continue;
            map[b.id] = b.keys.filter((_, i) => b.display[i] !== shown);
            touched.add(b.id);
        }
    }
    try {
        localStorage.setItem(KEY, JSON.stringify(map));
    } catch {
        // storage blocked: the keys hold until the app closes
    }
    for (const w of workspaces) for (const t of touched) w.keymap.rebind(t, map[t] ?? null);
}

/** A Shortcuts tab in the chart settings: every shortcut of the tab, by group, each one rebindable. */
export function registerShortcutSettings(workspaces: () => VelaWorkspace[]): () => void {
    return registerSettingsSection({
        id: 'desktop.shortcuts',
        title: 'Shortcuts',
        placement: 'end',
        rows: (chart) => {
            const all = workspaces();
            const own = all.find((w) => w.cells().some((c) => c.chart === chart)) ?? all[0];
            if (!own) return null;
            const display = (id: string): string => own.keymap.bindings(own.i18n).find((b) => b.id === id)?.display.join(', ') ?? '';
            const rows: SettingsSectionRow[] = [];
            const groups = new Map<string, SettingsSectionRow[]>();
            for (const b of own.keymap.bindings(own.i18n)) {
                let group = groups.get(b.category);
                if (!group) groups.set(b.category, (group = []));
                group.push({ kind: 'shortcut', id: b.id, label: b.label, get: () => display(b.id), set: (chord) => setShortcut(workspaces(), b.id, chord) });
            }
            for (const [category, group] of groups) rows.push({ kind: 'heading', label: category, id: `group-${category.toLowerCase()}` }, ...group);
            return rows;
        },
    });
}

/** A key pressed outside the tab in front (on the title bar, or with nothing focused) still
 *  reaches that tab's shortcuts. */
export function routeStrayKeys(active: () => VelaWorkspace | undefined): void {
    document.addEventListener('keydown', (e) => {
        const workspace = active();
        if (!workspace || workspace.root.contains(e.target as Node)) return;
        workspace.keymap.handleKeydown(e);
    });
}
