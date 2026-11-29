import { VelaWorkspace } from '../src/workspace';
import { registerReplay, replayShortcuts } from './replay/replay';
import { installShortcuts, registerShortcutSettings, routeStrayKeys, tabShortcuts } from './shell/shortcuts';
import { Mt5Provider } from '../src/data/providers/mt5';
import { createTradeFeed } from './trading/trade-feed';
import { registerTradeLines } from './trading/trade-lines';
import { registerTradePanel } from './trading/trade-panel';
import { registerJournalPanel } from './shell/journal-panel';
import { registerOneClick } from './trading/one-click';
import { registerTradeSettings } from './trading/trade-display';
import { createTradeRouter } from './trading/trade-route';
import { registerReplayAccount } from './replay/replay-account';
import { registerTicketLines } from './trading/ticket-lines';
import { registerPriceAlerts } from './trading/price-alerts';
import { registerLiveSpread } from './trading/live-spread';
import { registerFillSound } from './trading/fill-sound';
import { loadPresetStorage, removePreset } from './shell/preset';
import { registerLayoutPresets } from './shell/layouts';
import { installEquity } from './trading/equity';
import { hideChartMark, installCredit } from './shell/credit';
import { installDesktopLook, installNotch, dropTerminalInks, nameSavedThemes, DESKTOP_THEME_ID } from './shell/theme';
import { installTabs, type Tabs } from './shell/tabs';
// Pine Script runs through the AGPL-3.0 PineTS addon; the library under src/ never imports it.
import { PineWorkerEngine } from '@luxalgo/vela-pinets';
import mainPine from './indicators/main.pine?raw';
import { addSessionIndicators, registerDesktopIndicators } from './indicators';
import { linkTab, registerPopOut } from './shell/popout';

await installDesktopLook();
hideChartMark();
const mt5 = new Mt5Provider();
const trades = createTradeFeed(mt5);
// Each tab trades on the terminal's account, or on its replay's demo account while it replays.
const router = createTradeRouter(trades);
registerReplay(router);
// Trade first: the rail's first button sits level with the top bar's tools.
registerTradePanel(router);
registerJournalPanel();
registerOneClick(router);
registerTradeSettings();
registerReplayAccount(router);
registerFillSound(router);
// The first frames paint while the tabs are still being built, before `tabs` is assigned.
let tabs: Tabs | undefined;
const toast: VelaWorkspace['toast'] = (...args) => tabs?.active().toast(...args);
/** The chart a canvas draws: cell ids repeat from tab to tab, so the tab it sits in decides. */
const chartOf = (canvas: HTMLCanvasElement) => {
    const cell = canvas.closest<HTMLElement>('[data-cell-id]')?.dataset.cellId;
    return cell ? tabs?.owner(canvas)?.cell(cell)?.chart : undefined;
};
registerTradeLines(router, chartOf, (message, kind) => toast(message, kind));
registerTicketLines(chartOf);
registerDesktopIndicators((text) => toast(text, 'info', 4000));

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
await registerLayoutPresets(await loadPreset(LAYOUTS_KEY), LAYOUTS_KEY, () => tabs?.active());
registerPopOut(() => tabs?.active());

tabs = await installTabs({
    titlebar: document.getElementById('titlebar')!,
    stage: document.getElementById('workspace')!,
    key: PRESET_KEY,
    load: loadPreset,
    remove: removePreset,
    build(host, storage, key, seed, focus) {
        const workspace = new VelaWorkspace(host, {
            layout: '1',
            symbol: seed?.symbol ?? 'EURUSD',
            timeframe: seed?.timeframe ?? '60',
            live: true,
            theme: DESKTOP_THEME_ID,
            animations: false,
            // Indicator labels read a quarter smaller than the sizes they ask for.
            indicatorTextSize: 75,
            autofocus: focus,
            sidebar: true,
            // The top bar and each chart's legend already name the market.
            watermark: false,
            persist: key,
            storage,
            providers: { mt5: () => mt5 },
            engines: { pine: () => new PineWorkerEngine() },
            // Listed in the indicator picker; nothing is added to the chart until it is picked.
            indicators: [{ name: 'indexlibraryy', script: mainPine, language: 'pine', enabled: false }],
        });
        const root = host.querySelector<HTMLElement>(':scope > .vela-workspace');
        if (root) {
            installNotch(root);
            installEquity(root, router);
            installCredit(root);
        }
        // One set of starred symbols for every tab: a new tab starts with it, a star pressed in any tab reaches the others.
        const shared = tabs?.active().symbolFavorites;
        if (shared?.length && !workspace.symbolFavorites.length) workspace.setSymbolFavorites(shared);
        workspace.on('symbolFavorites:changed', ({ favorites }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setSymbolFavorites(favorites);
        });
        // The indicator templates too: saved or deleted in one tab, the same list in every tab.
        const templates = tabs?.active().indicatorTemplates;
        if (templates?.length && !workspace.indicatorTemplates.length) workspace.setIndicatorTemplates(templates);
        workspace.on('indicatorTemplates:changed', ({ templates }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setIndicatorTemplates(templates);
        });
        registerPriceAlerts(workspace, (...args) => (tabs ? toast(...args) : workspace.toast(...args)));
        registerLiveSpread(workspace, router);
        installShortcuts(workspace, [...replayShortcuts(workspace), ...tabShortcuts(() => tabs)]);
        linkTab(workspace, key);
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

registerShortcutSettings(() => tabs?.all() ?? []);
routeStrayKeys(() => tabs?.active());

// A login to another account changes the symbols, prices and server clock: re-index the
// provider (which drops its cached history) and reload every chart of every tab from it.
mt5.onAccountChange((status) => {
    const who = [status.login, status.server].filter(Boolean).join(' · ');
    toast(`Switched to account ${who}. Reloading charts.`, 'info', 4000);
    for (const workspace of tabs?.all() ?? []) {
        workspace.chart.data.registerProvider('mt5', mt5);
        for (const cell of workspace.cells()) void cell.chart.setMarket({ reload: true });
    }
});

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
