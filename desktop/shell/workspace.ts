import type { SpecLookup } from '../indicators/script/engine';
import { VelaWorkspace, type WorkspaceStorage } from '../../src/workspace';
import { TOPBAR_DEFAULT_LEFT } from '../../src/widget';
import type { KeyBindingDescriptor } from '../../src/ui/keymap';
import { DEFAULT_MT5_BRIDGE_URL, Mt5Provider, Mt5Trading } from '../../src/data/providers/mt5';
import { relayToken, relayUrl } from '../lib/relay';
import { registerDesktopIndicators } from '../indicators';
import { registerReplay, replayShortcuts } from '../replay/replay';
import { registerReplayAccount } from '../replay/replay-account';
import { createTradeFeed } from '../trading/trade-feed';
import { createTradeRouter, type TradeRouter } from '../trading/trade-route';
import { registerTradePanel } from '../trading/trade-panel';
import { registerScriptPanel } from './script-panel';
import { registerScriptLibrary } from './script-library';
import { registerBacktestPanel } from './backtest-panel';
import { setLiveRunner } from './live-strategies';
import { ALGO_BRIDGE_URL, createAlgoRunner, type LiveSizer } from '../algo/runner';
import { DEFAULT_PROPS, orderVolume } from '../algo/properties';
import { canvasStore } from '../algo/strategy-links';
import { notifySystem } from '../lib/notify';
import { createTradeGuard } from '../trading/guard';
import { createNewsCalendar } from '../trading/news';
import { registerOneClick } from '../trading/one-click';
import { registerTradeSettings } from '../trading/trade-display';
import { registerTradeLines } from '../trading/trade-lines';
import { registerTicketLines } from '../trading/ticket-lines';
import { registerPriceAlertTools, registerPriceAlerts } from '../trading/price-alerts';
import { registerClosedTrades } from '../trading/closed-trades';
import { registerLiveSpread } from '../trading/live-spread';
import { registerSymbolDrawings } from './symbol-drawings';
import { installEquity } from '../trading/equity';
import { installChartCredit } from './credit';
import { installDesktopLook, installFrameShade, installTopbarScroll, DESKTOP_THEME_ID } from './theme';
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
    /** Run strategies live from this window: the main window only. */
    algo?: boolean;
}

/**
 * Set up a window before its first workspace: the look, the chart credit, its own bridge
 * connection and account feed, and the panels, chart layers and indicators every chart uses. A
 * login to another account reloads every chart of the window.
 */
