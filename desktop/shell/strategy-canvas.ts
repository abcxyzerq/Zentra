import { registerIcon, registerSidePanel, type InputSchema, type WidgetContext } from '../../src/plugin';
import { injectStyles } from '../../src/ui';
import { VelaWorkspace } from '../../src/workspace';
import type { Mt5Provider } from '../../src/data/providers/mt5';
import { timeframeLabel } from '../../src/widget/timeframe';
import { Dialog } from '@luxalgo/vela-ui/dialog';
import { DropdownMenu, type MenuItemDescriptor } from '@luxalgo/vela-ui/dropdown-menu';
import { createButton } from '@luxalgo/vela-ui/button';
import { iconEl } from '@luxalgo/vela-ui/icons';
import { createNumberInput } from '@luxalgo/vela-ui/number-input';
import { createSelect } from '@luxalgo/vela-ui/select';
import { createSwitch } from '@luxalgo/vela-ui/switch';
import { createToggleGroup } from '@luxalgo/vela-ui/toggle-group';
import { disposeWithin } from '@luxalgo/vela-ui/dispose';
import { el } from '../lib/dom';
import { modal } from '../lib/modal';
import { createScriptRunner, SCRIPT_LANGUAGE } from '../indicators/script/engine';
import type { LiveSizing, LiveState, LiveStrategy } from '../algo/runner';
import type { Sizing } from '../algo/properties';
import {
    addChart,
    addStrategy,
    canLink,
    canvasStore,
    clearSpot,
    effectiveSizing,
    freeMagic,
    linksOfChart,
    newId,
    CARD_LIMITS,
    PLOT_LIMITS,
    removeNode,
    type Canvas,
    type ChartNode,
    type Link,
    type StrategyNode,
} from '../algo/strategy-links';
import { midpoint, roundedPath, routeWire } from '../algo/wire-route';
import { readJson, writeJson } from '../lib/storage';
import type { TradeFeed } from '../trading/trade-feed';
import { liveRunner, STRATEGY_PANEL_ID } from './live-strategies';
import { isStrategy, scriptIndicatorId, scriptStore } from './script-store';
import { desktopChartOptions, DESKTOP_TIMEFRAMES } from './workspace';
import { onTabContent } from './layouts';
import { listPresets } from './backtest-presets';
import { queueBacktest } from './backtest-panel';
import { BACKTEST_PANEL_ID } from './script-panel';
import { valueFields, type Values } from './strategy-values';

export { STRATEGY_PANEL_ID };

/** Node geometry in canvas units: wires are drawn from it, not measured. */
const CHART_W = 420;
const PLOT_H = 220;
const STRATEGY_W = 220;
const STRATEGY_H = 110;
const chartW = (n: ChartNode): number => n.w ?? CHART_W;
const plotH = (n: ChartNode): number => n.h ?? PLOT_H;
const cardW = (s: StrategyNode): number => s.w ?? STRATEGY_W;
/** Where the open-orders side panel's shown state is kept. */
const ORDERS_KEY = 'zentra.strategies.orders';
const CHART_PORT_Y = 21;
const STRATEGY_PORT_Y = 44;
const ZOOM_MIN = 0.25;
const ZOOM_MAX = 2;
const TIMEFRAMES = ['1', '5', '15', '30', '60', '240', 'D'];
const SIZINGS: { value: Sizing; label: string }[] = [
    { value: 'lots', label: 'Lots' },
    { value: 'equity', label: '% of equity' },
    { value: 'risk', label: '% risk' },
];

