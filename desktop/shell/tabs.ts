import type { Vela } from '../../src/Vela';
import type { VelaWorkspace, WorkspaceStorage } from '../../src/workspace';
import { tickerIconEl } from '../../src/widget/symbol-icon';
import { timeframeLabel } from '../../src/widget/timeframe';
import { DESKTOP_THEME, FRAME, FRAME_PAINT, SANS, SHADE_ATTR } from './theme';
import { chartSymbol } from '../trading/trade-feed';
import { injectStyles } from '../../src/ui';
import { formatPrice } from '../lib/format';
import { attrs, el } from '../lib/dom';
import { tauri } from '../lib/tauri';

// The window's own title bar: one tab per workspace, each with its own layout, charts, drawings
// and saved preset, the active chart's last price on every tab, and the window buttons. A tab in
// the background keeps its data live but does not paint, so switching to it is instant without
// costing CPU while hidden. Drag a tab to reorder; Ctrl+W closes the one in front.

/** The market a new tab opens on: the one the tab it was opened from shows. */
export interface TabSeed {
    symbol: string;
    timeframe: string;
}

/** A symbol's last price, the previous session's close it changed from, and its decimals. */
export interface TabQuote {
    last: number;
    prev: number | null;
    digits: number;
}

export interface TabsOptions {
    titlebar: HTMLElement;
    /** Holds every tab's workspace, stacked; only the active one shows. */
    stage: HTMLElement;
    /** The first tab's preset key. The tab list and the other tabs' presets are named after it. */
    key: string;
    load(key: string): Promise<WorkspaceStorage>;
    remove(key: string): Promise<void>;
    /** Build a tab's workspace in `host`; `focus` when it opens in front. */
    build(host: HTMLElement, storage: WorkspaceStorage, key: string, seed: TabSeed | null, focus: boolean): VelaWorkspace;
    quote(ticker: string): Promise<TabQuote | null>;
}

export interface Tabs {
    active(): VelaWorkspace;
    all(): VelaWorkspace[];
    /** The workspace an element of the page belongs to. */
    owner(el: Element): VelaWorkspace | undefined;
    /** Opens a tab on the market of the one in front, and brings it to front. */
    add(): void;
    /** Closes the tab in front; the last tab stays. */
    close(): void;
    /** Brings the next tab (`step` 1) or the previous one (-1) to front, wrapping around. */
    cycle(step: 1 | -1): void;
    /** Every tab in tab-strip order, with its id. */
    entries(): Array<{ id: string; workspace: VelaWorkspace }>;
    /** Brings the tab with this id to front; false when there is none. */
    select(id: string): boolean;
}

interface Tab {
    id: string;
    key: string;
    host: HTMLElement;
    el: HTMLElement;
    workspace: VelaWorkspace;
    unbind(): void;
}

/** The first tab: its preset is the one Zentra saved before it had tabs. */
const MAIN = 'main';

const ICONS = {
    add: '<svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><path d="M5 1v8M1 5h8"/></svg>',
    close: '<svg viewBox="0 0 10 10" width="8" height="8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7"/></svg>',
    charts: '<svg viewBox="0 0 10 10" width="9" height="9" fill="none" stroke="currentColor" aria-hidden="true"><rect x=".5" y=".5" width="9" height="9" rx="1.5"/><path d="M5 .5v9M.5 5h9"/></svg>',
    minimize: '<svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor"><path d="M0 5.5h10"/></svg>',
    maximize: '<svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor"><rect x=".5" y=".5" width="9" height="9" rx="1"/></svg>',
    restore: '<svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor"><rect x=".5" y="2.5" width="7" height="7" rx="1"/><path d="M2.5 2.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1"/></svg>',
    quit: '<svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor"><path d="M.5.5l9 9M9.5.5l-9 9"/></svg>',
};

