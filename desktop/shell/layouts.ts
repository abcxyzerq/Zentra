import { registerIcon, registerStatePersistence, registerWidgetAction, type WidgetContext } from '../../src/plugin';
import type { VelaWorkspace, WorkspaceState, WorkspaceStorage } from '../../src/workspace';
import { DropdownMenu, type MenuItemDescriptor } from '@luxalgo/vela-ui/dropdown-menu';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { createInput } from '@luxalgo/vela-ui/input';
import { createButton } from '@luxalgo/vela-ui/button';
import { ACCOUNT_STATE_KEY } from '../replay/replay-account';

const ACTION_ID = 'desktop.layouts';
const STATE_KEY = 'desktop.layout';
const NAME_MAX = 60;

/** A saved arrangement: the grid and every chart in it (timeframe, indicators with their inputs,
 *  style), the theme and the starred drawing tools. Symbols, drawings and the tab's other
 *  preferences (see {@link dropTabState}) stay with the tab: a preset neither saves nor replaces them. */
interface LayoutPreset {
    name: string;
    state: unknown;
    /** The starred drawing tools. Outside `state`: presets saved earlier carry stale stars there. */
    favorites?: string[];
    savedAt: number;
}

interface Library {
    presets: LayoutPreset[];
}

function readLibrary(raw: string | null): Library {
    try {
        const parsed = raw ? (JSON.parse(raw) as Partial<Library>) : null;
        const presets = Array.isArray(parsed?.presets)
            ? parsed.presets.filter((p): p is LayoutPreset => typeof p?.name === 'string' && p.state != null)
            : [];
        return { presets };
    } catch {
        return { presets: [] };
    }
}

/**
 * Named layout presets in the topbar: save the workspace under a name, switch between saved
 * ones in one click, delete them. A preset changes only when it is saved: the one a tab last
 * saved or applied is offered for a one-click update. Stored in its own preset file next to
 * the workspace's, so they survive restarts. Returns the saved presets, as they change.
 */
