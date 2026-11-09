import { registerRendererLayer, type RendererLayerArgs } from '../src/plugin';
import { Mt5Trading, type Mt5Provider, type Mt5Snapshot, type Mt5SymbolSpec } from '../src/data/providers/mt5';
import { estimate, money } from './ticket';
import type { Vela } from '../src/Vela';

const POLL_MS = 1_000;

/** The terminal's account, positions and orders, refreshed for whoever listens. */
export interface TradeFeed {
    readonly trading: Mt5Trading;
    readonly snapshot: Mt5Snapshot | null;
    /** The symbol whose spec (quote, tick value, volume limits) the snapshot carries. */
    setSymbol(symbol: string): void;
    refresh(): void;
    on(cb: (snapshot: Mt5Snapshot | null) => void): () => void;
}

// shortcut: polls the terminal every second; have the EA push trade events if one second of lag matters.
export function createTradeFeed(provider: Mt5Provider): TradeFeed {
    const trading = new Mt5Trading(provider);
    const listeners = new Set<(snapshot: Mt5Snapshot | null) => void>();
    let snapshot: Mt5Snapshot | null = null;
    let symbol = '';
    let busy = false;
    const emit = (next: Mt5Snapshot | null): void => {
        snapshot = next;
        for (const cb of [...listeners]) cb(next);
    };
    const refresh = (): void => {
        if (!provider.status.terminal) {
            if (snapshot) emit(null);
            return;
        }
        if (busy) return;
        busy = true;
        trading.snapshot(symbol || undefined)
            .then(emit)
            .catch(() => {})
            .finally(() => { busy = false; });
    };
    setInterval(refresh, POLL_MS);
    return {
        trading,
        get snapshot() { return snapshot; },
        setSymbol(next) {
            if (next === symbol) return;
            symbol = next;
            refresh();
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
 * in the account currency — ticks from the entry × tick value × volume. `null` without the symbol's spec.
 */
export function exitWorth(level: TradeLevel, entry: number, spec: Mt5SymbolSpec | undefined, symbol: string): string | null {
    if (level.role === 'entry' || !spec || spec.symbol.toUpperCase() !== symbol.toUpperCase()) return null;
    const win = level.role === 'tp';
    const amount = estimate(level.price - entry, level.volume, spec.tickSize, win ? spec.tickValueProfit : spec.tickValueLoss);
    return amount > 0 ? `${win ? '+' : '−'}${money(amount)}` : null;
}

/**
 * The change that puts `role` of `level`'s trade at `price` (0 removes a stop or target).
 * Moving a pending order's entry carries its stop and target along, keeping their distances.
 */
export function moveLevel(level: TradeLevel, role: TradeLevel['role'], price: number): LevelChange {
    const base = { ticket: level.ticket, kind: level.kind, price: level.entry, sl: level.sl, tp: level.tp };
    if (role === 'sl') return { ...base, sl: price };
    if (role === 'tp') return { ...base, tp: price };
    if (level.kind === 'position') return base;
    const delta = price - level.entry;
    const shift = (v: number): number => (v > 0 ? Number((v + delta).toFixed(level.digits)) : 0);
    return { ...base, price, sl: shift(level.sl), tp: shift(level.tp) };
}

const CONFIRM_MS = 5_000;
const SL_COLOR = '#ff9800';

const LINE_STYLE = `
.vtl { position:absolute; left:0; top:0; height:100%; pointer-events:none; overflow:hidden; z-index:4; font:11px/1 var(--vela-font, sans-serif); font-variant-numeric:tabular-nums; }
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
 * user drag them: a pending order's entry (its stop and target move along), any stop loss or
 * take profit, and the dashed TP / SL chips that add a missing one. A tag's × closes, cancels
 * or removes after a second, confirming click. `chartOf` finds the chart a layer canvas
 * belongs to; `notify` reports results.
 */
export function registerTradeLines(
    feed: TradeFeed,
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
    const disarm = (): void => {
        if (armed) clearTimeout(armed.timer);
        armed = null;
    };

    let drawn = '';
    feed.on((snapshot) => {
        for (const [ticket, o] of overrides) if (o.settled) overrides.delete(ticket);
        const key = JSON.stringify([snapshot?.positions, snapshot?.orders]);
        if (key === drawn) return;
        drawn = key;
        repaintAll();
    });

    const commit = (change: LevelChange, what: string): void => {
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
            const colorOf = (l: TradeLevel): string => (l.role === 'sl' ? SL_COLOR : l.role === 'tp' ? 'var(--vela-up)' : l.side === 'buy' ? 'var(--vela-accent)' : 'var(--vela-down)');
            const yOf = (price: number): number | null => {
                if (!geo) return null;
                const y = geo.coords.priceToY(price, geo.scale, geo.bounds);
                return y >= geo.bounds.top && y <= geo.bounds.top + geo.bounds.height ? y : null;
            };

            /** Starts dragging `role` of `level`'s trade from `from`, on the element pressed. */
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
                    ev.stopPropagation();
                    if (!overlay || !geo || !drag) return;
                    moved ||= Math.abs(ev.clientY - startY) > 2;
                    const y = ev.clientY - overlay.getBoundingClientRect().top;
                    drag.price = Math.max(step, Number(geo.coords.yToPrice(y, geo.scale, geo.bounds).toFixed(level.digits)));
                    paint();
                };
                const end = (apply: boolean): void => {
                    target.removeEventListener('pointermove', move);
                    target.removeEventListener('pointerup', up);
                    target.removeEventListener('pointercancel', cancel);
                    document.removeEventListener('keydown', key);
                    const d = drag;
                    drag = null;
                    const current = role === 'entry' ? level.entry : role === 'sl' ? level.sl : level.tp;
                    if (apply && d && moved && d.price !== current) {
                        const name = role === 'entry' ? 'Order price' : role === 'sl' ? 'Stop loss' : 'Take profit';
                        commit(moveLevel(level, role, d.price), `${name} moved to ${fmt(d.price, level.digits)}.`);
                    }
                    paint();
                };
                const up = (): void => end(true);
                const cancel = (): void => end(false);
                const key = (ev: KeyboardEvent): void => { if (ev.key === 'Escape') end(false); };
                target.addEventListener('pointermove', move);
                target.addEventListener('pointerup', up);
                target.addEventListener('pointercancel', cancel);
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
                    commit(moveLevel(level, level.role, 0), `${level.role === 'sl' ? 'Stop loss' : 'Take profit'} removed.`);
                    return;
                }
                const request = level.kind === 'position' ? feed.trading.closePosition(level.ticket) : feed.trading.cancelOrder(level.ticket);
                request
                    .then(() => notify(level.kind === 'position' ? 'Position closed.' : 'Order cancelled.', 'success'))
                    .catch((err: Error) => notify(err.message, 'error'))
                    .finally(() => { feed.refresh(); repaintAll(); });
            };

            const ghost = (role: 'sl' | 'tp', view: LevelView): HTMLElement => {
                const chip = document.createElement('span');
                chip.className = 'vtl-ghost';
                chip.textContent = role === 'sl' ? 'SL' : 'TP';
                chip.title = role === 'sl' ? 'Drag to add stop loss' : 'Drag to add take profit';
                chip.style.setProperty('--c', role === 'sl' ? SL_COLOR : 'var(--vela-up)');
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
                const levels = chart ? tradeLevels(feed.snapshot, chartSymbol(chart), overrides) : [];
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
                    const dragging = drag != null && drag.level.ticket === l.ticket && (drag.role === l.role || (drag.role === 'entry' && l.kind === 'order'));
                    v.line.style.setProperty('--c', colorOf(l));
                    v.line.style.top = `${y}px`;
                    v.line.dataset.style = l.role !== 'entry' ? 'dotted' : l.kind === 'order' ? 'dashed' : 'solid';
                    v.line.toggleAttribute('data-drag', dragging);
                    const profit = l.profit ?? 0;
                    // A stop loss / take profit tag says what the exit is worth, not its price (the axis has that).
                    const entryNow = levels.find((o) => o.ticket === l.ticket && o.role === 'entry')?.price ?? l.entry;
                    const worth = l.role === 'entry' ? null : exitWorth(l, entryNow, feed.snapshot?.spec, chart ? chartSymbol(chart) : '');
                    const text = l.role !== 'entry' ? (worth ?? fmt(l.price, l.digits))
                        : l.kind === 'position' ? `${profit >= 0 ? '+' : ''}${profit.toFixed(2)}`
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
            };

            const repaint = (): void => {
                const chart = canvas ? chartOf(canvas) : undefined;
                // shortcut: no public "repaint" call exists; re-applying the unchanged highlights is the narrowest
                // public way to make a still chart (no ticks) re-run its layers. Replace it once one exists.
                if (chart) chart.renderer.set('highlights', chart.renderer.get('highlights'));
                paint();
            };

            return {
                mount(c) {
                    canvas = c;
                    overlay = document.createElement('div');
                    overlay.className = 'vtl';
                    repaints.add(repaint);
                },
                destroy() {
                    repaints.delete(repaint);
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