const STYLE = `
.vd-titlebar { flex:none; display:flex; align-items:center; height:38px; padding-left:8px; background:${FRAME_PAINT} ${FRAME}; color:#a6a8b2; font:12px/1 ${SANS}; user-select:none; -webkit-font-smoothing:antialiased; }
.vd-tabs { display:flex; align-items:center; gap:4px; min-width:0; height:100%; overflow-x:auto; scrollbar-width:none; }
.vd-tab { --tab-bg:transparent; position:relative; flex:0 1 auto; display:flex; align-items:center; gap:7px; min-width:64px; max-width:260px; height:28px; padding:0 9px; overflow:hidden; border-radius:10px; background:var(--tab-bg); cursor:default; transition:background-color .12s, color .12s; }
.vd-tab:hover { --tab-bg:rgba(255,255,255,.06); color:#e6e7ec; }
.vd-tab[aria-selected='true'] { --tab-bg:rgba(255,255,255,.12); color:#fff; }
.vd-tab[data-dragging] { cursor:grabbing; box-shadow:0 0 0 1px rgba(255,255,255,.25); z-index:1; }
.vd-tab:focus-visible, .vd-titlebar button:focus-visible { outline:2px solid rgba(255,255,255,.5); outline-offset:-2px; }
.vd-tab-icon { flex:none; display:inline-flex; align-items:center; justify-content:center; width:16px; height:16px; border-radius:50%; overflow:hidden; color:#fff; font-size:7px; font-weight:700; }
/* A narrow tab gives up the change first, then the price; the symbol goes last. */
.vd-tab-sym { flex:0 0 auto; max-width:110px; font-weight:700; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
/* The interval and chart count are quieter than the symbol by weight, and never shrink. */
.vd-tab-tf, .vd-tab-n { flex:none; white-space:nowrap; font-weight:500; }
.vd-tab-n:where(:not([hidden])) { display:inline-flex; align-items:center; gap:3px; font-variant-numeric:tabular-nums; }
.vd-tab-px, .vd-tab-chg { min-width:0; overflow:hidden; white-space:nowrap; font-variant-numeric:tabular-nums; }
.vd-tab-px { flex:0 1 auto; }
.vd-tab-chg { flex:0 1000 auto; }
.vd-tab-px { font-weight:600; }
.vd-tab[data-dir='up'] .vd-tab-px::before { content:'▲'; margin-right:4px; font-size:8px; color:var(--vd-up, ${DESKTOP_THEME.upColor}); }
.vd-tab[data-dir='down'] .vd-tab-px::before { content:'▼'; margin-right:4px; font-size:8px; color:var(--vd-down, ${DESKTOP_THEME.downColor}); }
.vd-tab[data-dir='up'] .vd-tab-chg { color:var(--vd-up, ${DESKTOP_THEME.upColor}); }
.vd-tab[data-dir='down'] .vd-tab-chg { color:var(--vd-down, ${DESKTOP_THEME.downColor}); }
.vd-titlebar button { all:unset; box-sizing:border-box; display:inline-flex; align-items:center; justify-content:center; color:inherit; }
/* Over the tab's end, only while the pointer is on that tab: it takes no room from the text, so
   narrow tabs never push it onto a neighbour. Painted in the tab's own color to cover the text. */
.vd-titlebar .vd-tab-x { position:absolute; right:4px; top:50%; width:20px; height:20px; margin-top:-10px; border-radius:6px; visibility:hidden; color:#c4c6ce; background:linear-gradient(var(--tab-bg), var(--tab-bg)), ${FRAME}; box-shadow:-6px 0 6px -2px ${FRAME}; }
.vd-tab:hover:not([data-dragging]) .vd-tab-x { visibility:visible; }
.vd-titlebar .vd-tab-x:hover { color:#fff; background:linear-gradient(rgba(255,255,255,.18), rgba(255,255,255,.18)), ${FRAME}; }
.vd-tabs[data-single] .vd-tab-x { display:none; }
.vd-tab-add { flex:none; width:28px; height:28px; border-radius:10px; color:#8a8c96; }
.vd-tab-add:hover { background:rgba(255,255,255,.08); color:#fff; }
.vd-drag { flex:1 1 auto; align-self:stretch; min-width:24px; }
.vd-win { display:flex; align-self:stretch; }
.vd-win button { width:46px; color:#c4c6ce; }
.vd-win button:hover { background:rgba(255,255,255,.08); color:#fff; }
.vd-win .vd-win-close:hover { background:#e81123; color:#fff; }
/* A light theme's frame: the same bar in dark ink. */
:root[${SHADE_ATTR}='light'] .vd-titlebar { color:#5d6672; }
:root[${SHADE_ATTR}='light'] .vd-tab:hover { --tab-bg:rgba(0,0,0,.05); color:#1d232b; }
:root[${SHADE_ATTR}='light'] .vd-tab[aria-selected='true'] { --tab-bg:rgba(0,0,0,.08); color:#0d141b; }
:root[${SHADE_ATTR}='light'] .vd-tab:focus-visible, :root[${SHADE_ATTR}='light'] .vd-titlebar button:focus-visible { outline-color:rgba(0,0,0,.4); }
:root[${SHADE_ATTR}='light'] .vd-titlebar .vd-tab-x { color:#5d6672; }
:root[${SHADE_ATTR}='light'] .vd-titlebar .vd-tab-x:hover { color:#0d141b; background:linear-gradient(rgba(0,0,0,.1), rgba(0,0,0,.1)), ${FRAME}; }
:root[${SHADE_ATTR}='light'] .vd-tab-add, :root[${SHADE_ATTR}='light'] .vd-win button { color:#5d6672; }
:root[${SHADE_ATTR}='light'] .vd-tab-add:hover, :root[${SHADE_ATTR}='light'] .vd-win button:not(.vd-win-close):hover { background:rgba(0,0,0,.06); color:#0d141b; }
/* A tinted frame: white ink, and the price moves in lighter tints that read on its mid tone. */
:root[${SHADE_ATTR}='tint'] .vd-titlebar, :root[${SHADE_ATTR}='tint'] .vd-tab-add, :root[${SHADE_ATTR}='tint'] .vd-win button, :root[${SHADE_ATTR}='tint'] .vd-titlebar .vd-tab-x { color:rgba(255,255,255,.82); }
:root[${SHADE_ATTR}='tint'] .vd-tab[data-dir='up'] .vd-tab-chg, :root[${SHADE_ATTR}='tint'] .vd-tab[data-dir='up'] .vd-tab-px::before { color:#c4f1e2; }
:root[${SHADE_ATTR}='tint'] .vd-tab[data-dir='down'] .vd-tab-chg, :root[${SHADE_ATTR}='tint'] .vd-tab[data-dir='down'] .vd-tab-px::before { color:#ffd0da; }
.vd-stage-host { position:absolute; inset:0; }
.vd-stage-host:not([data-active]) { visibility:hidden; }
`;

