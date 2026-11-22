import { registerRendererLayer, type RendererLayerArgs } from '../src/plugin';
import { Mt5Trading, type Mt5Provider, type Mt5Snapshot, type Mt5SymbolSpec } from '../src/data/providers/mt5';
import { exitText } from './ticket';
import type { TradeRouter } from './trade-route';
import { stackTags, type StackRow } from './tag-stack';
import { entryValue, exitValue, initialStop, tradeDisplay } from './trade-display';
import type { Vela } from '../src/Vela';

const POLL_MS = 1_000;
/** A spec no reply has refreshed for this long is unavailable: its quote is too old to size or check an order. */
const STALE_MS = 5 * POLL_MS;

/** The requests an account takes: the terminal's, or a replay's demo account. */
export type TradeApi = Pick<Mt5Trading, 'placeOrder' | 'closePosition' | 'cancelOrder' | 'modifyPosition' | 'modifyOrder'>;

/** An account, its positions and orders, refreshed for whoever listens. */
export interface TradeFeed {
    readonly trading: TradeApi;
    readonly snapshot: Mt5Snapshot | null;
    /** Keep `symbol`'s spec (quote, tick value, volume limits) fresh until the returned function is
     *  called. Every tab's Trade panel watches its own chart's symbol. */
    watch(symbol: string): () => void;
    /** The latest spec of a watched symbol; undefined once the terminal stops refreshing it. */
    specOf(symbol: string): Mt5SymbolSpec | undefined;
    refresh(): void;
    on(cb: (snapshot: Mt5Snapshot | null) => void): () => void;
}

// shortcut: polls the terminal every second, one request per watched symbol; have the EA push trade events if one second of lag matters.
export function createTradeFeed(provider: Mt5Provider): TradeFeed {
    const trading = new Mt5Trading(provider);
    const listeners = new Set<(snapshot: Mt5Snapshot | null) => void>();
    let snapshot: Mt5Snapshot | null = null;
    /** Watched symbols by upper-case name: their name as asked for, and how many watch them. */
    const watched = new Map<string, { name: string; count: number }>();
    const specs = new Map<string, { spec: Mt5SymbolSpec; at: number }>();
    let busy = false;
    /** A refresh asked for while one was in flight: run it after, so a change just made shows. */
    let again = false;
    const emit = (next: Mt5Snapshot | null): void => {
        snapshot = next;
        for (const cb of [...listeners]) cb(next);
    };
    const refresh = (): void => {
        if (!provider.status.terminal) {
            specs.clear();
            if (snapshot) emit(null);
            return;
        }
        if (busy) {
            again = true;
            return;
        }
        busy = true;
        const names = [...watched.values()].map((w) => w.name);
        // Every snapshot carries the account, positions and orders; each adds its symbol's spec.
        Promise.allSettled(names.length ? names.map((name) => trading.snapshot(name)) : [trading.snapshot()])
            .then((results) => {
                const got = results.flatMap((r) => (r.status === 'fulfilled' ? [r.value] : []));
                for (const s of got) if (s.spec && watched.has(s.spec.symbol.toUpperCase())) specs.set(s.spec.symbol.toUpperCase(), { spec: s.spec, at: Date.now() });
                if (got[0]) emit(got[0]);
            })
            .finally(() => {
                busy = false;
                if (again) {
                    again = false;
                    refresh();
                }
            });
    };
    setInterval(refresh, POLL_MS);
    return {
        trading,
        get snapshot() { return snapshot; },
        watch(symbol) {
            const key = symbol.toUpperCase();
            const entry = watched.get(key) ?? { name: symbol, count: 0 };
            entry.count += 1;
            watched.set(key, entry);
            refresh();
            let done = false;
            return () => {
                if (done) return;
                done = true;
                if (--entry.count > 0) return;
                watched.delete(key);
                specs.delete(key);
            };
        },
        specOf(symbol) {
            const entry = specs.get(symbol.toUpperCase());
            return entry && Date.now() - entry.at < STALE_MS ? entry.spec : undefined;
        },
        refresh,
        on(cb) {
            listeners.add(cb);
            return () => listeners.delete(cb);
        },
    };
}

