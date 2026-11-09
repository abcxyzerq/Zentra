import { VelaWorkspace } from '../src/workspace';
import { registerReplay } from './replay';
import { Mt5Provider } from '../src/data/providers/mt5';
import { createTradeFeed, registerTradeLines } from './trading';
import { registerTradePanel } from './trade-panel';
import { registerTicketLines } from './ticket-lines';
import { registerPriceAlerts } from './price-alerts';
import { loadPresetStorage } from './preset';

registerReplay();
const mt5 = new Mt5Provider();
const trades = createTradeFeed(mt5);
registerTradePanel(trades);
// The first frames paint while the workspace is still being built, before `workspace` is assigned.
let shell: VelaWorkspace | undefined;
registerTradeLines(trades, (canvas) => {
    const cell = canvas.closest<HTMLElement>('[data-cell-id]')?.dataset.cellId;
    return cell ? shell?.cell(cell)?.chart : undefined;
}, (message, kind) => shell?.toast(message, kind));
registerTicketLines((canvas) => {
    const cell = canvas.closest<HTMLElement>('[data-cell-id]')?.dataset.cellId;
    return cell ? shell?.cell(cell)?.chart : undefined;
});

// Its own key: layouts saved for the earlier crypto providers name symbols MT5 cannot serve.
const PRESET_KEY = 'vela-desktop-mt5';
// The chart preset is read before the chart is built, so it opens as it was left.
const storage = await loadPresetStorage(PRESET_KEY);

const workspace = new VelaWorkspace('#workspace', {
    layout: '1',
    symbol: 'EURUSD',
    timeframe: '60',
    live: true,
    theme: 'dark',
    animations: false,
    autofocus: true,
    sidebar: true,
    persist: PRESET_KEY,
    storage,
    providers: { mt5: () => mt5 },
});
shell = workspace;
registerPriceAlerts(workspace);

let terminalConnected = false;
mt5.onStatusChange((status) => {
    if (status.terminal) {
        if (!terminalConnected) workspace.toast(`Connected to MetaTrader 5${status.server ? ` (${status.server})` : ''}.`, 'success');
    } else if (terminalConnected) {
        workspace.toast('Lost the connection to MetaTrader 5.', 'error', 6000);
    } else if (status.bridge) {
        workspace.toast('Waiting for MetaTrader 5. Attach the VelaBridge Expert Advisor to a chart in the terminal.', 'info', 8000);
    }
    terminalConnected = status.terminal;
});