const STYLE = `
.vela-panel-body:has(> .zsc) { padding:0; overflow:hidden; }
.zsc [hidden] { display:none; }
.zsc { display:flex; flex-direction:column; height:100%; min-height:0; font:13px/1.4 var(--vela-font, sans-serif); color:var(--vela-fg); font-variant-numeric:tabular-nums; }
.zsc-bar { display:flex; flex-wrap:wrap; align-items:center; gap:6px; padding:8px 10px; border-bottom:1px solid var(--vela-border); }
.zsc-status { margin-left:auto; display:flex; flex-wrap:wrap; align-items:center; gap:4px 10px; color:var(--vela-fg-muted); font-size:12px; }
.zsc-dot { width:8px; height:8px; border-radius:50%; background:var(--vela-fg-faint); flex:none; display:inline-block; }
.zsc-dot[data-on='true'] { background:var(--vela-up); }
.zsc-stage { position:relative; flex:1; min-height:0; overflow:hidden; cursor:grab; touch-action:none; background-color:var(--vela-surface-sunken); background-image:radial-gradient(circle, var(--vela-border-strong) 1.2px, transparent 1.4px); }
.zsc-stage[data-panning='true'] { cursor:grabbing; }
.zsc-world { position:absolute; left:0; top:0; transform-origin:0 0; }
.zsc-wires { position:absolute; left:0; top:0; width:1px; height:1px; overflow:visible; pointer-events:none; }
.zsc-wires path { fill:none; stroke-width:2.5; }
.zsc-wires path[data-state='paused'] { stroke-dasharray:6 5; }
.zsc-wires path[data-state='stopped'] { stroke-dasharray:3 5; }
.zsc-chip { all:unset; position:absolute; transform:translate(-50%,-50%); box-sizing:border-box; padding:1px 9px; border-radius:10px; font-size:11px; font-weight:600; cursor:pointer; background:var(--vela-surface-elev); border:1px solid var(--vela-border); color:var(--vela-fg-bright); white-space:nowrap; }
.zsc-chip:hover { border-color:var(--vela-border-strong); }
.zsc-chip:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zsc-chip[data-state='live'] { color:var(--vela-up); }
.zsc-chip[data-state='stopped'] { color:var(--vela-danger); }
.zsc-node { position:absolute; box-sizing:border-box; background:var(--vela-surface-elev); border:1px solid var(--vela-border); border-radius:12px; box-shadow:0 2px 6px var(--vela-shadow, rgba(0,0,0,.08)); cursor:default; }
.zsc-node[data-state='live'] { border-color:color-mix(in srgb, var(--zsc-color) 55%, var(--vela-border)); }
.zsc-node[data-state='stopped'] { border-color:color-mix(in srgb, var(--vela-danger) 55%, var(--vela-border)); }
.zsc-head { display:flex; align-items:center; gap:6px; min-height:42px; box-sizing:border-box; padding:6px 6px 6px 12px; border-bottom:1px solid var(--vela-border); cursor:move; }
.zsc-card .zsc-head { border-bottom:0; padding-bottom:2px; }
.zsc-title { font-weight:600; color:var(--vela-fg-bright); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; min-width:0; }
.zsc-pill { all:unset; box-sizing:border-box; height:24px; padding:0 8px; border:1px solid var(--vela-border); border-radius:6px; font-size:12px; color:var(--vela-fg-bright); cursor:pointer; white-space:nowrap; display:inline-flex; align-items:center; }
.zsc-pill:hover { border-color:var(--vela-border-strong); background:var(--vela-hover); }
.zsc-pill:focus-visible, .zsc-icon:focus-visible { box-shadow:0 0 0 2px var(--vela-focus); }
.zsc-icon { all:unset; box-sizing:border-box; width:26px; height:26px; border-radius:6px; display:inline-flex; align-items:center; justify-content:center; color:var(--vela-fg-muted); cursor:pointer; flex:none; }
.zsc-icon:hover { background:var(--vela-hover); color:var(--vela-fg-bright); }
.zsc-push { margin-left:auto; }
.zsc-plot { position:relative; overflow:hidden; }
/* The chart runs at 1:1 inside the zoomed canvas: it measures its box and reads pointers in
   screen pixels, so a scaled box would draw it smaller than its frame and offset the cursor. */
.zsc-plot > [data-chart-only] { position:absolute; left:0; top:0; width:calc(100% * var(--zsc-z, 1)); height:calc(100% * var(--zsc-z, 1)); transform:scale(calc(1 / var(--zsc-z, 1))); transform-origin:0 0; }
/* A canvas chart shows the price alone: no status line, legend toggle or empty top bar. */
.zsc-plot .vela-statusline, .zsc-plot .vela-widget-topbar { display:none; }
/* Nor the indicator legend, which a wide chart or a preset brings: the legend and its fold chip set their display inline. */
.zsc-plot [data-vela-pane], .zsc-plot .vela-ind-fold { display:none !important; }
.zsc-resize { position:absolute; right:0; bottom:0; width:16px; height:16px; cursor:nwse-resize; touch-action:none; z-index:3; background:linear-gradient(135deg, transparent 50%, var(--vela-border-strong) 50%, var(--vela-border-strong) 60%, transparent 60%, transparent 72%, var(--vela-border-strong) 72%, var(--vela-border-strong) 82%, transparent 82%); border-radius:0 0 12px 0; }
.zsc-foot-link + .zsc-foot-link { border-top:1px solid var(--vela-border); padding-top:6px; }
.zsc-foot-link { display:flex; flex-direction:column; gap:4px; }
.zsc-plot > .zsc-wait { position:absolute; inset:0; display:flex; align-items:center; justify-content:center; color:var(--vela-fg-muted); font-size:12px; }
.zsc-foot { padding:8px 12px 10px; border-top:1px solid var(--vela-border); background:color-mix(in srgb, var(--zsc-color) 7%, transparent); border-radius:0 0 12px 12px; display:flex; flex-direction:column; gap:6px; }
.zsc-foot-row { display:flex; align-items:center; gap:6px; }
.zsc-grid { display:grid; grid-template-columns:repeat(4, minmax(0,1fr)); gap:4px; }
.zsc-k { display:block; font-size:11px; color:var(--vela-fg-muted); }
.zsc-badge { font-size:11px; font-weight:600; border-radius:10px; padding:1px 8px; margin-left:auto; background:var(--vela-active); color:var(--vela-fg-bright); }
.zsc-badge[data-state='live'] { background:color-mix(in srgb, var(--vela-up) 16%, transparent); color:var(--vela-up); }
.zsc-badge[data-state='stopped'] { background:color-mix(in srgb, var(--vela-danger) 14%, transparent); color:var(--vela-danger); }
.zsc-err { font-size:12px; color:var(--vela-danger); overflow-wrap:anywhere; }
.zsc-warn { font-size:12px; color:var(--vela-warning); overflow-wrap:anywhere; }
.zsc-up { color:var(--vela-up); } .zsc-down { color:var(--vela-down); }
.zsc-swatch { width:10px; height:10px; border-radius:50%; background:var(--zsc-color); flex:none; }
.zsc-card-body { padding:2px 14px 12px; display:flex; flex-direction:column; gap:4px; font-size:12px; color:var(--vela-fg-muted); }
.zsc-link-btn { all:unset; cursor:pointer; color:var(--vela-accent); font-size:12px; }
.zsc-link-btn:hover { text-decoration:underline; }
.zsc-port { position:absolute; width:14px; height:14px; margin:-7px 0 0 -7px; border-radius:50%; box-sizing:border-box; border:2px solid var(--vela-surface-elev); background:var(--vela-surface-sunken); box-shadow:0 0 0 1px var(--vela-border-strong); cursor:crosshair; }
.zsc-port[data-linked='true'] { background:var(--zsc-color); }
.zsc-port:hover, .zsc-port[data-valid='true'] { box-shadow:0 0 0 2px var(--vela-accent); }
.zsc-stage[data-linking='true'] .zsc-port:not([data-valid='true']):not([data-from='true']) { opacity:.35; }
.zsc-empty { position:absolute; inset:0; display:flex; flex-direction:column; align-items:center; justify-content:center; gap:6px; color:var(--vela-fg-muted); pointer-events:none; text-align:center; padding:20px; }
.zsc-empty b { color:var(--vela-fg-bright); font-size:14px; }
.zsc-zoom { position:absolute; left:12px; bottom:12px; display:flex; align-items:center; gap:2px; padding:2px; background:var(--vela-surface-elev); border:1px solid var(--vela-border); border-radius:10px; }
.zsc-zoom span { min-width:44px; text-align:center; font-size:12px; }
.zsc-zoom .zsc-icon { color:var(--vela-fg); font-size:17px; line-height:1; }
.zsc-pop { background:var(--vela-surface-elev); border:1px solid var(--vela-border); border-radius:10px; box-shadow:0 12px 32px var(--vela-shadow, rgba(0,0,0,.18)); padding:8px; display:flex; flex-direction:column; gap:6px; width:280px; max-height:420px; }
.zsc { position:relative; }
.zsc-float { position:absolute; z-index:30; box-sizing:border-box; }
.zsc-pop-list { overflow:auto; display:flex; flex-direction:column; min-height:0; }
.zsc-pop-item { all:unset; padding:6px 8px; border-radius:6px; cursor:pointer; display:flex; gap:8px; }
.zsc-pop-item:hover, .zsc-pop-item:focus-visible { background:var(--vela-hover); }
.zsc-pop-item small { color:var(--vela-fg-muted); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.zsc-pop input[type=search] { box-sizing:border-box; width:100%; height:30px; padding:0 8px; border:1px solid var(--vela-border); border-radius:6px; background:var(--vela-surface-sunken); color:var(--vela-fg); font:inherit; }
.zsc-form { display:flex; flex-direction:column; gap:10px; min-width:min(460px, 86vw); max-height:68vh; overflow:auto; }
.zsc-h { font-size:11px; font-weight:600; letter-spacing:.04em; text-transform:uppercase; color:var(--vela-fg-muted); display:flex; align-items:center; gap:8px; }
.zsc-h > :last-child:not(:first-child) { margin-left:auto; text-transform:none; letter-spacing:0; font-weight:400; }
.zsc-form .zb-sv-row, .zsc-pop .zb-sv-row { display:grid; grid-template-columns:1fr 130px; align-items:center; gap:10px; font-size:12.5px; }
.zsc-sw-row { display:flex; align-items:center; justify-content:space-between; gap:10px; font-size:12.5px; white-space:nowrap; }
.zsc-form .zb-sv-group { font-size:11px; color:var(--vela-fg-muted); margin-top:4px; }
.zsc-note { font-size:12px; color:var(--vela-fg-muted); }
.zsc-main { flex:1; min-height:0; display:flex; }
.zsc-main > .zsc-stage { flex:1; min-width:0; }
.zsc-orders { width:320px; flex:none; border-left:1px solid var(--vela-border); background:var(--vela-surface); overflow:auto; display:flex; flex-direction:column; }
.zsc-orders-head { display:flex; align-items:center; gap:8px; padding:10px 12px; border-bottom:1px solid var(--vela-border); position:sticky; top:0; background:var(--vela-surface); }
.zsc-orders-head b { color:var(--vela-fg-bright); }
.zsc-orders-head span { margin-left:auto; font-size:12px; color:var(--vela-fg-muted); }
.zsc-og { padding:8px 12px; border-bottom:1px solid var(--vela-border); display:flex; flex-direction:column; gap:4px; }
.zsc-og-head { display:flex; align-items:center; gap:6px; min-width:0; }
.zsc-og-head small { color:var(--vela-fg-muted); white-space:nowrap; }
.zsc-ord { display:grid; grid-template-columns:auto 1fr auto; gap:2px 8px; font-size:12px; padding:4px 0 2px 16px; }
.zsc-ord + .zsc-ord { border-top:1px dashed var(--vela-border); }
.zsc-ord b { color:var(--vela-fg-bright); }
.zsc-ord .zsc-k { grid-column:2 / 4; }
.zsc-ord-side[data-side='buy'] { color:var(--vela-up); } .zsc-ord-side[data-side='sell'] { color:var(--vela-down); }
.zsc-orders .zsc-note { padding:16px 12px; }
`;

const COLORS = ['#e8743b', '#8b5cf6', '#2f6fed', '#16a34a', '#d946ef', '#0891b2', '#ca8a04', '#64748b'];
/** An element with inline layout only. */
function styled<K extends keyof HTMLElementTagNameMap>(tag: K, css: string, ...children: Array<Node | string>): HTMLElementTagNameMap[K] {
    const node = el(tag, '', ...children);
    node.style.cssText = css;
    return node;
}
const bare = (symbol: string): string => symbol.replace(/^[^:]*:/, '');
const money = (n: number): string => `${n >= 0 ? '+' : '−'}${Math.abs(n).toFixed(2)}`;
const dateOf = (ms: number): string => new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
const tfText = (tf: string): string => timeframeLabel(tf);
const scriptName = (id: string): string => scriptStore.get(id)?.name || 'Deleted script';

interface Presets {
    (): readonly { name: string; state: unknown }[];
}

export interface StrategyCanvasOptions {
    mt5: Mt5Provider;
    /** The terminal's account: positions by magic number, equity, connection. */
    feed: TradeFeed;
    /** The saved layout presets a chart can wear. */
    presets: Presets;
}

/** Each strategy's inputs as the script declares them, by source. */
const schemas = new Map<string, Promise<InputSchema[]>>();
let schemaRunner: ReturnType<typeof createScriptRunner> | undefined;
function schemaOf(source: string): Promise<InputSchema[]> {
    let known = schemas.get(source);
    if (!known) {
        schemaRunner ??= createScriptRunner();
        known = schemaRunner.run(source, [], {}, true).then((r) => r.inputs ?? []);
        known.catch(() => schemas.delete(source));
        schemas.set(source, known);
    }
    return known;
}

/** The run a link would start: its strategy's saved code on its chart's market. */
function runOf(c: Canvas, link: Link): LiveStrategy | null {
    const script = scriptStore.get(link.strategyId);
    const chart = c.charts.find((n) => n.id === link.chartId);
    if (!script || !chart) return null;
    return {
        key: link.id,
        id: script.id,
        name: script.name,
        source: script.source,
        symbol: bare(chart.symbol),
        timeframe: chart.timeframe,
        magic: link.magic,
        inputs: { ...link.inputs },
        since: Date.now(),
        sizing: effectiveSizing(c, link),
    };
}

type LinkState = 'live' | 'paused' | 'stopped';
const runFor = (link: Link): LiveState | undefined =>
    liveRunner()
        ?.list()
        .find((r) => r.strategy.key === link.id);
const stateOf = (link: Link): LinkState => (runFor(link) ? 'live' : link.stopped ? 'stopped' : 'paused');