/** The MetaTrader 5 symbol a chart shows (its provider prefix stripped). */
export function chartSymbol(chart: Vela): string {
    const symbol = chart.market.symbol ?? '';
    return chart.data.resolve(symbol)?.ticker ?? symbol.replace(/^[^:]*:/, '');
}

/** One price a trade sits at on the chart: its entry, stop loss or take profit. */
export interface TradeLevel {
    /** `${ticket}:${role}`. */
    key: string;
    ticket: number;
    role: 'entry' | 'sl' | 'tp';
    kind: 'position' | 'order';
    side: 'buy' | 'sell';
    /** `buy`, `sell`, `buy_limit`, … */
    type: string;
    price: number;
    digits: number;
    volume: number;
    /** The trade's current entry, stop loss and take profit (0 = none). */
    entry: number;
    sl: number;
    tp: number;
    /** Floating profit, positions only. */
    profit?: number;
}

/** A position's or pending order's new levels after a drag. */
export interface LevelChange {
    ticket: number;
    kind: 'position' | 'order';
    price: number;
    sl: number;
    tp: number;
}

type Overrides = ReadonlyMap<number, { price: number; sl: number; tp: number }>;

/** The levels of `symbol`'s positions and pending orders, with any in-flight change applied. */
export function tradeLevels(snapshot: Mt5Snapshot | null, symbol: string, overrides: Overrides = new Map()): TradeLevel[] {
    if (!snapshot) return [];
    const sym = symbol.toUpperCase();
    const out: TradeLevel[] = [];
    const push = (base: Omit<TradeLevel, 'key' | 'role' | 'price'>): void => {
        const o = overrides.get(base.ticket);
        const t = o ? { ...base, entry: o.price, sl: o.sl, tp: o.tp } : base;
        out.push({ ...t, key: `${t.ticket}:entry`, role: 'entry', price: t.entry });
        if (t.sl > 0) out.push({ ...t, key: `${t.ticket}:sl`, role: 'sl', price: t.sl });
        if (t.tp > 0) out.push({ ...t, key: `${t.ticket}:tp`, role: 'tp', price: t.tp });
    };
    for (const p of snapshot.positions) {
        if (p.symbol.toUpperCase() !== sym) continue;
        push({ ticket: p.ticket, kind: 'position', side: p.side, type: p.side, digits: p.digits, volume: p.volume, entry: p.price, sl: p.sl, tp: p.tp, profit: p.profit + p.swap });
    }
    for (const o of snapshot.orders) {
        if (o.symbol.toUpperCase() !== sym) continue;
        const side = o.type.startsWith('sell') ? 'sell' : 'buy';
        push({ ticket: o.ticket, kind: 'order', side, type: o.type, digits: o.digits, volume: o.volume, entry: o.price, sl: o.sl, tp: o.tp });
    }
    return out;
}

/**
 * What a stop loss or take profit tag shows: the estimated loss (−) or profit (+) if the trade exits there,
 * in the account currency — ticks from the entry × tick value × volume. A stop loss past break-even is a
 * profit. `null` without the symbol's spec.
 */
export function exitWorth(level: TradeLevel, entry: number, spec: Mt5SymbolSpec | undefined, symbol: string): string | null {
    if (level.role === 'entry' || !spec || spec.symbol.toUpperCase() !== symbol.toUpperCase()) return null;
    return exitText(level.side, entry, level.price, level.volume, spec.tickSize, spec.tickValueProfit, spec.tickValueLoss);
}

/**
 * The change that puts `role` of `level`'s trade at `price` (0 removes a stop or target).
 * Moving a pending order's entry leaves its stop and target where they are.
 */
export function moveLevel(level: TradeLevel, role: TradeLevel['role'], price: number): LevelChange {
    const base = { ticket: level.ticket, kind: level.kind, price: level.entry, sl: level.sl, tp: level.tp };
    if (role === 'sl') return { ...base, sl: price };
    if (role === 'tp') return { ...base, tp: price };
    if (level.kind === 'position') return base;
    return { ...base, price };
}

const CONFIRM_MS = 5_000;
const SL_COLOR = '#ff9800';
// Fixed, not the theme's up/down tokens: those follow the candle colors, which may be black or white.
const TP_COLOR = '#089981';
const SELL_COLOR = '#f23645';