export async function registerLayoutPresets(storage: WorkspaceStorage, key: string, shell: () => VelaWorkspace | undefined): Promise<() => readonly LayoutPreset[]> {
    let library = readLibrary(await storage.get(key));
    const persist = (): void => void storage.set(key, JSON.stringify(library));
    // One menu per workspace: each tab has its own, and a menu lives in the tab it was built in.
    const menus = new WeakMap<HTMLElement, DropdownMenu>();
    // The context of the latest press: a menu outlives the press that built it.
    const contexts = new WeakMap<HTMLElement, WidgetContext>();
    // The preset each tab last saved or applied, offered for a one-click update. Kept in the tab's
    // own workspace document, so every tab names its own and a restart keeps it.
    const actives = new WeakMap<HTMLElement, string>();
    registerStatePersistence({
        key: STATE_KEY,
        scope: 'global',
        serialize: (ctx) => actives.get(ctx.host),
        restore: (payload, ctx) => {
            if (typeof payload === 'string') actives.set(ctx.host, payload);
        },
    });
    const activeOf = (host: HTMLElement): string | null => {
        const name = actives.get(host);
        return name && library.presets.some((p) => p.name === name) ? name : null;
    };
    const setActive = (ctx: WidgetContext, name: string): void => {
        actives.set(ctx.host, name);
        ctx.stateChanged();
    };

    registerIcon(
        'desktop-layouts',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"><rect x="2" y="2.5" width="5" height="5" rx="1"/><rect x="9" y="2.5" width="5" height="5" rx="1"/><rect x="2" y="9.5" width="5" height="4" rx="1"/><path d="M9.5 9.5h4v4.5l-2-1.3-2 1.3z"/></svg>',
    );

    const save = (ctx: WidgetContext, name: string): void => {
        const ws = shell();
        if (!ws) return;
        setActive(ctx, name);
        const state = snapshot(ws);
        const favorites = [...ws.drawingFavorites];
        const existing = library.presets.find((p) => p.name === name);
        if (existing) {
            existing.state = state;
            existing.favorites = favorites;
            existing.savedAt = Date.now();
        } else {
            library.presets.push({ name, state, favorites, savedAt: Date.now() });
            library.presets.sort((a, b) => a.name.localeCompare(b.name));
        }
        persist();
        ws.toast(existing ? `Updated preset "${name}".` : `Saved preset "${name}".`, 'success');
    };

    const apply = (ctx: WidgetContext, preset: LayoutPreset): void => {
        const ws = shell();
        if (!ws) return;
        ws.applyState(onTabContent(ws, preset.state));
        // Presets saved before they kept the starred tools leave the stars as they are.
        if (Array.isArray(preset.favorites)) ws.setDrawingFavorites(preset.favorites);
        // After the document: it carries the preset that was in use when it was saved.
        setActive(ctx, preset.name);
        ws.toast(`Applied preset "${preset.name}".`, 'info');
    };

    const remove = (preset: LayoutPreset): void => {
        library = { presets: library.presets.filter((p) => p !== preset) };
        persist();
        shell()?.toast(`Deleted preset "${preset.name}".`, 'info');
    };

    const items = (active: string | null): MenuItemDescriptor[] => {
        const out: MenuItemDescriptor[] = [...(active ? [{ id: 'update', label: `Update "${active}"` }] : []), { id: 'save-as', label: 'Save preset as…' }];
        if (library.presets.length === 0) {
            out.push({ id: 'empty', label: 'No saved presets', disabled: true, separatorBefore: true });
            return out;
        }
        library.presets.forEach((p, i) => out.push({ id: `apply:${i}`, label: p.name, checked: p.name === active, separatorBefore: i === 0 }));
        out.push({
            id: 'delete',
            label: 'Delete',
            separatorBefore: true,
            submenu: library.presets.map((p, i) => ({ id: `delete:${i}`, label: p.name })),
        });
        return out;
    };

    const onSelect = (ctx: WidgetContext, id: string): void => {
        const active = activeOf(ctx.host);
        if (id === 'update') return active ? save(ctx, active) : undefined;
        if (id === 'save-as') return askName(ctx.host, active ?? '', library.presets.map((p) => p.name), (name) => save(ctx, name));
        const [verb, index] = id.split(':');
        const preset = library.presets[Number(index)];
        if (!preset) return;
        if (verb === 'apply') apply(ctx, preset);
        else if (verb === 'delete') confirmDelete(ctx.host, preset.name, () => remove(preset));
    };

    registerWidgetAction({
        id: ACTION_ID,
        target: 'topbar',
        align: 'left',
        label: 'Presets',
        icon: 'desktop-layouts',
        run: (ctx) => {
            const host = ctx.host;
            contexts.set(host, ctx);
            let menu = menus.get(host);
            if (menu?.api.open) {
                menu.close();
                return;
            }
            if (!menu) {
                menu = new DropdownMenu({ host, items: [], checkmarks: true, minWidth: '220px', onSelect: (id) => onSelect(contexts.get(host) ?? ctx, id) });
                menus.set(host, menu);
            }
            menu.setItems(items(activeOf(host)));
            const anchor = host.querySelector<HTMLElement>(`[data-action-id="${ACTION_ID}"]`)?.getBoundingClientRect();
            if (anchor) menu.openAt(anchor.left, anchor.bottom + 4);
            else menu.open();
        },
    });
    return () => library.presets;
}

/** The workspace's document as a preset keeps it: a deep copy without any chart's symbol or
 *  drawings, nor the tab's preferences. */
export function snapshot(ws: VelaWorkspace): WorkspaceState {
    const state = JSON.parse(JSON.stringify(ws.getState())) as WorkspaceState;
    dropTabState(state);
    for (const chart of state.charts) {
        delete chart.drawings;
        delete chart.symbol;
        delete chart.provider;
    }
    return state;
}

/** `state` on the tab's own grid and charts: the tab keeps its layout, cell sizes, active chart and
 *  links, and only its active chart takes the preset's settings (the preset's active chart, else
 *  its first) while keeping its symbol and drawings; the other charts stay as they are. A preset
 *  brings indicators and looks, never a different grid. */
