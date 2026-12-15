import type { VelaWorkspace } from '../src/workspace';
import { registerShortcutSettings, routeStrayKeys, tabShortcuts } from './shell/shortcuts';
import { registerJournalPanel } from './shell/journal-panel';
import { registerFillSound } from './trading/fill-sound';
import { registerTradeNotify } from './trading/trade-notify';
import { registerTelegramBot } from './trading/telegram-bot';
import { chartPicture } from './trading/chart-picture';
import { priceAlerts } from './trading/price-alerts';
import { chartSymbol } from './trading/trade-feed';
import { loadPresetStorage, removePreset } from './shell/preset';
import { registerLayoutPresets } from './shell/layouts';
import { dropTerminalInks, nameSavedThemes } from './shell/theme';
import { installTabs, type Tabs } from './shell/tabs';
import { addSessionIndicators } from './indicators';
import { linkTab, registerPopOut } from './shell/popout';
import { installAgents } from './agent';
import { scriptStore } from './shell/script-store';
import { buildDesktopWorkspace, installChartWindow } from './shell/workspace';
import { registerStrategyCanvas } from './shell/strategy-canvas';
import { liveRunner } from './shell/live-strategies';
import { canvasStore, migrate } from './algo/strategy-links';

// The first frames paint while the tabs are still being built, before `tabs` is assigned.
let tabs: Tabs | undefined;
/** Each tab's link to its popped-out windows, cut when the tab closes. */
const unlinks = new Map<string, () => void>();
const toast: VelaWorkspace['toast'] = (...args) => tabs?.active().toast(...args);
const { mt5, router, specOf } = await installChartWindow({ toast, workspaces: () => tabs?.all() ?? [], algo: true });
// Only the main window: one journal, and one fill sound and notification however many windows show the account.
const journal = registerJournalPanel(mt5, router.live);
registerFillSound(router);
registerTradeNotify(router.live);

// Its own key: layouts saved for the earlier crypto providers name symbols MT5 cannot serve.
const PRESET_KEY = 'vela-desktop-mt5';
/** A preset is read before its charts are built, so they open as they were left. */
const loadPreset = async (key: string) => {
    const storage = await loadPresetStorage(key);
    await dropTerminalInks(storage, key);
    await nameSavedThemes(storage, key);
    // A layout that ran the full script gets the killzones and HTF candles it now leaves to natives.
    await addSessionIndicators(storage, key);
    return storage;
};
// Named layouts the user saved, in a file of their own; they apply to the tab in front.
const LAYOUTS_KEY = `${PRESET_KEY}-layouts`;
const layoutPresets = await registerLayoutPresets(await loadPreset(LAYOUTS_KEY), LAYOUTS_KEY, () => tabs?.active());
registerTelegramBot({
    live: router.live,
    journal,
    chart(symbol) {
        const active = tabs?.active();
        if (!symbol) return active?.chart;
        const all = [active, ...(tabs?.all() ?? [])].filter((ws) => ws != null);
        return all.flatMap((ws) => ws.cells().map((c) => c.chart)).find((c) => chartSymbol(c).toUpperCase() === symbol);
    },
    picture: (req) => chartPicture(mt5, req),
    presets: () => layoutPresets(),
    theme: () => tabs?.active().getState().theme,
    alerts: priceAlerts,
});
registerPopOut(() => tabs?.active());
// Strategies trade from links on this canvas; runs started from charts before it move onto it once.
registerStrategyCanvas({ mt5, feed: router.live, presets: () => layoutPresets() });
if (migrate(canvasStore.get(), liveRunner()?.list().map((r) => r.strategy) ?? [])) canvasStore.update(() => {});

tabs = await installTabs({
    titlebar: document.getElementById('titlebar')!,
    stage: document.getElementById('workspace')!,
    key: PRESET_KEY,
    load: loadPreset,
    async remove(key) {
        unlinks.get(key)?.();
        unlinks.delete(key);
        await removePreset(key);
    },
    build(host, storage, key, seed, focus) {
        const workspace = buildDesktopWorkspace(host, { mt5, router }, {
            storage,
            key,
            seed,
            focus,
            shortcuts: tabShortcuts(() => tabs),
            toastOn: () => tabs?.active(),
        });
        // One set of starred symbols for every tab: a new tab starts with it, a star pressed in any tab reaches the others.
        const shared = tabs?.active().symbolFavorites;
        if (shared?.length && !workspace.symbolFavorites.length) workspace.setSymbolFavorites(shared);
        workspace.on('symbolFavorites:changed', ({ favorites }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setSymbolFavorites(favorites);
        });
        // The starred indicators too.
        const starred = tabs?.active().indicatorFavorites;
        if (starred?.length && !workspace.indicatorFavorites.length) workspace.setIndicatorFavorites(starred);
        workspace.on('indicatorFavorites:changed', ({ favorites }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setIndicatorFavorites(favorites);
        });
        // The indicator templates too: saved or deleted in one tab, the same list in every tab.
        const templates = tabs?.active().indicatorTemplates;
        if (templates?.length && !workspace.indicatorTemplates.length) workspace.setIndicatorTemplates(templates);
        workspace.on('indicatorTemplates:changed', ({ templates }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setIndicatorTemplates(templates);
        });
        // And the drawing tools' saved styles.
        const styles = tabs?.active().drawingTemplates;
        if (styles && Object.keys(styles).length && !Object.keys(workspace.drawingTemplates).length) workspace.setDrawingTemplates(styles);
        workspace.on('drawingTemplates:changed', ({ templates }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setDrawingTemplates(templates);
        });
        unlinks.set(key, linkTab(workspace, key));
        return workspace;
    },
    async quote(ticker) {
        try {
            const [bars, info] = await Promise.all([mt5.getBars(ticker, 'D', { limit: 2 }), mt5.getSymbolInfo(ticker)]);
            const last = bars[bars.length - 1];
            if (!last) return null;
            const scale = Number((info as { pricescale?: unknown } | undefined)?.pricescale);
            return { last: last.close, prev: bars[bars.length - 2]?.close ?? null, digits: scale > 1 ? Math.round(Math.log10(scale)) : 2 };
        } catch {
            return null;
        }
    },
});

installAgents({
    tabs: () => tabs,
    scripts: scriptStore,
    specOf,
    titlebar: document.getElementById('titlebar')!,
    mt5Status: () => mt5.status,
    toast: (message, kind) => toast(message, kind),
});
registerShortcutSettings(() => tabs?.all() ?? []);
// The tabs above were built before these settings sections existed; they show once each tab re-reads them.
for (const w of tabs.all()) w.refreshActions();
routeStrayKeys(() => tabs?.active());

let terminalConnected = false;
mt5.onStatusChange((status) => {
    if (status.terminal) {
        if (!terminalConnected) toast(`Connected to MetaTrader 5${status.server ? ` (${status.server})` : ''}.`, 'success');
    } else if (terminalConnected) {
        toast('Lost the connection to MetaTrader 5.', 'error', 6000);
    } else if (status.bridge) {
        toast('Waiting for MetaTrader 5. Attach the ZentraBridge Expert Advisor to a chart in the terminal.', 'info', 8000);
    }
    terminalConnected = status.terminal;
});
