import { registerIcon, registerIndicatorPickerTab, type WidgetContext } from '../../src/plugin';
import type { IndicatorHandle } from '../../src/core/IndicatorHandle';
import { el } from '../lib/dom';
import { modal } from '../lib/modal';
import { SCRIPT_LANGUAGE } from '../indicators/script/engine';
import { isStrategy, scriptIndicatorId, scriptStore, type SavedScript } from './script-store';
import { addStrategy, canvasStore } from '../algo/strategy-links';
import { STRATEGY_PANEL_ID } from './live-strategies';

export const SCRIPT_PANEL_ID = 'desktop.script';

/** Resolves with the indicator's first run: null when it drew, its error when it failed. */
function firstRun(handle: IndicatorHandle): Promise<Error | null> {
    return new Promise((resolve) => {
        const offs = [
            handle.on('ready', () => done(null)),
            handle.on('error', ({ error }) => done(error)),
        ];
        function done(error: Error | null) {
            for (const off of offs) off();
            resolve(error);
        }
    });
}

/** The script's indicator on `ctx`'s chart in front, if it is there. */
export const scriptOnChart = (ctx: WidgetContext, id: string): IndicatorHandle | undefined => ctx.chart.indicators().find((h) => h.id === scriptIndicatorId(id));

/** Put a strategy's card on the Strategies canvas, once, and show it there. */
export function addToStrategies(ctx: WidgetContext, script: SavedScript): void {
    if (!canvasStore.get().strategies.some((s) => s.id === script.id)) canvasStore.update((c) => addStrategy(c, script.id));
    ctx.togglePanel(STRATEGY_PANEL_ID, true);
}

/**
 * Add `script` to the chart in front, through the shell so the add can be undone and the layout
 * saves it, or run its new code where it already is. A strategy goes to the Strategies canvas
 * instead: it trades from a link there, never from a chart.
 */
export async function runOnChart(ctx: WidgetContext, script: SavedScript): Promise<{ error: Error | null; updated: boolean; strategies?: boolean }> {
    if (isStrategy(script.source)) {
        addToStrategies(ctx, script);
        return { error: null, updated: false, strategies: true };
    }
    const existing = scriptOnChart(ctx, script.id);
    if (existing) {
        const { error } = await existing.updateCode(script.source);
        return { error, updated: true };
    }
    ctx.addIndicator({ id: scriptIndicatorId(script.id), name: script.name, script: script.source, language: SCRIPT_LANGUAGE });
    const added = scriptOnChart(ctx, script.id);
    const error = added ? await firstRun(added) : new Error('The chart did not take the script.');
    return { error, updated: false };
}

/** Ask before deleting a saved script. Charts that show it keep it: its code rides their layout. */
export function confirmDelete(host: HTMLElement, script: SavedScript): void {
    const text = el('div', { textContent: `Delete “${script.name || 'Untitled script'}”? This cannot be undone. Charts that show it keep it until you remove it.` });
    modal(host, 'Delete script', [text], { text: 'Delete', destructive: true, run: () => scriptStore.remove(script.id) });
}

/** Show the Script panel on a saved script, or on a new one with null. */
export function openInEditor(ctx: WidgetContext, id: string | null): void {
    ctx.togglePanel(SCRIPT_PANEL_ID, true);
    scriptStore.open(id);
}

/** The Indicators dialog's "My scripts" tab: the saved scripts, to add, star, open or delete. */
export function registerScriptLibrary(): void {
    registerIcon(
        'desktop-person',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="8" cy="5.5" r="2.8"/><path d="M2.8 14c.6-2.8 2.6-4.3 5.2-4.3s4.6 1.5 5.2 4.3"/></svg>',
    );
    registerIcon(
        'desktop-braces',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 2.5c-1.5 0-2 .6-2 2v1.6c0 .9-.5 1.4-1.5 1.9 1 .5 1.5 1 1.5 1.9v1.6c0 1.4.5 2 2 2M10.5 2.5c1.5 0 2 .6 2 2v1.6c0 .9.5 1.4 1.5 1.9-1 .5-1.5 1-1.5 1.9v1.6c0 1.4-.5 2-2 2"/></svg>',
    );
    registerIndicatorPickerTab({
        id: 'desktop.scripts',
        title: 'My scripts',
        section: 'Personal',
        icon: 'desktop-person',
        rows: () =>
            scriptStore.list().map((s) => ({
                id: s.id,
                name: s.name || 'Untitled script',
                favorite: !!s.favorite,
                ...(isStrategy(s.source) ? { badge: 'strategy' } : {}),
            })),
        onSelect: (ctx, id) => {
            const script = scriptStore.get(id);
            if (!script) return;
            void runOnChart(ctx, script).then(({ error }) => {
                if (error) ctx.toast(`${script.name}: ${error.message}`, 'error');
            });
        },
        onFavorite: (_ctx, id, on) => scriptStore.setFavorite(id, on),
        actions: [
            { id: 'edit', icon: 'desktop-braces', title: 'Open in editor', closes: true },
            { id: 'delete', icon: 'trash', title: 'Delete' },
        ],
        onAction: (ctx, id, action) => {
            const script = scriptStore.get(id);
            if (!script) return;
            if (action === 'edit') openInEditor(ctx, id);
            else if (action === 'delete') confirmDelete(ctx.host, script);
        },
        empty: {
            title: 'No personal scripts yet',
            text: 'Write your own indicators and strategies in JavaScript, then add them to the chart from here.',
            action: { label: 'Create script', run: (ctx) => openInEditor(ctx, null) },
        },
        subscribe: (_ctx, changed) => scriptStore.on(changed),
    });
}
