import type { VelaWorkspace } from '../../src/workspace';
import type { Vela } from '../../src/Vela';
import type { Mt5Snapshot } from '../../src/data/providers/mt5';
import { registerRendererLayer, registerWidgetAction } from '../../src/plugin';
import { injectStyles } from '../../src/ui';
import { chartSymbol } from './trade-feed';
import type { TradeRouter } from './trade-route';
import { plotOverlay, priceY } from './price-lines';
import { readJson, writeJson } from '../lib/storage';
import { createEmitter } from '../lib/emitter';
import { el, attrs } from '../lib/dom';
import { sendNotice } from './trade-notify';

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
const changes = createEmitter();
const list = (): PriceAlert[] => (alerts ??= load());
const save = (): void => {
    writeJson(STORAGE_KEY, alerts);
    changes.emit();
};

/** The alerts that are set, oldest first. */
export const priceAlerts = (): ReadonlyArray<{ symbol: string; price: number }> => list();

/** Sets an alert on `symbol` at `price`; it fires once when a tick crosses the price. */
export function addPriceAlert(symbol: string, price: number): void {
    alerts = [...list(), { symbol: symbol.toUpperCase(), price }];
    save();
}

/** The chart's price at `price`'s precision: the symbol's digits when the account knows them. */
const roundPrice = (price: number, digits: number | undefined): number => (digits != null ? Number(price.toFixed(digits)) : Number(price.toPrecision(6)));

const ALERT_STYLE = `
.vpa { position:absolute; left:0; top:0; height:100%; pointer-events:none; overflow:hidden; z-index:3; font:11px/1 var(--vd-mono, var(--vela-font, sans-serif)); font-variant-numeric:tabular-nums; }
.vpa-line { position:absolute; left:0; right:0; height:0; border-top:1px dashed var(--vela-warning, #f0b90b); }
.vpa-tag { position:absolute; left:8px; top:0; display:flex; align-items:center; gap:4px; height:18px; padding:0 2px 0 6px; translate:0 -50%; border:1px solid var(--vela-warning, #f0b90b); border-radius:3px; background:var(--vela-surface, #131722); color:var(--vela-warning, #f0b90b); pointer-events:auto; white-space:nowrap; }
.vpa-tag button { padding:0 4px; border:0; background:transparent; color:inherit; font:inherit; font-size:13px; line-height:1; cursor:pointer; }
.vpa-tag button:hover { background:color-mix(in srgb, var(--vela-warning, #f0b90b) 22%, transparent); }
`;

/**
 * The chart menu's "Add alert here", and each chart's alerts as dashed lines with a tag whose ×
 * removes the alert. Registered once per window: the list is shared.
 */
export function registerPriceAlertTools(router: TradeRouter, chartOf: (canvas: HTMLCanvasElement) => Vela | undefined): void {
    injectStyles('vela-price-alerts-style', ALERT_STYLE);
    // Another window set, fired or removed an alert: take its list, so neither writes back a stale one.
    addEventListener('storage', (e) => {
        if (e.key !== STORAGE_KEY) return;
        alerts = load();
        changes.emit();
    });
    registerWidgetAction({
        id: 'desktop-price-alert',
        target: 'context:body',
        label: 'Add alert at this price',
        icon: 'bell',
        order: -50,
        when: (ctx) => ctx.pointer?.paneKind === 'price' && ctx.pointer.price != null && Boolean(chartSymbol(ctx.chart)),
        run: (ctx) => {
            const symbol = chartSymbol(ctx.chart);
            const raw = ctx.pointer?.price;
            if (!symbol || raw == null || !(raw > 0)) return;
            const price = roundPrice(raw, router.feedFor(ctx.host).specOf(symbol)?.digits);
            addPriceAlert(symbol, price);
            ctx.toast(`Alert set: ${symbol.toUpperCase()} at ${price}.`, 'success');
        },
    });
    registerRendererLayer({
        id: 'desktop.price-alerts',
        create() {
            const { overlay, layer } = plotOverlay('vpa', changes, () => paint());
            const rows = new Map<PriceAlert, HTMLElement>();
            const paint = (): void => {
                const { canvas, geo, root } = overlay;
                if (!canvas || !geo) return;
                const chart = chartOf(canvas);
                const symbol = chart ? chartSymbol(chart).toUpperCase() : '';
                root.style.width = `${geo.coords.width}px`;
                const live = new Set<PriceAlert>();
                for (const a of list()) {
                    const y = a.symbol === symbol ? priceY(geo, a.price) : null;
                    if (y == null) continue;
                    live.add(a);
                    let line = rows.get(a);
                    if (!line) {
                        const x = attrs(el('button', { type: 'button' }, '×'), { 'aria-label': 'Remove alert' });
                        x.addEventListener('pointerdown', (e) => e.stopPropagation());
                        x.addEventListener('click', () => {
                            alerts = list().filter((o) => o !== a);
                            save();
                        });
                        line = el('div', 'vpa-line', el('span', 'vpa-tag', el('span', { textContent: `Alert ${a.price}` }), x));
                        rows.set(a, line);
                        root.append(line);
                    }
                    line.style.top = `${y}px`;
                }
                for (const [a, line] of rows) {
                    if (live.has(a)) continue;
                    line.remove();
                    rows.delete(a);
                }
            };
            return layer;
        },
    });
}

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
export function registerPriceAlerts(
    workspace: VelaWorkspace,
    toast: VelaWorkspace['toast'] = (...args) => workspace.toast(...args),
    account: () => Mt5Snapshot['account'] | undefined = () => undefined,
): void {
    const bound = new WeakSet<Vela>();
    const bind = (chart: Vela): void => {
        if (bound.has(chart)) return;
        bound.add(chart);
        chart.on('drawing:position-alert', ({ price }) => {
            const symbol = chartSymbol(chart).toUpperCase();
            if (!(price > 0) || !symbol) return;
            addPriceAlert(symbol, price);
            toast(`Alert set: ${symbol} at ${price}.`, 'success');
        });
        chart.on('bar', (bar) => {
            // A replayed bar is history, not the market crossing the alert now.
            if (chart.replay.state.active) return;
            const symbol = chartSymbol(chart).toUpperCase();
            let fired = false;
            for (const a of list()) {
                if (a.symbol !== symbol) continue;
                if (a.last != null && (a.last - a.price) * (bar.close - a.price) <= 0) {
                    toast(`Alert: ${symbol} crossed ${a.price}.`, 'info', 10_000);
                    sendNotice('Price alert', `${symbol} crossed ${a.price}.`, chart, account());
                    a.price = NaN; // marked for removal
                    fired = true;
                } else a.last = bar.close;
            }
            if (fired) {
                alerts = list().filter((a) => !Number.isNaN(a.price));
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