const LINE_STYLE = `
.vtl { position:absolute; left:0; top:0; height:100%; pointer-events:none; overflow:hidden; z-index:4; font:11px/1 var(--vd-mono, var(--vela-font, sans-serif)); font-variant-numeric:tabular-nums; }
.vtl-line { position:absolute; left:0; right:0; height:0; border-top:1px solid var(--c); }
.vtl-line[data-style=dashed] { border-top-style:dashed; }
.vtl-line[data-style=dotted] { border-top-style:dotted; }
.vtl-line[data-drag] { z-index:1; }
.vtl-tags { position:absolute; top:0; right:12px; display:flex; gap:3px; align-items:center; translate:0 -50%; pointer-events:auto; user-select:none; }
.vtl-tag { display:flex; align-items:stretch; height:18px; overflow:hidden; border:1px solid var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--c); box-shadow:0 1px 3px rgb(0 0 0 / .35); }
.vtl-tag > span { display:flex; align-items:center; padding:0 6px; white-space:nowrap; }
.vtl-tag > span + span, .vtl-tag > button { border-left:1px solid var(--c); }
.vtl-vol { background:color-mix(in srgb, var(--c) 16%, transparent); font-weight:600; }
.vtl-tag[data-drag], .vtl-ghost { cursor:ns-resize; }
.vtl-tag button { padding:0 5px; border:0; background:transparent; color:var(--c); font:inherit; font-size:13px; line-height:1; cursor:pointer; }
.vtl-tag button:hover { background:color-mix(in srgb, var(--c) 22%, transparent); }
.vtl-tag button[data-armed] { background:var(--c); color:#fff; font-size:11px; font-weight:600; }
.vtl-ghost { display:flex; align-items:center; height:18px; padding:0 5px; border:1px dashed var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--c); font-weight:600; opacity:.85; transition:opacity .12s; }
.vtl-ghost:hover { opacity:1; }
.vtl-tip { position:absolute; right:0; bottom:calc(100% + 6px); padding:4px 7px; border-radius:3px; background:var(--vela-fg-bright, #fff); color:var(--vela-surface, #131722); white-space:nowrap; pointer-events:none; }
.vtl-tip:where([hidden]) { display:none; }
`;

interface Geometry { coords: RendererLayerArgs['coords']; scale: RendererLayerArgs['scale']; bounds: RendererLayerArgs['bounds'] }

/** The DOM of one level, kept across frames so a click is never eaten by a rebuild. */
interface LevelView {
    line: HTMLElement;
    tags: HTMLElement;
    tip: HTMLElement;
    text: HTMLElement;
    shape: string;
    level: TradeLevel;
}

/**
 * Shows each chart's open positions and pending orders as price lines with tags, and lets the
 * user drag them: a pending order's entry (its stop and target stay put), any stop loss or
 * take profit, and the dashed TP / SL chips that add a missing one. A tag's × closes, cancels
 * or removes after a second, confirming click. `chartOf` finds the chart a layer canvas
 * belongs to; `notify` reports results.
 */
