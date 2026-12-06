import { VelaWorkspace, type WorkspaceStorage } from '../../src/workspace';
import type { KeyBindingDescriptor } from '../../src/ui/keymap';
import { Mt5Provider } from '../../src/data/providers/mt5';
// Pine Script runs through the AGPL-3.0 PineTS addon; the library under src/ never imports it.
import { PineWorkerEngine } from '@luxalgo/vela-pinets';
import mainPine from '../indicators/main.pine?raw';
import { registerDesktopIndicators } from '../indicators';
import { registerReplay, replayShortcuts } from '../replay/replay';
import { registerReplayAccount } from '../replay/replay-account';
import { createTradeFeed } from '../trading/trade-feed';
import { createTradeRouter, type TradeRouter } from '../trading/trade-route';
import { registerTradePanel } from '../trading/trade-panel';
import { registerOneClick } from '../trading/one-click';
import { registerTradeSettings } from '../trading/trade-display';
import { registerTradeLines } from '../trading/trade-lines';
import { registerTicketLines } from '../trading/ticket-lines';
import { registerPriceAlerts } from '../trading/price-alerts';
import { registerLiveSpread } from '../trading/live-spread';
import { installEquity } from '../trading/equity';
import { installChartCredit } from './credit';
import { installDesktopLook, installNotch, installTopbarFit, DESKTOP_THEME_ID } from './theme';
import { installShortcuts } from './shortcuts';
import { installQuickWheel, registerFavoritesSetting } from './quick-wheel';

// What every Zentra window shares: the main window's tabs and a chart popped out of one build
// their charts here, so a pop-out has every tool, panel and trading control a tab has.

/** Every interval the terminal serves, plus 45 minutes, which the provider builds from 15-minute bars. */
export const DESKTOP_TIMEFRAMES = ['15S', '30S', '1', '2', '3', '4', '5', '6', '10', '12', '15', '20', '30', '45', '60', '120', '180', '240', '360', '480', '720', 'D', 'W', 'M'];

type Toast = VelaWorkspace['toast'];

/** One window's connection to the terminal and the account each of its workspaces trades on. */
export interface ChartWindow {
    mt5: Mt5Provider;
    router: TradeRouter;
}

export interface ChartWindowOptions {
    /** Shows a message on the workspace in front. */
    toast: Toast;
    /** The window's workspaces; the one an element of the page belongs to decides its chart. */
    workspaces(): VelaWorkspace[];
}

/**
 * Set up a window before its first workspace: the look, the chart credit, its own bridge
 * connection and account feed, and the panels, chart layers and indicators every chart uses. A
 * login to another account reloads every chart of the window.
 */
export async function installChartWindow(opts: ChartWindowOptions): Promise<ChartWindow> {
    await installDesktopLook();
    installChartCredit();
    const mt5 = new Mt5Provider();
    // Each workspace trades on the terminal's account, or on its replay's demo account while it replays.
    const router = createTradeRouter(createTradeFeed(mt5));
    registerReplay(router);
    // Trade first: the rail's first button sits level with the top bar's tools.
    registerTradePanel(router);
    registerOneClick(router);
    registerTradeSettings();
    registerReplayAccount(router);
    registerFavoritesSetting();
    /** The chart a canvas draws: cell ids repeat from workspace to workspace, so the one it sits in decides. */
    const chartOf = (canvas: HTMLCanvasElement) => {
        const cell = canvas.closest<HTMLElement>('[data-cell-id]')?.dataset.cellId;
        return cell ? opts.workspaces().find((ws) => ws.root.contains(canvas))?.cell(cell)?.chart : undefined;
    };
    registerTradeLines(router, chartOf, (message, kind) => opts.toast(message, kind));
    registerTicketLines(chartOf);
    registerDesktopIndicators((text) => opts.toast(text, 'info', 4000));
    // A login to another account changes the symbols, prices and server clock: re-index the
    // provider (which drops its cached history) and reload every chart from it.
    mt5.onAccountChange((status) => {
        const who = [status.login, status.server].filter(Boolean).join(' · ');
        opts.toast(`Switched to account ${who}. Reloading charts.`, 'info', 4000);
        for (const workspace of opts.workspaces()) {
            workspace.chart.data.registerProvider('mt5', mt5);
            for (const cell of workspace.cells()) void cell.chart.setMarket({ reload: true });
        }
    });
    return { mt5, router };
}

export interface DesktopWorkspaceOptions {
    storage: WorkspaceStorage;
    /** The preset key the workspace saves under. */
    key: string;
    /** The market a new workspace opens on; a saved preset wins over it. */
    seed?: { symbol: string; timeframe: string } | null;
    /** Take the focus when built (the workspace in front). */
    focus: boolean;
    /** One chart and no layout picker: a pop-out. */
    single?: boolean;
    /** Shortcuts beyond the chart's and the replay's own. */
    shortcuts?: readonly KeyBindingDescriptor[];
    /** The workspace a price alert's message shows on; omitted, the alert's own. */
    toastOn?: () => VelaWorkspace | undefined;
}

/** Build a workspace in `host` with everything a Zentra chart carries. */
export function buildDesktopWorkspace(host: HTMLElement, win: ChartWindow, opts: DesktopWorkspaceOptions): VelaWorkspace {
    const workspace = new VelaWorkspace(host, {
        layout: opts.single ? false : '1',
        symbol: opts.seed?.symbol ?? 'EURUSD',
        timeframe: opts.seed?.timeframe ?? '60',
        timeframes: DESKTOP_TIMEFRAMES,
        // No bottom bar: the clock and the equity sit at the top bar's right end.
        bottombar: false,
        // The Vela credit sits in the bottom-right chart's scale corner (see the theme's stylesheet).
        attributionCorner: 'right',
        topbar: { right: ['actions', 'alerts', 'panels', 'screenshot', 'clock'] },
        live: true,
        theme: DESKTOP_THEME_ID,
        animations: false,
        // Indicator labels read a quarter smaller than the sizes they ask for.
        indicatorTextSize: 75,
        autofocus: opts.focus,
        sidebar: true,
        // The top bar and each chart's legend already name the market.
        watermark: false,
        persist: opts.key,
        storage: opts.storage,
        providers: { mt5: () => win.mt5 },
        engines: { pine: () => new PineWorkerEngine() },
        // Listed in the indicator picker; nothing is added to the chart until it is picked.
        indicators: [{ name: 'indexlibraryy', script: mainPine, language: 'pine', enabled: false }],
    });
    const root = host.querySelector<HTMLElement>(':scope > .vela-workspace');
    if (root) {
        installNotch(root);
        const fit = installTopbarFit(root);
        installEquity(root, win.router, fit);
        workspace.on('timeframeFavorites:changed', () => queueMicrotask(fit));
    }
    registerPriceAlerts(workspace, (...args) => (opts.toastOn?.() ?? workspace).toast(...args));
    registerLiveSpread(workspace, win.router);
    installShortcuts(workspace, [...replayShortcuts(workspace), ...(opts.shortcuts ?? [])]);
    installQuickWheel(workspace);
    return workspace;
}