/** Ask before a link sends real orders, then start it. */
function startLive(host: HTMLElement, feed: TradeFeed, link: Link): void {
    const runner = liveRunner();
    const c = canvasStore.get();
    const run = runOf(c, link);
    if (!runner || !run) return;
    const account = feed.snapshot?.account;
    const lines = [
        `“${run.name}” will trade ${run.symbol} ${tfText(run.timeframe)} through ZentraAlgo under magic ${run.magic}, with real orders${account ? ` on account ${account.login}` : ''}.`,
        'Pause or unlink it at any time; its open position stays open.',
        ...(runner.connected ? [] : ['ZentraAlgo is not connected in MetaTrader 5 yet: trading starts once it connects.']),
    ];
    modal(
        host,
        'Trade this link live?',
        lines.map((text) => el('div', { textContent: text })),
        {
            text: 'Start live',
            destructive: true,
            run: () => {
                canvasStore.update(() => delete link.stopped);
                runner.start(run);
            },
        },
    );
}

/**
 * The Strategies tab: an endless canvas of charts and strategy cards. A line from a strategy to a
 * chart is a live run of that strategy on the chart's market, with its own inputs and magic
 * number; nothing about it lives on the workspace's charts.
 */
export function registerStrategyCanvas(opts: StrategyCanvasOptions): void {
    registerIcon(
        'desktop-strategies',
        '<svg viewBox="0 0 16 16" width="1em" height="1em" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><rect x="1.5" y="2.5" width="5" height="4" rx="1"/><rect x="9.5" y="9.5" width="5" height="4" rx="1"/><path d="M6.5 4.5c3 0 1 7 3 7"/></svg>',
    );
    registerSidePanel({
        id: STRATEGY_PANEL_ID,
        title: 'Strategies',
        icon: 'desktop-strategies',
        width: 560,
        resizable: true,
        minWidth: 380,
        maximizable: true,
        mount(ctx, body, header) {
            injectStyles('zsc-style', STYLE);
            return mountCanvas(ctx, body, header, opts);
        },
    });
}