export function registerTradeLines(
    router: TradeRouter,
    chartOf: (canvas: HTMLCanvasElement) => Vela | undefined,
    notify: (message: string, kind: 'success' | 'error') => void,
): void {
    if (!document.getElementById('vela-trade-lines-style')) {
        const style = document.createElement('style');
        style.id = 'vela-trade-lines-style';
        style.textContent = LINE_STYLE;
        document.head.append(style);
    }
    const repaints = new Set<() => void>();
    /** In-flight changes per ticket, shown until the snapshot catches up. */
    const overrides = new Map<number, { price: number; sl: number; tp: number; settled: boolean }>();
    let armed: { key: string; timer: ReturnType<typeof setTimeout> } | null = null;
    const repaintAll = (): void => { for (const r of repaints) r(); };
    tradeDisplay.on(repaintAll);
    const disarm = (): void => {
        if (armed) clearTimeout(armed.timer);
        armed = null;
    };

    let drawn = '';
    let queued = 0;
    // Once a frame at most: a replay step moves every chart's bar, and each one reports the account.
    router.on(() => {
        if (queued) return;
        queued = requestAnimationFrame(() => {
            queued = 0;
            for (const [ticket, o] of overrides) if (o.settled) overrides.delete(ticket);
            const key = JSON.stringify(router.feeds().map((f) => [f.snapshot?.positions, f.snapshot?.orders]));
            if (key === drawn) return;
            drawn = key;
            repaintAll();
        });
    });

    const commit = (feed: TradeFeed, change: LevelChange, what: string): void => {
        overrides.set(change.ticket, { price: change.price, sl: change.sl, tp: change.tp, settled: false });
        repaintAll();
        const request = change.kind === 'position'
            ? feed.trading.modifyPosition(change.ticket, change.sl, change.tp)
            : feed.trading.modifyOrder(change.ticket, change.price, change.sl, change.tp);
        request
            .then(() => notify(what, 'success'))
            .catch((err: Error) => {
                overrides.delete(change.ticket);
                notify(err.message, 'error');
            })
            .finally(() => {
                const o = overrides.get(change.ticket);
                if (o) o.settled = true;
                feed.refresh();
                repaintAll();
            });
    };

    registerRendererLayer({
        id: 'desktop.trade-lines',
        create() {
            let canvas: HTMLCanvasElement | null = null;
            let overlay: HTMLElement | null = null;
            let geo: Geometry | null = null;
            const views = new Map<string, LevelView>();
            let drag: { level: TradeLevel; role: TradeLevel['role']; price: number } | null = null;

            const fmt = (v: number, digits: number): string => v.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
            const colorOf = (l: TradeLevel): string => (l.role === 'sl' ? SL_COLOR : l.role === 'tp' ? TP_COLOR : l.side === 'buy' ? 'var(--vela-accent)' : SELL_COLOR);
            const yOf = (price: number): number | null => {
                if (!geo) return null;
                const y = geo.coords.priceToY(price, geo.scale, geo.bounds);
                return y >= geo.bounds.top && y <= geo.bounds.top + geo.bounds.height ? y : null;
            };

            /** Starts dragging `role` of `level`'s trade from `from`, on the element pressed. */
            /** The account this chart's tab trades on. */
            const feed = (): TradeFeed => router.feedFor(canvas);
            const startDrag = (e: PointerEvent, level: TradeLevel, role: TradeLevel['role'], from: number): void => {
                if (e.button !== 0 || !overlay) return;
                e.preventDefault();
                e.stopPropagation();
                const target = e.currentTarget as HTMLElement;
                target.setPointerCapture(e.pointerId);
                disarm();
                const startY = e.clientY;
                let moved = false;
                drag = { level, role, price: from };
                const step = 10 ** -level.digits;
                const move = (ev: PointerEvent): void => {
                    if (ev.pointerId !== e.pointerId) return;
                    ev.stopPropagation();
                    if (!overlay || !geo || !drag) return;
                    moved ||= Math.abs(ev.clientY - startY) > 2;
                    const y = ev.clientY - overlay.getBoundingClientRect().top;
                    drag.price = Math.max(step, Number(geo.coords.yToPrice(y, geo.scale, geo.bounds).toFixed(level.digits)));
                    paint();
                };
                const end = (apply: boolean): void => {
                    window.removeEventListener('pointermove', move, true);
                    window.removeEventListener('pointerup', up, true);
                    window.removeEventListener('pointercancel', cancel, true);
                    document.removeEventListener('keydown', key);
                    const d = drag;
                    drag = null;
                    const current = role === 'entry' ? level.entry : role === 'sl' ? level.sl : level.tp;
                    if (apply && d && moved && d.price !== current) {
                        const name = role === 'entry' ? 'Order price' : role === 'sl' ? 'Stop loss' : 'Take profit';
                        commit(feed(), moveLevel(level, role, d.price), `${name} moved to ${fmt(d.price, level.digits)}.`);
                    }
                    paint();
                };
                const up = (ev: PointerEvent): void => { if (ev.pointerId === e.pointerId) end(true); };
                const cancel = (ev: PointerEvent): void => { if (ev.pointerId === e.pointerId) end(false); };
                const key = (ev: KeyboardEvent): void => { if (ev.key === 'Escape') end(false); };
                // Window-level: a poll can repaint or remove the pressed line mid-drag (its trade
                // closed), which drops its pointer capture and would leave the drag stuck.
                window.addEventListener('pointermove', move, true);
                window.addEventListener('pointerup', up, true);
                window.addEventListener('pointercancel', cancel, true);
                document.addEventListener('keydown', key);
            };

            /** × on a tag: close a position, cancel an order, or remove a stop or target, on a second click. */
            const remove = (level: TradeLevel): void => {
                const key = level.key;
                if (armed?.key !== key) {
                    disarm();
                    armed = { key, timer: setTimeout(() => { armed = null; repaintAll(); }, CONFIRM_MS) };
                    repaintAll();
                    return;
                }
                disarm();
                if (level.role !== 'entry') {
                    commit(feed(), moveLevel(level, level.role, 0), `${level.role === 'sl' ? 'Stop loss' : 'Take profit'} removed.`);
                    return;
                }
                const f = feed();
                const request = level.kind === 'position' ? f.trading.closePosition(level.ticket) : f.trading.cancelOrder(level.ticket);
                request
                    .then(() => notify(level.kind === 'position' ? 'Position closed.' : 'Order cancelled.', 'success'))
                    .catch((err: Error) => notify(err.message, 'error'))
                    .finally(() => { f.refresh(); repaintAll(); });
            };

            const ghost = (role: 'sl' | 'tp', view: LevelView): HTMLElement => {
                const chip = document.createElement('span');
                chip.className = 'vtl-ghost';
                chip.textContent = role === 'sl' ? 'SL' : 'TP';
                chip.title = role === 'sl' ? 'Drag to add stop loss' : 'Drag to add take profit';
                chip.style.setProperty('--c', role === 'sl' ? SL_COLOR : TP_COLOR);
                chip.addEventListener('pointerdown', (e) => startDrag(e, view.level, role, view.level.entry));
                return chip;
            };

            /** Builds a level's tag; rebuilt only when its structure changes, never per frame. */
            const build = (v: LevelView): void => {
                const l = v.level;
                const tag = document.createElement('span');
                tag.className = 'vtl-tag';
                const parts: Node[] = [];
                const head = document.createElement('span');
                head.className = 'vtl-vol';
                if (l.role === 'entry') {
                    if (!(l.tp > 0)) parts.push(ghost('tp', v));
                    if (!(l.sl > 0)) parts.push(ghost('sl', v));
                    head.textContent = String(l.volume);
                } else {
                    head.textContent = l.role.toUpperCase();
                }
                const x = document.createElement('button');
                x.type = 'button';
                x.textContent = '×';
                x.setAttribute('aria-label', l.role !== 'entry' ? `Remove ${l.role === 'sl' ? 'stop loss' : 'take profit'}` : l.kind === 'position' ? 'Close position' : 'Cancel order');
                x.addEventListener('pointerdown', (e) => e.stopPropagation());
                x.addEventListener('click', () => remove(v.level));
                tag.append(head, v.text, x);
                const draggable = l.role !== 'entry' || l.kind === 'order';
                tag.toggleAttribute('data-drag', draggable);
                if (draggable) tag.addEventListener('pointerdown', (e) => startDrag(e, v.level, v.level.role, v.level.price));
                v.tags.replaceChildren(...parts, tag, v.tip);
            };

            const paint = (): void => {
                if (!overlay || !canvas || !geo) return;
                const chart = chartOf(canvas);
                const levels = chart ? tradeLevels(feed().snapshot, chartSymbol(chart), overrides) : [];
                if (drag) {
                    const d = drag;
                    const preview = moveLevel(d.level, d.role, d.price);
                    if (!levels.some((l) => l.key === `${d.level.ticket}:${d.role}`)) {
                        levels.push({ ...d.level, key: `${d.level.ticket}:${d.role}`, role: d.role, price: d.price });
                    }
                    for (const l of levels) {
                        if (l.ticket !== d.level.ticket) continue;
                        l.price = l.role === 'entry' ? preview.price : l.role === 'sl' ? preview.sl : preview.tp;
                    }
                }
                overlay.style.width = `${geo.coords.width}px`;
                const live = new Set<string>();
                const stack: StackRow[] = [];
                for (const l of levels) {
                    const y = yOf(l.price);
                    if (y == null) continue;
                    live.add(l.key);
                    let v = views.get(l.key);
                    if (!v) {
                        const line = document.createElement('div');
                        line.className = 'vtl-line';
                        const tags = document.createElement('div');
                        tags.className = 'vtl-tags';
                        const tip = document.createElement('div');
                        tip.className = 'vtl-tip';
                        line.append(tags);
                        overlay.append(line);
                        v = { line, tags, tip, text: document.createElement('span'), shape: '', level: l };
                        views.set(l.key, v);
                    }
                    v.level = l;
                    const shape = `${l.role}|${l.kind}|${l.sl > 0}|${l.tp > 0}|${l.volume}`;
                    if (v.shape !== shape) {
                        v.shape = shape;
                        build(v);
                    }
                    const dragging = drag != null && drag.level.ticket === l.ticket && drag.role === l.role;
                    v.line.style.setProperty('--c', colorOf(l));
                    v.line.style.top = `${y}px`;
                    stack.push({ el: v.tags, y, rank: l.role === 'entry' ? 0 : l.role === 'tp' ? 1 : 2 });
                    v.line.dataset.style = l.role !== 'entry' ? 'dotted' : l.kind === 'order' ? 'dashed' : 'solid';
                    v.line.toggleAttribute('data-drag', dragging);
                    const profit = l.profit ?? 0;
                    // A stop loss / take profit tag says what the exit is worth, not its price (the axis has that).
                    const entryNow = levels.find((o) => o.ticket === l.ticket && o.role === 'entry')?.price ?? l.entry;
                    const spec = chart ? feed().specOf(chartSymbol(chart)) : undefined;
                    const worth = l.role === 'entry' ? null : exitWorth(l, entryNow, spec, chart ? chartSymbol(chart) : '');
                    // In R or percent, a value the trade cannot measure (no stop loss, no target) falls back to money.
                    const mode = tradeDisplay.get().lineValues;
                    const now = spec ? (l.side === 'buy' ? spec.bid : spec.ask) : 0;
                    // An open position keeps the stop it started with as 1R: a stop moved to break-even still reads in R.
                    const oneR = l.kind === 'position' ? initialStop(l.ticket, l.side, entryNow, l.sl) : l.sl;
                    const text = l.role !== 'entry' ? (exitValue(mode, l.side, entryNow, l.price, oneR) ?? worth ?? fmt(l.price, l.digits))
                        : l.kind === 'position' ? (entryValue(mode, l.side, l.entry, now, oneR, l.tp) ?? `${profit >= 0 ? '+' : ''}${profit.toFixed(2)}`)
                            : l.type.replace('_', ' ').replace(/^./, (c) => c.toUpperCase());
                    if (v.text.textContent !== text) v.text.textContent = text;
                    const x = v.tags.querySelector('.vtl-tag > button');
                    if (x) {
                        const on = armed?.key === l.key;
                        x.toggleAttribute('data-armed', on);
                        const label = on ? (l.role !== 'entry' ? 'Remove?' : l.kind === 'position' ? 'Close?' : 'Cancel?') : '×';
                        if (x.textContent !== label) x.textContent = label;
                    }
                    const tip = dragging && drag?.role === l.role ? `Price ${fmt(l.price, l.digits)}` : '';
                    v.tip.hidden = !tip;
                    if (v.tip.textContent !== tip) v.tip.textContent = tip;
                }
                for (const [key, v] of views) {
                    if (live.has(key)) continue;
                    v.line.remove();
                    views.delete(key);
                }
                stackTags(stack);
            };

            // The lines are DOM over the plot: a change redraws them from the geometry the chart last
            // painted with, without making the chart paint again.
            return {
                mount(c) {
                    canvas = c;
                    overlay = document.createElement('div');
                    overlay.className = 'vtl';
                    repaints.add(paint);
                },
                destroy() {
                    repaints.delete(paint);
                    overlay?.remove();
                },
                render(args) {
                    geo = { coords: args.coords, scale: args.scale, bounds: args.bounds };
                    // The canvas joins the plot after mount; the overlay follows it there.
                    if (overlay && !overlay.isConnected) canvas?.parentElement?.append(overlay);
                    paint();
                },
            };
        },
    });
}