export function onTabContent(ws: VelaWorkspace, state: unknown): unknown {
    const next = JSON.parse(JSON.stringify(state)) as Partial<WorkspaceState>;
    dropTabState(next);
    const saved = Array.isArray(next.charts) ? next.charts : [];
    if (saved.length === 0) return next;
    const live = ws.getState();
    next.layout = live.layout;
    next.trackSizes = live.trackSizes;
    next.sync = live.sync;
    const source = saved.find((c) => c.id === next.activeCellId) ?? saved[0]!;
    const target = live.activeCellId ?? live.charts[0]?.id;
    next.charts = live.charts.map((mine) => {
        if (mine.id !== target) return mine;
        const chart = { ...source, id: mine.id };
        if (mine.symbol) chart.symbol = mine.symbol;
        if (mine.provider) chart.provider = mine.provider;
        else delete chart.provider;
        if (mine.drawings != null) chart.drawings = mine.drawings;
        else delete chart.drawings;
        return chart;
    });
    next.activeCellId = live.activeCellId;
    return next;
}

/** Removes what stays with the tab whatever preset it is on: the stars, timeframes, drawing tool
 *  settings and indicator templates every tab shares, and its demo account's settings. Presets
 *  saved earlier carry some of them. The starred drawing tools a preset keeps live beside its state. */
function dropTabState(state: Partial<WorkspaceState>): void {
    delete state.favorites;
    delete state.timeframeFavorites;
    delete state.symbolFavorites;
    delete state.indicatorTemplates;
    delete state.drawingTools;
    if (state.ext) delete state.ext[ACCOUNT_STATE_KEY];
}

/** A small modal with a body and Cancel / confirm buttons; torn down on close. */
function modal(host: HTMLElement, title: string, body: Node[], confirm: { text: string; destructive?: boolean; run: () => boolean | void }): { dialog: Dialog; submit: () => void } {
    let dialog: Dialog | null = null;
    const submit = (): void => {
        if (confirm.run() !== false) dialog?.hide();
    };
    dialog = new Dialog({
        host,
        title,
        modal: true,
        content: (el) => {
            el.style.cssText = 'display:flex;flex-direction:column;gap:8px;min-width:300px;';
            el.append(...body);
        },
        footer: (foot) => {
            foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
            foot.append(
                createButton({ text: 'Cancel', variant: 'ghost', onClick: () => dialog?.hide() }).el,
                createButton({ text: confirm.text, variant: confirm.destructive ? 'destructive' : 'default', onClick: submit }).el,
            );
        },
        onOpenChange: (open) => {
            if (!open) queueMicrotask(() => dialog?.destroy());
        },
    });
    dialog.show();
    return { dialog, submit };
}

function askName(host: HTMLElement, initial: string, existing: readonly string[], onSave: (name: string) => void): void {
    const input = createInput({ placeholder: 'Preset name', fill: true });
    input.input.maxLength = NAME_MAX;
    input.input.value = initial;
    const note = document.createElement('div');
    note.style.cssText = 'font-size:12px;color:var(--vela-fg-muted);min-height:16px;';
    const refresh = (): void => {
        note.textContent = existing.includes(input.input.value.trim()) ? 'A preset with this name will be replaced.' : '';
    };
    const { submit } = modal(host, 'Save preset', [input.el, note], {
        text: 'Save',
        run: () => {
            const name = input.input.value.trim();
            if (!name) {
                input.input.focus();
                return false;
            }
            onSave(name);
        },
    });
    input.input.addEventListener('input', refresh);
    input.input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') submit();
    });
    refresh();
    requestAnimationFrame(() => {
        input.input.focus();
        input.input.select();
    });
}

function confirmDelete(host: HTMLElement, name: string, onDelete: () => void): void {
    const text = document.createElement('p');
    text.style.margin = '0';
    text.textContent = `Delete the preset "${name}"? This cannot be undone.`;
    modal(host, 'Delete preset', [text], { text: 'Delete', destructive: true, run: onDelete });
}