function mountCanvas(ctx: WidgetContext, body: HTMLElement, header: { setMaximized(on: boolean): void }, opts: StrategyCanvasOptions) {
    const { feed } = opts;
    const runner = liveRunner();
    const store = canvasStore;
    const c = (): Canvas => store.get();

    // ── Shell ───────────────────────────────────────────────────────────────────────────────
    const addSymbolBtn = createButton({ text: 'Add symbol', icon: 'plus', variant: 'outline', size: 'sm', onClick: () => pickSymbol(addSymbolBtn.el) });
    const addStrategyBtn = createButton({ text: 'Add strategy', icon: 'plus', variant: 'outline', size: 'sm', onClick: (e) => pickStrategy(e as MouseEvent) });
    const sharedBtn = createButton({ text: 'Shared settings', variant: 'outline', size: 'sm', onClick: () => editShared(sharedBtn.el) });
    const ordersBtn = createButton({ text: 'Open orders', variant: 'outline', size: 'sm', onClick: () => showOrders(orders.hidden) });
    const pauseAll = createButton({
        text: 'Pause all',
        variant: 'outline',
        size: 'sm',
        onClick: () => runner?.list().forEach((r) => runner.stop(r.strategy.key)),
    });
    const dot = el('span', { className: 'zsc-dot' });
    const conn = el('span', {});
    const counts = el('span', {});
    const status = el('div', 'zsc-status', styled('span', 'display:flex;align-items:center;gap:6px', dot, conn), counts, pauseAll.el);
    const bar = el('div', 'zsc-bar', addSymbolBtn.el, addStrategyBtn.el, sharedBtn.el, ordersBtn.el, status);

    const wires = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    wires.classList.add('zsc-wires');
    wires.setAttribute('aria-hidden', 'true');
    const world = el('div', 'zsc-world', wires);
    const empty = el(
        'div',
        'zsc-empty',
        el('b', { textContent: 'Nothing on the canvas yet' }),
        el('span', { textContent: 'Add a symbol and a strategy, then drag a line between their dots to trade it.' }),
    );
    const zoomText = el('span', { textContent: '100%' });
    const zoomBox = el(
        'div',
        'zsc-zoom',
        el('button', { type: 'button', className: 'zsc-icon', textContent: '−', ariaLabel: 'Zoom out', title: 'Zoom out', onclick: () => zoomBy(1 / 1.2) }),
        zoomText,
        el('button', { type: 'button', className: 'zsc-icon', textContent: '+', ariaLabel: 'Zoom in', title: 'Zoom in', onclick: () => zoomBy(1.2) }),
        el('button', { type: 'button', className: 'zsc-pill', textContent: 'Fit', onclick: () => fit() }),
    );
    const stage = el('div', 'zsc-stage', world, empty, zoomBox);
    stage.setAttribute('aria-label', 'Strategies canvas');
    const orders = el('aside', { className: 'zsc-orders', ariaLabel: 'Open orders of the strategies' });
    const root = el('div', 'zsc', bar, el('div', 'zsc-main', stage, orders));
    function showOrders(on: boolean): void {
        orders.hidden = !on;
        ordersBtn.el.setAttribute('aria-pressed', String(on));
        writeJson(ORDERS_KEY, on);
        if (on) renderOrders();
    }
    showOrders(readJson(ORDERS_KEY) === true);
    body.append(root);

    // One menu for every right place: rebuilt on each open, so no node owns a kit control.
    let onMenu: (id: string) => void = () => {};
    const menu = new DropdownMenu({ host: ctx.host, items: [], onSelect: (id) => onMenu(id) });
    const openMenu = (x: number, y: number, items: MenuItemDescriptor[], select: (id: string) => void): void => {
        onMenu = select;
        menu.setItems(items);
        menu.openAt(x, y);
    };

    // ── View: pan and zoom ──────────────────────────────────────────────────────────────────
    const applyView = (): void => {
        const { x, y, zoom } = c().view;
        world.style.transform = `translate(${x}px, ${y}px) scale(${zoom})`;
        world.style.setProperty('--zsc-z', String(zoom));
        stage.style.backgroundSize = `${22 * zoom}px ${22 * zoom}px`;
        stage.style.backgroundPosition = `${x}px ${y}px`;
        zoomText.textContent = `${Math.round(zoom * 100)}%`;
    };
    let saveTimer: ReturnType<typeof setTimeout> | undefined;
    const saveSoon = (): void => {
        clearTimeout(saveTimer);
        saveTimer = setTimeout(() => store.update(() => {}), 300);
    };
    function zoomAt(next: number, sx: number, sy: number): void {
        const v = c().view;
        const zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, next));
        // The canvas point under the cursor stays under it.
        v.x = sx - ((sx - v.x) / v.zoom) * zoom;
        v.y = sy - ((sy - v.y) / v.zoom) * zoom;
        v.zoom = zoom;
        applyView();
        saveSoon();
    }
    function zoomBy(f: number): void {
        const r = stage.getBoundingClientRect();
        zoomAt(c().view.zoom * f, r.width / 2, r.height / 2);
    }
    function fit(): void {
        const all = boxes();
        const r = stage.getBoundingClientRect();
        if (!all.length || !r.width) return;
        const minX = Math.min(...all.map((b) => b.x));
        const minY = Math.min(...all.map((b) => b.y));
        const maxX = Math.max(...all.map((b) => b.x + b.w));
        const maxY = Math.max(...all.map((b) => b.y + b.h));
        const pad = 40;
        const zoom = Math.min(1, ZOOM_MAX, Math.max(ZOOM_MIN, Math.min((r.width - pad * 2) / (maxX - minX), (r.height - pad * 2) / (maxY - minY))));
        const v = c().view;
        v.zoom = zoom;
        v.x = (r.width - (maxX - minX) * zoom) / 2 - minX * zoom;
        v.y = (r.height - (maxY - minY) * zoom) / 2 - minY * zoom;
        applyView();
        saveSoon();
    }
    stage.addEventListener(
        'wheel',
        (e) => {
            e.preventDefault();
            const r = stage.getBoundingClientRect();
            zoomAt(c().view.zoom * Math.exp(-e.deltaY * 0.0015), e.clientX - r.left, e.clientY - r.top);
        },
        { passive: false },
    );
    /** The canvas point under a pointer. */
    const toWorld = (e: PointerEvent): { x: number; y: number } => {
        const r = stage.getBoundingClientRect();
        const v = c().view;
        return { x: (e.clientX - r.left - v.x) / v.zoom, y: (e.clientY - r.top - v.y) / v.zoom };
    };

    /** Follow the pointer from `down` until it is released; `move` gets the travel in screen pixels. */
    const drag = (down: PointerEvent, move: (dx: number, dy: number, e: PointerEvent) => void, end: (e: PointerEvent) => void): void => {
        const target = down.currentTarget as HTMLElement;
        target.setPointerCapture(down.pointerId);
        const onMove = (e: PointerEvent) => move(e.clientX - down.clientX, e.clientY - down.clientY, e);
        const onUp = (e: PointerEvent) => {
            target.removeEventListener('pointermove', onMove);
            target.removeEventListener('pointerup', onUp);
            target.removeEventListener('pointercancel', onUp);
            end(e);
        };
        target.addEventListener('pointermove', onMove);
        target.addEventListener('pointerup', onUp);
        target.addEventListener('pointercancel', onUp);
    };

    stage.addEventListener('pointerdown', (e) => {
        if (e.button !== 0 || (e.target !== stage && e.target !== world)) return;
        const v = c().view;
        const from = { x: v.x, y: v.y };
        stage.dataset.panning = 'true';
        drag(
            e,
            (dx, dy) => {
                v.x = from.x + dx;
                v.y = from.y + dy;
                applyView();
            },
            () => {
                delete stage.dataset.panning;
                saveSoon();
            },
        );
    });

    // ── Nodes ───────────────────────────────────────────────────────────────────────────────
    interface ChartEl {
        el: HTMLElement;
        head: HTMLElement;
        plot: HTMLElement;
        foot: HTMLElement;
        ws?: VelaWorkspace;
        /** What the built chart shows: a change rebuilds it. */
        sig?: string;
    }
    const nodeEls = new Map<string, ChartEl>();
    const cardEls = new Map<string, HTMLElement>();
    const colorOf = (strategyId: string): string =>
        COLORS[
            Math.max(
                0,
                c().strategies.findIndex((s) => s.id === strategyId),
            ) % COLORS.length
        ]!;

    function iconButton(icon: string, label: string, run: (e: MouseEvent) => void): HTMLButtonElement {
        const b = el('button', { type: 'button', className: 'zsc-icon', ariaLabel: label, title: label });
        b.append(iconEl(icon));
        b.addEventListener('click', (e) => {
            e.stopPropagation();
            run(e);
        });
        return b;
    }

    const port = (kind: 'chart' | 'strategy', id: string, side: 'l' | 'r', top: number): HTMLElement => {
        const p = el('span', { className: 'zsc-port', title: 'Drag to a strategy or a chart to link them' });
        Object.assign(p.dataset, { kind, id, side });
        p.style.left = side === 'l' ? '0' : '100%';
        p.style.top = `${top}px`;
        p.addEventListener('pointerdown', (e) => startWire(e, kind, id));
        return p;
    };

    /** Drag a node by its header; the canvas saves when it is dropped. */
    const movable = (handle: HTMLElement, node: { x: number; y: number }, box: HTMLElement): void => {
        handle.addEventListener('pointerdown', (e) => {
            if (e.button !== 0 || (e.target as HTMLElement).closest('button')) return;
            e.stopPropagation();
            const from = { x: node.x, y: node.y };
            drag(
                e,
                (dx, dy) => {
                    const z = c().view.zoom;
                    node.x = Math.round(from.x + dx / z);
                    node.y = Math.round(from.y + dy / z);
                    box.style.left = `${node.x}px`;
                    box.style.top = `${node.y}px`;
                    drawWires();
                },
                () => store.update(() => {}),
            );
        });
    };

    function chartEl(n: ChartNode): ChartEl {
        let entry = nodeEls.get(n.id);
        if (!entry) {
            const head = el('div', 'zsc-head');
            const plot = el('div', 'zsc-plot');
            const foot = el('div', 'zsc-foot');
            const grip = el('span', { className: 'zsc-resize', title: 'Drag to resize the chart' });
            // The chart pans and zooms on its own: its presses and wheel stay off the canvas.
            plot.addEventListener('pointerdown', (ev) => ev.stopPropagation());
            plot.addEventListener('wheel', (ev) => ev.stopPropagation());
            // A preview's menu: its view and its settings, none of a tab chart's tools.
            plot.addEventListener('contextmenu', (ev) => chartMenu(n.id, ev), true);
            const box = el('div', 'zsc-node', head, plot, foot, port('chart', n.id, 'r', CHART_PORT_Y), grip);
            world.append(box);
            entry = { el: box, head, plot, foot };
            nodeEls.set(n.id, entry);
            movable(head, n, box);
            resizable(
                grip,
                PLOT_LIMITS,
                () => ({ w: chartW(n), h: plotH(n) }),
                (w, h) => {
                    n.w = w;
                    n.h = h;
                    box.style.width = `${w}px`;
                    plot.style.height = `${h}px`;
                },
            );
        }
        return entry;
    }

    function chartMenu(chartId: string, ev: MouseEvent): void {
        ev.preventDefault();
        ev.stopPropagation();
        const chart = nodeEls.get(chartId)?.ws?.context().chart;
        if (!chart) return;
        openMenu(
            ev.clientX,
            ev.clientY,
            [
                { id: 'reset', label: 'Reset chart view', icon: 'reset' },
                { id: 'settings', label: 'Settings…', icon: 'gear', separatorBefore: true },
            ],
            (id) => {
                if (id === 'settings') {
                    chart.renderer.openSettings();
                    return;
                }
                chart.renderer.set('autoScale', true);
                chart.setVisibleRangePreset('ALL');
            },
        );
    }

    /** Drag a corner grip to size a node within `limits`; the canvas saves when it is dropped. */
    function resizable(
        grip: HTMLElement,
        limits: { minW: number; maxW: number; minH: number; maxH: number },
        size: () => { w: number; h: number },
        set: (w: number, h: number) => void,
    ): void {
        grip.addEventListener('pointerdown', (e) => {
            if (e.button !== 0) return;
            e.stopPropagation();
            const from = size();
            drag(
                e,
                (dx, dy) => {
                    const z = c().view.zoom;
                    set(
                        Math.round(Math.min(limits.maxW, Math.max(limits.minW, from.w + dx / z))),
                        Math.round(Math.min(limits.maxH, Math.max(limits.minH, from.h + dy / z))),
                    );
                    drawWires();
                },
                () => store.update(() => {}),
            );
        });
    }

    function renderChart(n: ChartNode): void {
        const e = chartEl(n);
        const links = linksOfChart(c(), n.id);
        const states = links.map(stateOf);
        const state = states.includes('stopped') ? 'stopped' : states.includes('live') ? 'live' : states.length ? 'paused' : '';
        e.el.style.left = `${n.x}px`;
        e.el.style.top = `${n.y}px`;
        e.el.style.width = `${chartW(n)}px`;
        e.plot.style.height = `${plotH(n)}px`;
        e.el.dataset.state = state;
        e.el.style.setProperty('--zsc-color', links[0] ? colorOf(links[0].strategyId) : 'var(--vela-fg-faint)');
        for (const p of e.el.querySelectorAll<HTMLElement>('.zsc-port')) p.dataset.linked = String(links.length > 0);
        const tf = el('button', { type: 'button', className: 'zsc-pill', textContent: tfText(n.timeframe), title: 'Timeframe' });
        tf.addEventListener('click', (ev) =>
            openMenu(
                ev.clientX,
                ev.clientY,
                TIMEFRAMES.filter((t) => DESKTOP_TIMEFRAMES.includes(t)).map((t) => ({ id: t, label: tfText(t), checked: t === n.timeframe })),
                (id) => changeChart(n, { timeframe: id }),
            ),
        );
        const preset = el('button', { type: 'button', className: 'zsc-pill', textContent: n.preset ? `Preset: ${n.preset}` : 'Preset', title: 'Chart preset' });
        preset.addEventListener('click', (ev) => {
            const names = opts.presets().map((p) => p.name);
            const items: MenuItemDescriptor[] = [
                { id: '', label: 'No preset', checked: !n.preset },
                ...names.map((name, i) => ({ id: `p:${name}`, label: name, checked: name === n.preset, separatorBefore: i === 0 })),
            ];
            if (!names.length) items.push({ id: 'none', label: 'Save a layout preset from the top bar first', disabled: true, separatorBefore: true });
            openMenu(ev.clientX, ev.clientY, items, (id) => changeChart(n, id ? { preset: id.slice(2) } : { preset: undefined }));
        });
        e.head.replaceChildren(
            el('span', { className: 'zsc-title', textContent: bare(n.symbol) }),
            tf,
            preset,
            el('span', 'zsc-push'),
            iconButton('close', `Remove ${bare(n.symbol)}`, () => removeWithRuns('chart', n.id)),
        );
        e.foot.hidden = !links.length;
        e.foot.replaceChildren(...links.map(footOf));
    }

    /** One linked strategy's line in a chart's footer: its state, magic number, position and P&L. */
    function footOf(link: Link): HTMLElement {
        const state = stateOf(link);
        const run = runFor(link);
        const badge = el('span', { className: 'zsc-badge', textContent: state === 'live' ? 'Live' : state === 'stopped' ? 'Stopped' : 'Paused' });
        badge.dataset.state = state;
        const top = el('div', 'zsc-foot-row', el('span', 'zsc-swatch'), el('b', { className: 'zsc-title', textContent: scriptName(link.strategyId) }), badge);
        const positions = (feed.snapshot?.positions ?? []).filter((p) => p.magic === link.magic);
        const lots = positions.reduce((s, p) => s + p.volume, 0);
        const side = positions[0] ? (positions[0].side === 'buy' ? 'Long' : 'Short') : '';
        const pnl = positions.reduce((s, p) => s + p.profit + p.swap, 0);
        const cell = (k: string, v: string | HTMLElement) => el('span', {}, el('span', { className: 'zsc-k', textContent: k }), v);
        const out = [top];
        if (state === 'stopped') out.push(el('div', { className: 'zsc-err', textContent: `${link.stopped} Its position stays open.` }));
        else if (run?.error) out.push(el('div', { className: 'zsc-warn', textContent: run.error }));
        out.push(
            el(
                'div',
                'zsc-grid',
                cell('Since', run ? dateOf(run.strategy.since) : '—'),
                cell('Magic', String(link.magic)),
                cell('Position', positions.length ? `${side} ${+lots.toFixed(2)}${positions.length > 1 ? ` ×${positions.length}` : ''}` : 'Flat'),
                cell('P&L', positions.length ? el('b', { className: pnl >= 0 ? 'zsc-up' : 'zsc-down', textContent: money(pnl) }) : '—'),
            ),
        );
        const box = el('div', 'zsc-foot-link', ...out);
        box.style.setProperty('--zsc-color', colorOf(link.strategyId));
        return box;
    }

    function renderCard(s: StrategyNode): void {
        let box = cardEls.get(s.id);
        if (!box) {
            box = el('div', 'zsc-node zsc-card');
            world.append(box);
            cardEls.set(s.id, box);
        }
        const script = scriptStore.get(s.id);
        const links = c().links.filter((l) => l.strategyId === s.id);
        const live = links.map(runFor).filter((r): r is LiveState => !!r);
        const stale = script ? live.filter((r) => r.strategy.source !== script.source) : [];
        box.style.left = `${s.x}px`;
        box.style.top = `${s.y}px`;
        box.style.width = `${cardW(s)}px`;
        box.style.minHeight = s.h ? `${s.h}px` : '';
        box.style.setProperty('--zsc-color', colorOf(s.id));
        const gear = links.length ? [iconButton('gear', `Inputs of ${scriptName(s.id)}`, (ev) => editInputs(s.id, ev))] : [];
        const head = el(
            'div',
            'zsc-head',
            el('span', 'zsc-swatch'),
            el('span', { className: 'zsc-title', textContent: scriptName(s.id) }),
            el('span', 'zsc-push'),
            ...gear,
            iconButton('close', `Remove ${scriptName(s.id)}`, () => removeWithRuns('strategy', s.id)),
        );
        const lines: (HTMLElement | string)[] = [el('span', { textContent: script ? 'Strategy' : 'The script was deleted. Its runs keep their code.' })];
        lines.push(
            el('span', {
                textContent: links.length ? `${links.length} chart${links.length > 1 ? 's' : ''} · ${live.length} live` : 'Not linked: drag a dot to a chart',
            }),
        );
        if (stale.length) {
            const update = el('button', {
                type: 'button',
                className: 'zsc-link-btn',
                textContent: `Code changed · update ${stale.length} live run${stale.length > 1 ? 's' : ''}`,
            });
            update.addEventListener('click', () => {
                for (const r of stale) runner?.update(r.strategy.key, { source: script!.source, name: script!.name });
            });
            lines.push(update);
        }
        const grip = el('span', { className: 'zsc-resize', title: 'Drag to resize the card' });
        const card = box;
        resizable(
            grip,
            CARD_LIMITS,
            () => ({ w: cardW(s), h: card.offsetHeight }),
            (w, h) => {
                s.w = w;
                s.h = h;
                card.style.width = `${w}px`;
                card.style.minHeight = `${h}px`;
            },
        );
        disposeWithin(box);
        box.replaceChildren(
            head,
            el('div', 'zsc-card-body', ...lines),
            port('strategy', s.id, 'l', STRATEGY_PORT_Y),
            port('strategy', s.id, 'r', STRATEGY_PORT_Y),
            grip,
        );
        for (const p of box.querySelectorAll<HTMLElement>('.zsc-port')) p.dataset.linked = String(links.length > 0);
        movable(head, s, box);
    }

    /** The gear of a strategy card: the inputs of its one link, or a pick of the charts it runs on. */
    function editInputs(strategyId: string, ev: MouseEvent): void {
        const links = c().links.filter((l) => l.strategyId === strategyId);
        if (links.length === 1) return openLinkDialog(strategyId, links[0]!.chartId, links[0]);
        const label = (l: Link) => {
            const n = c().charts.find((x) => x.id === l.chartId);
            return n ? `${bare(n.symbol)} ${tfText(n.timeframe)}` : l.chartId;
        };
        openMenu(
            ev.clientX,
            ev.clientY,
            links.map((l) => ({ id: l.id, label: label(l) })),
            (id) => {
                const link = links.find((l) => l.id === id);
                if (link) openLinkDialog(strategyId, link.chartId, link);
            },
        );
    }

    // ── Wires ───────────────────────────────────────────────────────────────────────────────
    /** The two port centres a link joins: the sides that face each other. */
    function endsOf(link: Link): { a: { x: number; y: number }; b: { x: number; y: number }; bSide: 'l' | 'r' } | null {
        const n = c().charts.find((x) => x.id === link.chartId);
        const s = c().strategies.find((x) => x.id === link.strategyId);
        if (!n || !s) return null;
        const right = s.x + cardW(s) / 2 >= n.x + chartW(n);
        return {
            a: { x: n.x + chartW(n), y: n.y + CHART_PORT_Y },
            b: { x: right ? s.x : s.x + cardW(s), y: s.y + STRATEGY_PORT_Y },
            bSide: right ? 'l' : 'r',
        };
    }
    const curve = (a: { x: number; y: number }, b: { x: number; y: number }): string => {
        const d = Math.max(40, Math.abs(b.x - a.x) / 2) * (b.x >= a.x ? 1 : -1);
        return `M${a.x} ${a.y} C${a.x + d} ${a.y} ${b.x - d} ${b.y} ${b.x} ${b.y}`;
    };
    const chips = new Map<string, HTMLButtonElement>();
    let tempWire: SVGPathElement | null = null;

    function drawWires(): void {
        const keep = new Set<string>();
        const paths: SVGPathElement[] = [];
        const obstacles = boxes();
        for (const link of c().links) {
            const ends = endsOf(link);
            if (!ends) continue;
            const state = stateOf(link);
            const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
            // Around the cards when a way exists, else straight across.
            const route = routeWire(ends.a, 'r', ends.b, ends.bSide, obstacles);
            path.setAttribute('d', route ? roundedPath(route) : curve(ends.a, ends.b));
            const mid = route ? midpoint(route) : { x: (ends.a.x + ends.b.x) / 2, y: (ends.a.y + ends.b.y) / 2 };
            path.dataset.state = state;
            path.style.stroke = state === 'stopped' ? 'var(--vela-danger)' : state === 'paused' ? 'var(--vela-fg-faint)' : colorOf(link.strategyId);
            paths.push(path);
            keep.add(link.id);
            let chip = chips.get(link.id);
            if (!chip) {
                chip = el('button', { type: 'button', className: 'zsc-chip' });
                chip.addEventListener('click', (e) => linkMenu(link.id, e));
                chips.set(link.id, chip);
                world.append(chip);
            }
            chip.textContent = state === 'live' ? 'Live' : state === 'stopped' ? 'Stopped' : 'Paused';
            chip.dataset.state = state;
            chip.setAttribute('aria-label', `${scriptName(link.strategyId)} link: ${chip.textContent}. Open its menu`);
            chip.style.left = `${mid.x}px`;
            chip.style.top = `${mid.y}px`;
        }
        for (const [id, chip] of chips) {
            if (keep.has(id)) continue;
            chip.remove();
            chips.delete(id);
        }
        wires.replaceChildren(...paths, ...(tempWire ? [tempWire] : []));
    }

    function startWire(e: PointerEvent, kind: 'chart' | 'strategy', id: string): void {
        if (e.button !== 0) return;
        e.stopPropagation();
        const from = e.currentTarget as HTMLElement;
        const box = from.parentElement!;
        const start = {
            x: (parseFloat(box.style.left) || 0) + (from.dataset.side === 'r' ? box.offsetWidth : 0),
            y: (parseFloat(box.style.top) || 0) + parseFloat(from.style.top),
        };
        const valid = (p: HTMLElement): boolean =>
            p.dataset.kind !== kind && (kind === 'strategy' ? canLink(c(), id, p.dataset.id!) : canLink(c(), p.dataset.id!, id));
        stage.dataset.linking = 'true';
        from.dataset.from = 'true';
        for (const p of world.querySelectorAll<HTMLElement>('.zsc-port')) if (valid(p)) p.dataset.valid = 'true';
        tempWire = document.createElementNS('http://www.w3.org/2000/svg', 'path');
        tempWire.style.stroke = 'var(--vela-accent)';
        tempWire.setAttribute('stroke-dasharray', '7 5');
        drag(
            e,
            (_dx, _dy, ev) => {
                tempWire?.setAttribute('d', curve(start, toWorld(ev)));
                drawWires();
            },
            (ev) => {
                tempWire = null;
                delete stage.dataset.linking;
                delete from.dataset.from;
                for (const p of world.querySelectorAll<HTMLElement>('.zsc-port')) delete p.dataset.valid;
                drawWires();
                const target = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>('.zsc-port');
                if (!target || !valid(target)) return;
                const [strategyId, chartId] = kind === 'strategy' ? [id, target.dataset.id!] : [target.dataset.id!, id];
                openLinkDialog(strategyId, chartId);
            },
        );
    }

    function linkMenu(linkId: string, e: MouseEvent): void {
        const link = c().links.find((l) => l.id === linkId);
        if (!link) return;
        const state = stateOf(link);
        const items: MenuItemDescriptor[] = [
            state === 'live' ? { id: 'pause', label: 'Pause' } : { id: 'live', label: 'Start live…', disabled: !runner || !scriptStore.get(link.strategyId) },
            { id: 'inputs', label: 'Inputs and size…' },
            { id: 'backtest', label: 'Backtest this link' },
            { id: 'unlink', label: 'Unlink…', separatorBefore: true },
        ];
        openMenu(e.clientX, e.clientY, items, (id) => {
            if (id === 'pause') runner?.stop(link.id);
            else if (id === 'live') startLive(ctx.host, feed, link);
            else if (id === 'inputs') openLinkDialog(link.strategyId, link.chartId, link);
            else if (id === 'backtest') {
                const chart = c().charts.find((n) => n.id === link.chartId);
                if (!chart) return;
                queueBacktest(link.strategyId, bare(chart.symbol), chart.timeframe, link.inputs);
                ctx.togglePanel(BACKTEST_PANEL_ID, true);
            } else if (id === 'unlink') unlink(link);
        });
    }

    function unlink(link: Link): void {
        const drop = () => {
            runner?.stop(link.id);
            store.update((cv) => (cv.links = cv.links.filter((l) => l !== link)));
        };
        if (!runFor(link)) return drop();
        modal(
            ctx.host,
            'Unlink and stop?',
            [
                el('div', {
                    textContent: `${scriptName(link.strategyId)} stops trading under magic ${link.magic}. Its open position stays open; close it in MetaTrader 5 if needed.`,
                }),
            ],
            {
                text: 'Unlink',
                destructive: true,
                run: drop,
            },
        );
    }

    function removeWithRuns(kind: 'chart' | 'strategy', id: string): void {
        const drop = () => store.update((cv) => removeNode(cv, kind, id).forEach((l) => runner?.stop(l.id)));
        const live = c().links.filter((l) => (kind === 'chart' ? l.chartId : l.strategyId) === id && runFor(l));
        if (!live.length) return drop();
        modal(
            ctx.host,
            'Remove and stop?',
            [el('div', { textContent: `${live.length} live run${live.length > 1 ? 's' : ''} stop. Open positions stay open.` })],
            { text: 'Remove', destructive: true, run: drop },
        );
    }

    /** A chart's new market or look; a live run on it moves with it. */
    function changeChart(n: ChartNode, patch: Partial<Pick<ChartNode, 'timeframe' | 'preset'>>): void {
        store.update(() => {
            if ('preset' in patch && patch.preset === undefined) delete n.preset;
            else Object.assign(n, patch);
            // Another preset brings its own look.
            if ('preset' in patch) delete n.look;
        });
        for (const link of linksOfChart(c(), n.id)) {
            const live = runFor(link);
            const run = live && runOf(c(), link);
            if (run) runner?.start({ ...run, since: live.strategy.since });
        }
    }

    // ── Add things ──────────────────────────────────────────────────────────────────────────
    /** Where a new node lands: the middle of what the canvas shows. */
    const centre = (): { x: number; y: number } => {
        const r = stage.getBoundingClientRect();
        const v = c().view;
        return { x: Math.round((r.width / 2 - v.x) / v.zoom - CHART_W / 2), y: Math.round((r.height / 2 - v.y) / v.zoom - 100) };
    };
    /** Every node's box, to place a new one clear of them. */
    const boxes = () => [
        // A hidden panel measures 0: the node's own size stands in.
        ...c().charts.map((n) => ({ x: n.x, y: n.y, w: chartW(n), h: nodeEls.get(n.id)?.el.offsetHeight || plotH(n) + 50 })),
        ...c().strategies.map((x) => ({ x: x.x, y: x.y, w: cardW(x), h: cardEls.get(x.id)?.offsetHeight || (x.h ?? STRATEGY_H) })),
    ];

    /**
     * The toolbar's floating box under `trigger`; a second press of it closes it. Not a kit
     * popover: the page shows one of those at a time, so a select's list would close it.
     */
    let float: { trigger: HTMLElement; el: HTMLElement; close(): void } | null = null;
    function openFloat(trigger: HTMLElement, width: number, build: (box: HTMLElement, close: () => void) => void): void {
        const again = float?.trigger === trigger;
        float?.close();
        if (again) return;
        const box = el('div', 'zsc-pop zsc-float');
        box.style.width = `${width}px`;
        const rr = root.getBoundingClientRect();
        const tr = trigger.getBoundingClientRect();
        box.style.left = `${Math.max(4, Math.min(tr.left - rr.left, rr.width - width - 4))}px`;
        box.style.top = `${tr.bottom - rr.top + 4}px`;
        const outside = (e: PointerEvent) => {
            const t = e.target as Node;
            if (!box.contains(t) && !trigger.contains(t)) close();
        };
        const key = (e: KeyboardEvent) => {
            if (e.key === 'Escape') close();
        };
        const close = () => {
            if (float?.el !== box) return;
            float = null;
            document.removeEventListener('pointerdown', outside, true);
            document.removeEventListener('keydown', key, true);
            trigger.setAttribute('aria-expanded', 'false');
            disposeWithin(box);
            box.remove();
        };
        float = { trigger, el: box, close };
        trigger.setAttribute('aria-expanded', 'true');
        root.append(box);
        build(box, close);
        // Deferred, so the press that opened it does not count as one outside it.
        setTimeout(() => {
            if (float?.el !== box) return;
            document.addEventListener('pointerdown', outside, true);
            document.addEventListener('keydown', key, true);
        }, 0);
    }
    function pickSymbol(trigger: HTMLElement): void {
        let tf = '60';
        openFloat(trigger, 300, (box, close) => {
            const search = el('input', { type: 'search', placeholder: 'Search symbols…', ariaLabel: 'Search symbols' });
            const tfSelect = createSelect({
                options: TIMEFRAMES.map((t) => ({ value: t, label: tfText(t) })),
                value: tf,
                size: 'sm',
                list: { host: box },
                onValueChange: (v) => (tf = v),
            });
            const list = el('div', 'zsc-pop-list');
            const add = (ticker: string) => {
                store.update((cv) => addChart(cv, ticker.includes(':') ? ticker : `mt5:${ticker}`, tf, clearSpot(boxes(), centre(), CHART_W, PLOT_H + 50)));
                close();
            };
            const draw = () => {
                const q = search.value.trim().toLowerCase();
                const all = ctx.chart.data.symbols();
                const shown = (q ? all.filter((s) => s.ticker.toLowerCase().includes(q) || (s.description ?? '').toLowerCase().includes(q)) : all).slice(0, 60);
                list.replaceChildren(
                    ...shown.map((s) => {
                        const row = el(
                            'button',
                            { type: 'button', className: 'zsc-pop-item' },
                            el('b', { textContent: bare(s.ticker) }),
                            el('small', { textContent: s.description ?? '' }),
                        );
                        row.addEventListener('click', () => add(s.ticker));
                        return row;
                    }),
                );
                if (!shown.length)
                    list.append(el('div', { className: 'zsc-note', textContent: q ? 'Press Enter to add it as typed.' : 'No symbols loaded yet.' }));
            };
            search.addEventListener('input', draw);
            search.addEventListener('keydown', (e) => {
                if (e.key === 'Enter' && search.value.trim()) add(search.value.trim());
            });
            box.append(styled('div', 'display:flex;gap:6px;align-items:center', search, tfSelect.el), list);
            draw();
            queueMicrotask(() => search.focus());
        });
    }

    function pickStrategy(e: MouseEvent): void {
        const scripts = scriptStore.list().filter((s) => isStrategy(s.source));
        const on = new Set(c().strategies.map((s) => s.id));
        const items: MenuItemDescriptor[] = scripts.length
            ? scripts.map((s) => ({ id: s.id, label: s.name || 'Untitled script', checked: on.has(s.id), disabled: on.has(s.id) }))
            : [{ id: 'none', label: 'No strategies yet: write one in the Script tab', disabled: true }];
        const r = (e.currentTarget as HTMLElement | null)?.getBoundingClientRect();
        openMenu(r ? r.left : e.clientX, r ? r.bottom + 4 : e.clientY, items, (id) =>
            store.update((cv) => addStrategy(cv, id, clearSpot(boxes(), { x: centre().x + CHART_W + 80, y: centre().y }, STRATEGY_W, STRATEGY_H))),
        );
    }

    // ── Sizing fields, shared and per link ─────────────────────────────────────────────────
    /** `listHost`: where the size select's list opens, inside a popover so picking keeps it open. */
    function sizingFields(value: LiveSizing, set: (next: LiveSizing) => void, listHost: HTMLElement = ctx.host): HTMLElement {
        const box = styled('div', 'display:flex;flex-direction:column;gap:8px');
        const draw = () => {
            disposeWithin(box);
            const fromScript = createSwitch({
                defaultChecked: value.fromScript,
                label: 'Order size from the script',
                onCheckedChange: (on) => change({ fromScript: on }),
            });
            const rows: HTMLElement[] = [el('div', 'zsc-sw-row', el('span', { textContent: 'Order size from the script' }), fromScript.el)];
            if (!value.fromScript) {
                const size = createNumberInput({
                    value: value.size,
                    min: 0,
                    step: value.sizing === 'lots' ? 0.01 : 0.1,
                    steppers: false,
                    fill: true,
                    onChange: (v) => change({ size: v }),
                });
                const kind = createSelect({
                    options: SIZINGS,
                    value: value.sizing,
                    size: 'sm',
                    fill: true,
                    list: { host: listHost },
                    onValueChange: (v) => change({ sizing: v as Sizing }),
                });
                rows.push(
                    el('label', 'zb-sv-row', el('span', { textContent: 'Order size' }), size.el),
                    el('label', 'zb-sv-row', el('span', { textContent: 'Size in' }), kind.el),
                );
            }
            const pyr = createNumberInput({
                value: value.pyramiding,
                min: 1,
                max: 50,
                step: 1,
                integer: true,
                steppers: false,
                fill: true,
                onChange: (v) => change({ pyramiding: Math.max(1, Math.min(50, Math.round(v))) }),
            });
            rows.push(el('label', 'zb-sv-row', el('span', { textContent: 'Pyramiding' }), pyr.el));
            box.replaceChildren(...rows);
        };
        const change = (patch: Partial<LiveSizing>) => {
            const redraw = 'fromScript' in patch || 'sizing' in patch;
            value = { ...value, ...patch };
            set(value);
            if (redraw) draw();
        };
        draw();
        return box;
    }

    function editShared(trigger: HTMLElement): void {
        openFloat(trigger, 300, (box) =>
            box.append(
                el('div', 'zsc-h', el('span', { textContent: 'Shared settings' })),
                sizingFields(
                    { ...c().shared },
                    (next) => {
                        store.update((cv) => (cv.shared = next));
                        for (const link of c().links) if (!link.sizing && runFor(link)) runner?.update(link.id, { sizing: next });
                    },
                    box,
                ),
            ),
        );
    }

    // ── The link dialog: first link, and the gear ──────────────────────────────────────────
    function openLinkDialog(strategyId: string, chartId: string, link?: Link): void {
        const script = scriptStore.get(strategyId);
        const chart = c().charts.find((n) => n.id === chartId);
        if (!chart) return;
        if (!script) {
            ctx.toast('The strategy script was deleted: there are no inputs to edit.', 'error');
            return;
        }
        let values: Values = { ...(link?.inputs ?? {}) };
        let sizing: LiveSizing | null = link ? link.sizing : null;
        let live = false;
        const form = el('div', 'zsc-form');
        const fields = styled('div', 'display:flex;flex-direction:column;gap:6px');
        let schema: InputSchema[] = [];
        const drawFields = () => {
            disposeWithin(fields);
            const rows = valueFields(ctx.host, schema, values, (k, v) => (values[k] = v));
            fields.replaceChildren(
                ...(rows.length
                    ? rows
                    : [
                          el('div', {
                              className: 'zsc-note',
                              textContent: schema.length ? 'This strategy has no inputs this form edits.' : 'Reading the inputs…',
                          }),
                      ]),
            );
        };
        drawFields();
        schemaOf(script.source)
            .then((s) => {
                schema = s;
                drawFields();
                if (!s.length) fields.replaceChildren(el('div', { className: 'zsc-note', textContent: 'This strategy has no inputs.' }));
            })
            .catch((err: unknown) =>
                fields.replaceChildren(el('div', { className: 'zsc-err', textContent: err instanceof Error ? err.message : String(err) })),
            );

        const others = c().links.filter((l) => l.strategyId === strategyId && l !== link);
        const presets = listPresets(strategyId);
        const sources = [
            { value: 'defaults', label: 'Script defaults' },
            ...presets.map((p) => ({ value: `p:${p.id}`, label: `Preset: ${p.name}` })),
            ...others.map((l) => {
                const n = c().charts.find((x) => x.id === l.chartId);
                return { value: `l:${l.id}`, label: `Copy from ${n ? `${bare(n.symbol)} ${tfText(n.timeframe)}` : 'another chart'}` };
            }),
        ];
        const startFrom = createSelect({
            options: sources,
            value: 'defaults',
            size: 'sm',
            list: { host: ctx.host },
            onValueChange: (v) => {
                values = v.startsWith('p:')
                    ? { ...(presets.find((p) => `p:${p.id}` === v)?.inputs ?? {}) }
                    : v.startsWith('l:')
                      ? { ...(others.find((l) => `l:${l.id}` === v)?.inputs ?? {}) }
                      : {};
                drawFields();
            },
        });
        form.append(
            el('div', 'zsc-h', el('span', { textContent: 'Inputs' }), styled('span', 'display:flex;align-items:center;gap:6px', 'Start from', startFrom.el)),
            fields,
        );

        const sizeBox = el('div', {});
        const drawSize = () => {
            disposeWithin(sizeBox);
            const shared = c().shared;
            sizeBox.replaceChildren(
                sizing
                    ? sizingFields(sizing, (next) => (sizing = next))
                    : el('div', {
                          className: 'zsc-note',
                          textContent: shared.fromScript
                              ? `Shared: the script's own size, pyramiding ${shared.pyramiding}.`
                              : `Shared: ${shared.size} ${SIZINGS.find((s) => s.value === shared.sizing)?.label ?? ''}, pyramiding ${shared.pyramiding}.`,
                      }),
            );
        };
        const sizeToggle = createToggleGroup({
            items: [
                { value: 'shared', label: 'Shared' },
                { value: 'custom', label: 'Custom' },
            ],
            defaultValue: sizing ? 'custom' : 'shared',
            size: 'sm',
            label: 'Order size source',
            onValueChange: (v) => {
                sizing = v === 'custom' ? (sizing ?? { ...c().shared }) : null;
                drawSize();
            },
        });
        drawSize();
        form.append(el('div', 'zsc-h', el('span', { textContent: 'Order size & pyramiding' }), sizeToggle.el), sizeBox);

        if (!link) {
            const account = feed.snapshot?.account;
            const startToggle = createToggleGroup({
                items: [
                    { value: 'paused', label: 'Paused' },
                    { value: 'live', label: 'Live' },
                ],
                defaultValue: 'paused',
                size: 'sm',
                label: 'How to start',
                onValueChange: (v) => {
                    live = v === 'live';
                    startNote.textContent = live
                        ? `Real orders${account ? ` on account ${account.login}` : ''} from the next bar close${runner?.connected ? '' : ', once ZentraAlgo connects'}.`
                        : 'Shows its signals on the chart and sends no orders.';
                },
            });
            const startNote = el('div', { className: 'zsc-note', textContent: 'Shows its signals on the chart and sends no orders.' });
            if (!runner) startToggle.el.hidden = true;
            form.append(el('div', 'zsc-h', el('span', { textContent: 'Start' }), startToggle.el), startNote);
        }

        let dialog: Dialog | null = null;
        const confirm = () => {
            if (link) {
                store.update(() => {
                    link.inputs = values;
                    link.sizing = sizing;
                });
                if (runFor(link)) runner?.update(link.id, { inputs: values, sizing: effectiveSizing(c(), link) });
            } else {
                if (!canLink(c(), strategyId, chartId)) return dialog?.hide();
                const next: Link = {
                    id: newId('l'),
                    strategyId,
                    chartId,
                    magic: freeMagic(
                        c(),
                        runner?.list().map((r) => r.strategy.magic),
                    ),
                    inputs: values,
                    sizing,
                };
                store.update((cv) => cv.links.push(next));
                const run = live && runOf(c(), next);
                if (run) runner?.start(run);
            }
            dialog?.hide();
        };
        dialog = new Dialog({
            host: ctx.host,
            title: `${script.name} on ${bare(chart.symbol)} ${tfText(chart.timeframe)}`,
            modal: false,
            content: (box) => box.append(form),
            footer: (foot) => {
                foot.style.cssText = 'display:flex;justify-content:flex-end;gap:8px;';
                foot.append(
                    createButton({ text: 'Cancel', variant: 'ghost', onClick: () => dialog?.hide() }).el,
                    createButton({ text: link ? 'Apply' : 'Link', onClick: confirm }).el,
                );
            },
            onOpenChange: (open) => {
                if (!open) queueMicrotask(() => dialog?.destroy());
            },
        });
        dialog.show();
    }

    // ── Charts: built only while the canvas shows ──────────────────────────────────────────
    let visible = false;
    /** The code a link's chart draws: the live run's, else the saved script's. */
    const sourceOf = (link: Link): string => runFor(link)?.strategy.source ?? scriptStore.get(link.strategyId)?.source ?? '';
    const sigOf = (n: ChartNode): string => {
        const links = linksOfChart(c(), n.id).map((l) => [l.strategyId, sourceOf(l), l.inputs]);
        return JSON.stringify([n.symbol, n.timeframe, n.preset ?? '', links]);
    };
    function buildChart(n: ChartNode, e: ChartEl): void {
        e.ws?.destroy();
        e.ws = undefined;
        e.plot.replaceChildren();
        const host = el('div');
        host.dataset.chartOnly = '';
        e.plot.append(host);
        const ws = new VelaWorkspace(host, {
            ...desktopChartOptions(opts.mt5),
            layout: false,
            symbol: n.symbol,
            timeframe: n.timeframe,
            // A line reads at node size where candles turn to noise.
            priceStyle: 'line',
            // A preview, not a tab: none of the app's side panels mount inside it.
            sidePanels: false,
            // Price and signals only: no drawing tools, whatever a preset or the chart's width brings.
            drawings: false,
            // The full settings dialog, not the phone sheet a narrow chart would get.
            layoutMode: 'desktop',
            live: true,
            autofocus: false,
            bottombar: false,
            topbar: { left: [], right: [] },
        });
        const preset = n.preset ? opts.presets().find((p) => p.name === n.preset) : undefined;
        if (preset) {
            const next = onTabContent(ws, preset.state) as { charts?: { timeframe?: string; symbol?: string; priceStyle?: string }[] };
            for (const chart of next.charts ?? []) Object.assign(chart, { timeframe: n.timeframe, priceStyle: 'line' });
            ws.applyState(next as never);
        }
        const chart = ws.context().chart;
        // The settings dialog opens over the canvas, not inside the small chart.
        chart.renderer.set('dialogHost', root);
        if (n.look) chart.renderer.applyConfig(n.look);
        chart.renderer.onConfigChanged(() => {
            const node = c().charts.find((x) => x.id === n.id);
            if (!node) return;
            node.look = chart.renderer.getConfig() as Record<string, unknown>;
            saveSoon();
        });
        for (const link of linksOfChart(c(), n.id)) {
            const source = sourceOf(link);
            if (source)
                ws.context().addIndicator({
                    id: scriptIndicatorId(link.strategyId),
                    name: scriptName(link.strategyId),
                    script: source,
                    language: SCRIPT_LANGUAGE,
                    inputs: link.inputs,
                });
        }
        e.ws = ws;
        e.sig = sigOf(n);
    }
    function syncCharts(): void {
        for (const n of c().charts) {
            const e = chartEl(n);
            if (!visible) {
                if (e.ws) {
                    e.ws.destroy();
                    e.ws = undefined;
                    e.sig = undefined;
                    e.plot.replaceChildren(el('div', { className: 'zsc-wait', textContent: `${bare(n.symbol)} ${tfText(n.timeframe)}` }));
                }
                continue;
            }
            if (e.sig !== sigOf(n)) buildChart(n, e);
        }
    }
    // A hidden panel draws nothing: its charts go, and come back when it shows again.
    const seen = new IntersectionObserver((entries) => {
        const next = entries.some((x) => x.isIntersecting);
        if (next === visible) return;
        visible = next;
        syncCharts();
        // The nodes have their real sizes only now: route the wires around them again.
        if (visible) drawWires();
    });
    seen.observe(stage);

    // ── Render ──────────────────────────────────────────────────────────────────────────────
    function render(): void {
        const cv = c();
        for (const [id, e] of nodeEls) {
            if (cv.charts.some((n) => n.id === id)) continue;
            e.ws?.destroy();
            e.el.remove();
            nodeEls.delete(id);
        }
        for (const [id, box] of cardEls) {
            if (cv.strategies.some((s) => s.id === id)) continue;
            disposeWithin(box);
            box.remove();
            cardEls.delete(id);
        }
        for (const n of cv.charts) renderChart(n);
        for (const s of cv.strategies) renderCard(s);
        drawWires();
        syncCharts();
        empty.hidden = cv.charts.length + cv.strategies.length > 0;
        renderStatus();
        renderOrders();
    }
    function renderStatus(): void {
        const states = c().links.map(stateOf);
        const n = (s: LinkState) => states.filter((x) => x === s).length;
        dot.dataset.on = String(!!runner?.connected);
        conn.textContent = !runner ? 'Live trading runs in the main window' : runner.connected ? 'ZentraAlgo connected' : 'ZentraAlgo not connected';
        const account = feed.snapshot?.account;
        counts.textContent = [
            account ? `${account.mode === 'real' ? 'Real' : 'Demo'} ${account.login}` : '',
            `${n('live')} live · ${n('paused')} paused${n('stopped') ? ` · ${n('stopped')} stopped` : ''}`,
        ]
            .filter(Boolean)
            .join(' · ');
        pauseAll.setDisabled(!n('live'));
    }
    function renderFeeds(): void {
        for (const n of c().charts) {
            const links = linksOfChart(c(), n.id);
            const e = nodeEls.get(n.id);
            if (links.length && e) e.foot.replaceChildren(...links.map(footOf));
        }
        renderStatus();
        renderOrders();
    }

    /** The open-orders panel: each link's positions and pending orders, by its magic number. */
    function renderOrders(): void {
        if (orders.hidden) return;
        const snap = feed.snapshot;
        let count = 0;
        let pnl = 0;
        const groups: HTMLElement[] = [];
        for (const link of c().links) {
            const positions = (snap?.positions ?? []).filter((p) => p.magic === link.magic);
            const pending = (snap?.orders ?? []).filter((o) => o.magic === link.magic);
            if (!positions.length && !pending.length) continue;
            const n = c().charts.find((x) => x.id === link.chartId);
            const state = stateOf(link);
            const badge = el('span', { className: 'zsc-badge', textContent: state === 'live' ? 'Live' : state === 'stopped' ? 'Stopped' : 'Paused' });
            badge.dataset.state = state;
            const rows: HTMLElement[] = [];
            for (const p of positions) {
                count++;
                const profit = p.profit + p.swap;
                pnl += profit;
                const side = el('b', { className: 'zsc-ord-side', textContent: p.side === 'buy' ? 'Long' : 'Short' });
                side.dataset.side = p.side;
                const stops = [p.sl ? `SL ${p.sl.toFixed(p.digits)}` : '', p.tp ? `TP ${p.tp.toFixed(p.digits)}` : ''].filter(Boolean).join(' · ');
                rows.push(
                    el(
                        'div',
                        'zsc-ord',
                        side,
                        el('span', { textContent: `${+p.volume.toFixed(2)} ${bare(p.symbol)} @ ${p.price.toFixed(p.digits)}` }),
                        el('b', { className: profit >= 0 ? 'zsc-up' : 'zsc-down', textContent: money(profit) }),
                        el('span', { className: 'zsc-k', textContent: [`#${p.ticket} · since ${dateOf(p.time)}`, stops].filter(Boolean).join(' · ') }),
                    ),
                );
            }
            for (const o of pending) {
                count++;
                const buy = o.type.startsWith('buy');
                const side = el('b', { className: 'zsc-ord-side', textContent: o.type.replace(/_/g, ' ') });
                side.dataset.side = buy ? 'buy' : 'sell';
                rows.push(
                    el(
                        'div',
                        'zsc-ord',
                        side,
                        el('span', { textContent: `${+o.volume.toFixed(2)} ${bare(o.symbol)} @ ${o.price.toFixed(o.digits)}` }),
                        el('span', { className: 'zsc-k', textContent: 'Pending' }),
                        el('span', { className: 'zsc-k', textContent: `#${o.ticket}` }),
                    ),
                );
            }
            const group = el(
                'div',
                'zsc-og',
                el(
                    'div',
                    'zsc-og-head',
                    el('span', 'zsc-swatch'),
                    el('b', { className: 'zsc-title', textContent: scriptName(link.strategyId) }),
                    el('small', { textContent: n ? `${bare(n.symbol)} ${tfText(n.timeframe)}` : '' }),
                    badge,
                ),
                ...rows,
            );
            group.style.setProperty('--zsc-color', colorOf(link.strategyId));
            groups.push(group);
        }
        const head = el(
            'div',
            'zsc-orders-head',
            el('b', { textContent: 'Open orders' }),
            el('span', {}, `${count} open`, ...(count ? [' · ', el('b', { className: pnl >= 0 ? 'zsc-up' : 'zsc-down', textContent: money(pnl) })] : [])),
        );
        orders.replaceChildren(
            head,
            ...(groups.length ? groups : [el('div', { className: 'zsc-note', textContent: 'No strategy has a position or a pending order open.' })]),
        );
    }

    applyView();
    render();
    const offs = [store.on(render), scriptStore.on(render), ...(runner ? [runner.on(render)] : []), feed.on(renderFeeds)];
    let opened = false;
    return {
        onOpen() {
            // The canvas needs room: it opens maximized the first time.
            if (!opened) header.setMaximized(true);
            opened = true;
            if (!c().view.x && !c().view.y && c().view.zoom === 1) requestAnimationFrame(() => fit());
        },
        destroy() {
            for (const off of offs) off();
            seen.disconnect();
            clearTimeout(saveTimer);
            for (const e of nodeEls.values()) e.ws?.destroy();
            float?.close();
            menu.destroy();
            disposeWithin(root);
        },
    };
}
