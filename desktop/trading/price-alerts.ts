import type { VelaWorkspace } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import { chartSymbol } from './trade-feed';
import { readJson, writeJson } from '../lib/storage';

const STORAGE_KEY = 'vela-desktop-price-alerts';

interface PriceAlert {
    symbol: string;
    price: number;
    /** The last price seen on the symbol, once known: the alert fires when a tick crosses `price` from it. */
    last?: number;
}

function load(): PriceAlert[] {
    const raw = readJson(STORAGE_KEY);
    return Array.isArray(raw) ? raw.filter((a): a is PriceAlert => typeof a?.symbol === 'string' && typeof a?.price === 'number') : [];
}

/** The alerts every registered workspace shares, loaded on first use. */
let alerts: PriceAlert[] | null = null;

/**
 * Price alerts from a position's "Create alert" button: an alert at the position's entry that
 * toasts once when the symbol's price crosses it, then removes itself. Kept in local storage so
 * it survives a restart.
 *
 * shortcut: fires only while the app is open, from live ticks; an alert needs the terminal (or a
 * server-side watcher) to ring while Zentra is closed.
 *
 * Every tab's workspace registers here and shares one list, so an alert fires once whichever tab
 * shows the symbol; `toast` shows on the tab in front.
 */
export function registerPriceAlerts(workspace: VelaWorkspace, toast: VelaWorkspace['toast'] = (...args) => workspace.toast(...args)): void {
    const save = (): void => writeJson(STORAGE_KEY, alerts);
    if (!alerts) {
        alerts = load();
        // A pop-out window keeps its own copy of the list: take the other window's every change,
        // so neither writes back a list that lost an alert the other one set or fired.
        addEventListener('storage', (e) => {
            if (e.key === STORAGE_KEY) alerts = load();
        });
    }
    const bound = new WeakSet<Vela>();
    const bind = (chart: Vela): void => {
        if (bound.has(chart)) return;
        bound.add(chart);
        chart.on('drawing:position-alert', ({ price }) => {
            const symbol = chartSymbol(chart).toUpperCase();
            if (!(price > 0) || !symbol) return;
            alerts = [...(alerts ?? []), { symbol, price }];
            save();
            toast(`Alert set: ${symbol} at ${price}.`, 'success');
        });
        chart.on('bar', (bar) => {
            // A replayed bar is history, not the market crossing the alert now.
            if (chart.replay.state.active) return;
            const symbol = chartSymbol(chart).toUpperCase();
            let fired = false;
            for (const a of alerts ?? []) {
                if (a.symbol !== symbol) continue;
                if (a.last != null && (a.last - a.price) * (bar.close - a.price) <= 0) {
                    toast(`Alert: ${symbol} crossed ${a.price}.`, 'info', 10_000);
                    a.price = NaN; // marked for removal
                    fired = true;
                } else a.last = bar.close;
            }
            if (fired) {
                alerts = (alerts ?? []).filter((a) => !Number.isNaN(a.price));
                save();
            }
        });
    };
    const bindAll = (): void => workspace.cells().forEach((cell) => bind(cell.chart));
    bindAll();
    workspace.on('cell:active', bindAll);
    // A layout change adds cells without changing the active one.
    workspace.on('cell:created', ({ id }) => {
        const cell = workspace.cell(id);
        if (cell) bind(cell.chart);
    });
}
