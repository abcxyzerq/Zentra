import { VelaWorkspace } from '../src/workspace';
import { registerReplay } from './replay';
import { Mt5Provider } from '../src/data/providers/mt5';
import { createTradeFeed, registerTradeLines } from './trading';
import { registerTradePanel } from './trade-panel';
import { createTradeRouter } from './trade-route';
import { registerReplayAccount } from './replay-account';
import { registerTicketLines } from './ticket-lines';
import { registerPriceAlerts } from './price-alerts';
import { registerFillSound } from './fill-sound';
import { loadPresetStorage, removePreset } from './preset';
import { registerLayoutPresets } from './layouts';
import { installEquity } from './equity';
import { installDesktopLook, installNotch, dropTerminalInks, nameSavedThemes, DESKTOP_THEME_ID } from './theme';
import { installTabs, type Tabs } from './tabs';
// Pine Script runs through the AGPL-3.0 PineTS addon; the library under src/ never imports it.
import { PineWorkerEngine } from '@luxalgo/vela-pinets';
import mainPine from './indicators/main.pine?raw';

await installDesktopLook();
const mt5 = new Mt5Provider();
const trades = createTradeFeed(mt5);
// Each tab trades on the terminal's account, or on its replay's demo account while it replays.
const router = createTradeRouter(trades);
registerReplay(router);
// Trade first: the rail's first button sits level with the top bar's tools.
registerTradePanel(router);
registerReplayAccount(router);
registerFillSound(trades);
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

// Its own key: layouts saved for the earlier crypto providers name symbols MT5 cannot serve.
const PRESET_KEY = 'vela-desktop-mt5';
/** A preset is read before its charts are built, so they open as they were left. */
const loadPreset = async (key: string) => {
    const storage = await loadPresetStorage(key);
    await dropTerminalInks(storage, key);
    await nameSavedThemes(storage, key);
    return storage;
};
// Named layouts the user saved, in a file of their own; they apply to the tab in front.
const LAYOUTS_KEY = `${PRESET_KEY}-layouts`;
await registerLayoutPresets(await loadPreset(LAYOUTS_KEY), LAYOUTS_KEY, () => tabs?.active());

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
        }
        // One set of starred symbols for every tab: a new tab starts with it, a star pressed in any tab reaches the others.
        const shared = tabs?.active().symbolFavorites;
        if (shared?.length && !workspace.symbolFavorites.length) workspace.setSymbolFavorites(shared);
        workspace.on('symbolFavorites:changed', ({ favorites }) => {
            for (const other of tabs?.all() ?? []) if (other !== workspace) other.setSymbolFavorites(favorites);
        });
        registerPriceAlerts(workspace, (...args) => (tabs ? toast(...args) : workspace.toast(...args)));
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
        toast('Waiting for MetaTrader 5. Attach the VelaBridge Expert Advisor to a chart in the terminal.', 'info', 8000);
    }
    terminalConnected = status.terminal;
});