function readList(raw: string | null): { active: string; ids: string[] } {
    try {
        const parsed = JSON.parse(raw ?? '') as { active?: unknown; tabs?: unknown };
        const ids = Array.isArray(parsed.tabs) ? [...new Set(parsed.tabs.filter((id): id is string => typeof id === 'string' && /^[a-z0-9]+$/.test(id)))] : [];
        if (ids.length) return { active: typeof parsed.active === 'string' && ids.includes(parsed.active) ? parsed.active : ids[0]!, ids };
    } catch {
        // no list saved yet, or an unreadable one: start from the first tab
    }
    return { active: MAIN, ids: [MAIN] };
}

export async function installTabs(opts: TabsOptions): Promise<Tabs> {
    injectStyles('vd-tabs-style', STYLE);
    const keyOf = (id: string): string => (id === MAIN ? opts.key : `${opts.key}-tab-${id}`);
    const listKey = `${opts.key}-tabs`;
    const listStorage = await opts.load(listKey);
    const saved = readList(await listStorage.get(listKey));

    const bar = opts.titlebar;
    bar.className = 'vd-titlebar';
    bar.setAttribute('data-tauri-drag-region', '');
    const strip = attrs(el('div', 'vd-tabs'), { role: 'tablist', 'data-tauri-drag-region': '' });
    strip.addEventListener(
        'wheel',
        (e) => {
            if (strip.scrollWidth <= strip.clientWidth) return;
            const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
            if (!delta) return;
            e.preventDefault();
            strip.scrollLeft += e.deltaMode === WheelEvent.DOM_DELTA_LINE ? delta * 16 : delta;
        },
        { passive: false },
    );
    const add = attrs(el('button', 'vd-tab-add'), { type: 'button', title: 'New tab', 'aria-label': 'New tab' });
    add.innerHTML = ICONS.add;
    strip.append(add);
    bar.replaceChildren(strip, attrs(el('div', 'vd-drag'), { 'data-tauri-drag-region': '' }));

    // The app window, when Zentra runs in its shell (absent in a plain browser).
    const win = tauri()?.window?.getCurrentWindow();
    if (win) {
        const controls = el('div', 'vd-win');
        const button = (cls: string, label: string, icon: string, run: () => Promise<void>): HTMLButtonElement => {
            const b = attrs(el('button', cls), { type: 'button', title: label, 'aria-label': label });
            b.innerHTML = icon;
            b.addEventListener('click', () => void run());
            controls.append(b);
            return b;
        };
        button('vd-win-min', 'Minimize', ICONS.minimize, () => win.minimize());
        const max = button('vd-win-max', 'Maximize', ICONS.maximize, () => win.toggleMaximize());
        button('vd-win-close', 'Close', ICONS.quit, () => win.close());
        const sync = async (): Promise<void> => {
            const on = await win.isMaximized();
            max.innerHTML = on ? ICONS.restore : ICONS.maximize;
            max.title = on ? 'Restore' : 'Maximize';
            max.setAttribute('aria-label', max.title);
        };
        void sync();
        void win.onResized(() => void sync());
        bar.append(controls);
    }

    const tabs: Tab[] = [];
    let current: Tab | null = null;

    const saveList = (): void => {
        if (current) void listStorage.set(listKey, JSON.stringify({ active: current.id, tabs: tabs.map((t) => t.id) }));
    };

    /** Follow the tab's active chart: its symbol, last price and change since the previous close. */
    const bindQuote = (tab: Tab, parts: { icon: HTMLElement; sym: HTMLElement; tf: HTMLElement; n: HTMLElement; px: HTMLElement; chg: HTMLElement }): (() => void) => {
        let offs: Array<() => void> = [];
        let ticker = '';
        let quote: TabQuote | null = null;
        const paint = (): void => {
            const change = quote?.prev ? ((quote.last - quote.prev) / quote.prev) * 100 : null;
            tab.el.dataset.dir = change == null ? '' : change < 0 ? 'down' : 'up';
            parts.px.textContent = quote ? formatPrice(quote.last, quote.digits) : '';
            parts.chg.textContent = change == null ? '' : `${change > 0 ? '+' : ''}${change.toFixed(2)}%`;
        };
        // The interval and, past one chart, the chart count tell apart tabs on the same symbol.
        const describe = (): void => {
            const tf = timeframeLabel(tab.workspace.chart.market.timeframe ?? '');
            const charts = tab.workspace.cells().length;
            parts.tf.textContent = tf;
            parts.n.hidden = charts < 2;
            parts.n.lastChild!.textContent = String(charts);
            tab.el.title = [ticker, tf, charts > 1 ? `${charts} charts` : ''].filter(Boolean).join(' · ');
        };
        let icon: string | undefined;
        // The provider tells broker-specific names apart by the symbol list, which may arrive
        // after the first load: each load reads the icon again and redraws only when it changed.
        const showIcon = (chart: Vela, redraw: boolean): void => {
            const url = chart.data.symbolIcon(ticker);
            if (!redraw && url === icon) return;
            icon = url;
            parts.icon.replaceWith((parts.icon = tickerIconEl(document, ticker, ticker, 'vd-tab-icon', url)));
        };
        const follow = (chart: Vela): void => {
            const next = chartSymbol(chart);
            if (next === ticker) showIcon(chart, false);
            else {
                ticker = next;
                quote = null;
                parts.sym.textContent = next;
                showIcon(chart, true);
                paint();
                void opts.quote(next).then((q) => {
                    if (ticker !== next || !q) return;
                    quote = { ...q, last: quote?.last ?? q.last };
                    paint();
                });
            }
            describe();
        };
        const rebind = (): void => {
            offs.forEach((off) => off());
            const chart = tab.workspace.chart;
            offs = [
                chart.on('bar', (b) => {
                    if (!quote) return;
                    quote.last = b.close;
                    paint();
                }),
                chart.on('market:changed', () => follow(chart)),
                chart.on('load:end', () => follow(chart)),
            ];
            ticker = '';
            follow(chart);
        };
        const offActive = tab.workspace.on('cell:active', rebind);
        // A layout change or a pop-out changes the count; read it once the workspace has settled.
        const recount = (): void => queueMicrotask(describe);
        const offCells = [tab.workspace.on('layout:changed', recount), tab.workspace.on('cell:created', recount), tab.workspace.on('cell:destroyed', recount)];
        rebind();
        return () => {
            offActive();
            offCells.forEach((off) => off());
            offs.forEach((off) => off());
        };
    };

    const activate = (tab: Tab): void => {
        const shown = current !== tab;
        current = tab;
        for (const t of tabs) {
            const on = t === tab;
            t.host.toggleAttribute('data-active', on);
            t.host.inert = !on;
            t.el.setAttribute('aria-selected', String(on));
            t.el.tabIndex = on ? 0 : -1;
        }
        // A hidden tab's charts skip painting; repaint them now rather than on their next tick.
        if (shown) for (const cell of tab.workspace.cells()) cell.chart.resize();
        strip.toggleAttribute('data-single', tabs.length < 2);
        saveList();
    };

    /** Press a tab and drag it sideways: it moves among the others live, and the order is
     *  saved on release. A press that never travels stays a click. */
    const drag = (e: PointerEvent, tab: Tab): void => {
        const startX = e.clientX;
        let moving = false;
        const move = (ev: PointerEvent): void => {
            if (!moving) {
                if (Math.abs(ev.clientX - startX) < 5) return;
                moving = true;
                tab.el.toggleAttribute('data-dragging', true);
            }
            const before = tabs.find((t) => {
                if (t === tab) return false;
                const r = t.el.getBoundingClientRect();
                return ev.clientX < r.left + r.width / 2;
            });
            const target = before?.el ?? add;
            if (tab.el.nextElementSibling !== target) strip.insertBefore(tab.el, target);
        };
        const up = (): void => {
            window.removeEventListener('pointermove', move);
            window.removeEventListener('pointerup', up);
            window.removeEventListener('pointercancel', up);
            if (!moving) return;
            tab.el.removeAttribute('data-dragging');
            const order = [...strip.children];
            tabs.sort((a, b) => order.indexOf(a.el) - order.indexOf(b.el));
            saveList();
        };
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
        window.addEventListener('pointercancel', up);
    };

    const close = async (tab: Tab): Promise<void> => {
        if (tabs.length < 2) return;
        const i = tabs.indexOf(tab);
        tabs.splice(i, 1);
        if (current === tab) activate(tabs[Math.min(i, tabs.length - 1)]!);
        else {
            strip.toggleAttribute('data-single', tabs.length < 2);
            saveList();
        }
        tab.unbind();
        // Destroying flushes the workspace's last save, so its preset is removed after it.
        tab.workspace.destroy();
        tab.host.remove();
        tab.el.remove();
        await opts.remove(tab.key);
    };

    const open = async (id: string, seed: TabSeed | null, front: boolean): Promise<Tab> => {
        const key = keyOf(id);
        const host = el('div', 'vd-stage-host');
        // A tab built in the background must not take the focus from the one in front.
        if (front) host.setAttribute('data-active', '');
        else host.inert = true;
        opts.stage.append(host);
        const workspace = opts.build(host, await opts.load(key), key, seed, front);

        const tabEl = attrs(el('div', 'vd-tab'), { role: 'tab', 'aria-selected': 'false' });
        const parts = { icon: el('span', 'vd-tab-icon'), sym: el('span', 'vd-tab-sym'), tf: el('span', 'vd-tab-tf'), n: el('span', 'vd-tab-n'), px: el('span', 'vd-tab-px'), chg: el('span', 'vd-tab-chg') };
        parts.n.innerHTML = `${ICONS.charts}<span></span>`;
        const x = attrs(el('button', 'vd-tab-x'), { type: 'button', tabindex: '-1', title: 'Close tab', 'aria-label': 'Close tab' });
        x.innerHTML = ICONS.close;
        tabEl.append(parts.icon, parts.sym, parts.tf, parts.n, parts.px, parts.chg, x);
        strip.insertBefore(tabEl, add);

        const tab: Tab = { id, key, host, el: tabEl, workspace, unbind: () => undefined };
        tab.unbind = bindQuote(tab, parts);
        tabEl.addEventListener('pointerdown', (e) => {
            if (e.button !== 0 || x.contains(e.target as Node)) return;
            activate(tab);
            drag(e, tab);
        });
        // A middle click closes a tab, like the × does.
        tabEl.addEventListener('auxclick', (e) => {
            if (e.button === 1) void close(tab);
        });
        tabEl.addEventListener('keydown', (e) => {
            if (e.key === 'Delete') void close(tab);
            else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
                const next = tabs[(tabs.indexOf(tab) + (e.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length]!;
                activate(next);
                next.el.focus();
            }
        });
        x.addEventListener('click', () => void close(tab));
        tabs.push(tab);
        return tab;
    };

    const addTab = (): void => {
        const chart = current?.workspace.chart;
        const seed = chart ? { symbol: chart.market.symbol ?? '', timeframe: chart.market.timeframe ?? '' } : null;
        void open(Date.now().toString(36), seed?.symbol ? seed : null, true).then(activate);
    };
    add.addEventListener('click', addTab);

    // The tab in front is built first, so the window shows it as soon as it can.
    const first = await open(saved.active, null, true);
    for (const id of saved.ids) if (id !== saved.active) await open(id, null, false);
    tabs.sort((a, b) => saved.ids.indexOf(a.id) - saved.ids.indexOf(b.id));
    for (const t of tabs) strip.insertBefore(t.el, add);
    activate(first);

    return {
        active: () => (current ?? first).workspace,
        all: () => tabs.map((t) => t.workspace),
        owner: (el) => tabs.find((t) => t.host.contains(el))?.workspace,
        add: addTab,
        // The tab brought to front takes the focus, so the chart's keys reach it at once.
        close: () => {
            if (current) void close(current);
            current?.workspace.root.focus({ preventScroll: true });
        },
        entries: () => tabs.map((t) => ({ id: t.id, workspace: t.workspace })),
        select: (id) => {
            const next = tabs.find((t) => t.id === id);
            if (next && next !== current) activate(next);
            return !!next;
        },
        cycle: (step) => {
            const at = current ? tabs.indexOf(current) : -1;
            const next = tabs[(at + step + tabs.length) % tabs.length];
            if (!next || next === current) return;
            activate(next);
            next.workspace.root.focus({ preventScroll: true });
        },
    };
}