export async function installChartWindow(opts: ChartWindowOptions): Promise<ChartWindow & { specOf: SpecLookup }> {
    await installDesktopLook();
    installChartCredit();
    // The relays let only a connection with this token trade; any other local app can only read.
    const token = await relayToken();
    const mt5 = new Mt5Provider({ url: relayUrl(DEFAULT_MT5_BRIDGE_URL, token) });
    // Each workspace trades on the terminal's account, or on its replay's demo account while it replays.
    const router = createTradeRouter(createTradeFeed(mt5));
    registerReplay(router);
    // Trade first: the rail's first button sits level with the top bar's tools.
    registerTradePanel(router, createTradeGuard(router.live, mt5, createNewsCalendar()));
    registerOneClick(router);
    registerTradeSettings();
    registerReplayAccount(router);
    registerFavoritesSetting();
    /** The chart a canvas draws: cell ids repeat from workspace to workspace, so the one it sits in
     *  decides. A chart of a panel (the Strategies canvas) sits in a workspace of its own inside a
     *  tab's: it is none of the tab's charts. */
    const chartOf = (canvas: HTMLCanvasElement) => {
        const cell = canvas.closest<HTMLElement>('[data-cell-id]')?.dataset.cellId;
        const root = canvas.closest('.vela-workspace');
        return cell ? opts.workspaces().find((ws) => ws.root === root)?.cell(cell)?.chart : undefined;
    };
    registerTradeLines(router, chartOf, (message, kind) => opts.toast(message, kind));
    registerTicketLines(chartOf);
    registerPriceAlertTools(router, chartOf);
    registerClosedTrades(router, mt5, chartOf);
    registerDesktopIndicators((text) => opts.toast(text, 'info', 4000));
    const trading = new Mt5Trading(mt5);
    const specOf = async (symbol: string) => {
        const spec = (await trading.snapshot(symbol.replace(/^[^:]*:/, ''))).spec;
        return spec && { ...spec, spread: Math.max(0, spec.ask - spec.bid) };
    };
    registerScriptLibrary();
    registerBacktestPanel(specOf);
    registerScriptPanel(specOf);
    /** A link's order size from the account's equity and the symbol's price now. */
    const sizer: LiveSizer = async (s, side, sl) => {
        const spec = await specOf(s.symbol);
        const account = router.live.snapshot?.account;
        if (!spec || !account || !s.sizing) throw new Error(`No price or account to size the order on ${s.symbol}.`);
        const props = { ...DEFAULT_PROPS, size: s.sizing.size, sizing: s.sizing.sizing, leverage: account.leverage };
        return orderVolume(props, spec, account.equity, side === 'long' ? spec.ask : spec.bid, sl);
    };
    // One window runs strategies live, or a pop-out would send every wish twice.
    setLiveRunner(
        opts.algo
            ? createAlgoRunner(new Mt5Provider({ url: relayUrl(ALGO_BRIDGE_URL, token), expertAdvisor: 'ZentraAlgo' }), (state, reason) => {
                  const text = `${state.strategy.name} on ${state.strategy.symbol} stopped: ${reason}. Its position stays open.`;
                  opts.toast(text, 'error', 10_000);
                  notifySystem('Strategy stopped', text);
                  canvasStore.update((c) => {
                      const link = c.links.find((l) => l.id === state.strategy.key);
                      if (link) link.stopped = reason;
                  });
              }, sizer)
            : undefined,
    );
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
    return { mt5, router, specOf };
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

/** What every Zentra chart reads and runs, on screen or drawn off screen for a picture. */
export function desktopChartOptions(mt5: Mt5Provider) {
    return {
        timeframes: DESKTOP_TIMEFRAMES,
        theme: DESKTOP_THEME_ID,
        animations: false,
        // Indicator labels read a quarter smaller than the sizes they ask for.
        indicatorTextSize: 75,
        // The top bar and each chart's legend already name the market.
        watermark: false,
        providers: { mt5: () => mt5 },
    };
}

/** Build a workspace in `host` with everything a Zentra chart carries. */
export function buildDesktopWorkspace(host: HTMLElement, win: ChartWindow, opts: DesktopWorkspaceOptions): VelaWorkspace {
    const workspace = new VelaWorkspace(host, {
        ...desktopChartOptions(win.mt5),
        layout: opts.single ? false : '1',
        symbol: opts.seed?.symbol ?? 'EURUSD',
        timeframe: opts.seed?.timeframe ?? '60',
        // No bottom bar: the clock and the equity sit at the top bar's right end.
        bottombar: false,
        // The Vela credit sits in the bottom-right chart's scale corner (see the theme's stylesheet).
        attributionCorner: 'right',
        // Only the clock (and the equity beside it) is pinned right; the alerts and screenshot buttons scroll with the rest.
        topbar: { left: [...TOPBAR_DEFAULT_LEFT, 'alerts', 'screenshot'], right: ['actions', 'panels', 'clock'] },
        live: true,
        autofocus: opts.focus,
        sidebar: true,
        panelsOpenWide: true,
        persist: opts.key,
        storage: opts.storage,
    });
    const root = host.querySelector<HTMLElement>(':scope > .vela-workspace');
    if (root) {
        installFrameShade(root);
        installTopbarScroll(root);
        installEquity(root, win.router);
    }
    registerPriceAlerts(workspace, (...args) => (opts.toastOn?.() ?? workspace).toast(...args), () => win.router.live.snapshot?.account);
    registerLiveSpread(workspace, win.router);
    registerSymbolDrawings(workspace);
    installShortcuts(workspace, [...replayShortcuts(workspace), ...(opts.shortcuts ?? [])]);
    installQuickWheel(workspace);
    return workspace;
}
