import { registerRendererLayer, type ToastContent, type ToastNotice } from '../../src/plugin';
import type { Mt5Snapshot, Mt5SymbolSpec } from '../../src/data/providers/mt5';
import type { Vela } from '../../src/Vela';
import { injectStyles } from '../../src/ui';
import { exitText } from './ticket';
import type { TradeRouter } from './trade-route';
import { chartSymbol, tradeNotice, type TradeFeed } from './trade-feed';
import { stackTags, type StackRow } from './tag-stack';
import { entryValue, exitValue, initialStop, tradeDisplay } from './trade-display';
import { formatPrice } from '../lib/format';
import { attrs, el } from '../lib/dom';
import { createEmitter } from '../lib/emitter';
import { SELL_COLOR, SL_COLOR, TP_COLOR, plotOverlay, priceY } from './price-lines';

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

/** The buffer Break-even leaves past the entry, in R: enough to cover the spread and fees. */
export const BREAKEVEN_R = 0.1;

/**
 * Where Break-even puts a position's stop loss: 0.1R past the entry on the profit side, R being the
 * distance to the stop the position started with, rounded to a whole tick. At the entry without a
 * stop on the losing side.
 */
export function breakevenPrice(side: 'buy' | 'sell', entry: number, initialSl: number, tickSize: number, digits: number): number {
    const dir = side === 'buy' ? 1 : -1;
    const risk = initialSl > 0 ? (entry - initialSl) * dir : 0;
    const ticks = risk > 0 && tickSize > 0 ? Math.round((risk * BREAKEVEN_R) / tickSize) : 0;
    return Number((entry + dir * ticks * tickSize).toFixed(digits));
}

const CONFIRM_MS = 5_000;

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
.vtl-tag button[data-tool] { font-size:10px; font-weight:600; letter-spacing:.02em; }
.vtl-ghost { display:flex; align-items:center; height:18px; padding:0 5px; border:1px dashed var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--c); font-weight:600; opacity:.85; transition:opacity .12s; }
.vtl-ghost:hover { opacity:1; }
.vtl-tip { position:absolute; right:0; bottom:calc(100% + 6px); padding:4px 7px; border-radius:3px; background:var(--vela-fg-bright, #fff); color:var(--vela-surface, #131722); white-space:nowrap; pointer-events:none; }
.vtl-tip:where([hidden]) { display:none; }
`;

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
    notify: (message: ToastContent, kind: 'success' | 'error') => void,
): void {
    injectStyles('vela-trade-lines-style', LINE_STYLE);
    const repaints = createEmitter();
    /** In-flight changes per ticket, shown until the snapshot catches up. */
    const overrides = new Map<number, { price: number; sl: number; tp: number; settled: boolean }>();
    let armed: { key: string; timer: ReturnType<typeof setTimeout> } | null = null;
    const repaintAll = repaints.emit;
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

    const commit = (feed: TradeFeed, change: LevelChange, what: ToastNotice): void => {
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
            const { overlay, layer } = plotOverlay('vtl', repaints, () => paint());
            const views = new Map<string, LevelView>();
            let drag: { level: TradeLevel; role: TradeLevel['role']; price: number } | null = null;

            const colorOf = (l: TradeLevel): string => (l.role === 'sl' ? SL_COLOR : l.role === 'tp' ? TP_COLOR : l.side === 'buy' ? 'var(--vela-accent)' : SELL_COLOR);

            /** The account this chart's tab trades on. */
            const feed = (): TradeFeed => router.feedFor(overlay.canvas);
            /** `what` happened to `level`'s `role`, as a notice; a stop or target is the order that closes the trade, on the other side. */
            const noticeOf = (level: TradeLevel, what: string, role: TradeLevel['role'], price?: number): ToastNotice => {
                const chart = overlay.canvas ? chartOf(overlay.canvas) : undefined;
                const side = role === 'entry' ? level.side : level.side === 'buy' ? 'sell' : 'buy';
                return tradeNotice(what, chart ? chartSymbol(chart) : '', side, level.volume, price != null ? formatPrice(price, level.digits) : undefined);
            };
            /** Starts dragging `role` of `level`'s trade from `from`, on the element pressed. */
            const startDrag = (e: PointerEvent, level: TradeLevel, role: TradeLevel['role'], from: number): void => {
                if (e.button !== 0) return;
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
                    const geo = overlay.geo;
                    if (!geo || !drag) return;
                    moved ||= Math.abs(ev.clientY - startY) > 2;
                    const y = ev.clientY - overlay.root.getBoundingClientRect().top;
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
                        const name = role === 'entry' ? 'Order' : role === 'sl' ? 'Stop loss' : 'Take profit';
                        commit(feed(), moveLevel(level, role, d.price), noticeOf(level, `${name} modified on`, role, d.price));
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

            /** Arms `key` on a first click; true on the confirming second click within the window. */
            const confirmed = (key: string): boolean => {
                if (armed?.key !== key) {
                    disarm();
                    armed = { key, timer: setTimeout(() => { armed = null; repaintAll(); }, CONFIRM_MS) };
                    repaintAll();
                    return false;
                }
                disarm();
                return true;
            };

            /** A position tag's BE button: moves the stop loss to break-even on a second click. */
            const breakeven = (level: TradeLevel): void => {
                if (!confirmed(`${level.ticket}:be`)) return;
                const f = feed();
                const chart = overlay.canvas ? chartOf(overlay.canvas) : undefined;
                const spec = chart ? f.specOf(chartSymbol(chart)) : undefined;
                const oneR = initialStop(level.ticket, level.side, level.entry, level.sl);
                const sl = breakevenPrice(level.side, level.entry, oneR, spec?.tickSize ?? 10 ** -level.digits, level.digits);
                commit(f, { ticket: level.ticket, kind: 'position', price: level.entry, sl, tp: level.tp }, noticeOf(level, 'Stop loss moved to break-even on', 'sl', sl));
            };

            /** × on a tag: close a position, cancel an order, or remove a stop or target, on a second click. */
            const remove = (level: TradeLevel): void => {
                if (!confirmed(level.key)) return;
                if (level.role !== 'entry') {
                    commit(feed(), moveLevel(level, level.role, 0), noticeOf(level, `${level.role === 'sl' ? 'Stop loss' : 'Take profit'} removed on`, level.role));
                    return;
                }
                const f = feed();
                const request = level.kind === 'position' ? f.trading.closePosition(level.ticket) : f.trading.cancelOrder(level.ticket);
                request
                    .then(() => notify(level.kind === 'position' ? noticeOf(level, 'Position closed on', 'entry') : noticeOf(level, 'Order cancelled on', 'entry', level.entry), 'success'))
                    .catch((err: Error) => notify(err.message, 'error'))
                    .finally(() => { f.refresh(); repaintAll(); });
            };

            const ghost = (role: 'sl' | 'tp', view: LevelView): HTMLElement => {
                const chip = el('span', { className: 'vtl-ghost', title: role === 'sl' ? 'Drag to add stop loss' : 'Drag to add take profit' }, role === 'sl' ? 'SL' : 'TP');
                chip.style.setProperty('--c', role === 'sl' ? SL_COLOR : TP_COLOR);
                chip.addEventListener('pointerdown', (e) => startDrag(e, view.level, role, view.level.entry));
                return chip;
            };

            /** Builds a level's tag; rebuilt only when its structure changes, never per frame. */
            const build = (v: LevelView): void => {
                const l = v.level;
                const tag = el('span', 'vtl-tag');
                const parts: Node[] = [];
                const head = el('span', 'vtl-vol');
                if (l.role === 'entry') {
                    if (!(l.tp > 0)) parts.push(ghost('tp', v));
                    if (!(l.sl > 0)) parts.push(ghost('sl', v));
                    head.textContent = String(l.volume);
                } else {
                    head.textContent = l.role.toUpperCase();
                }
                const x = attrs(el('button', { type: 'button' }, '×'), {
                    'aria-label': l.role !== 'entry' ? `Remove ${l.role === 'sl' ? 'stop loss' : 'take profit'}` : l.kind === 'position' ? 'Close position' : 'Cancel order',
                });
                x.dataset.x = '';
                x.addEventListener('pointerdown', (e) => e.stopPropagation());
                x.addEventListener('click', () => remove(v.level));
                const tools: HTMLElement[] = [];
                if (l.role === 'entry' && l.kind === 'position') {
                    const title = `Move the stop loss to the entry + ${BREAKEVEN_R}R`;
                    const b = attrs(el('button', { type: 'button' }, 'BE'), { 'aria-label': title, title });
                    b.dataset.tool = 'be';
                    b.dataset.text = 'BE';
                    b.addEventListener('pointerdown', (e) => e.stopPropagation());
                    b.addEventListener('click', () => breakeven(v.level));
                    tools.push(b);
                }
                tag.append(head, v.text, ...tools, x);
                const draggable = l.role !== 'entry' || l.kind === 'order';
                tag.toggleAttribute('data-drag', draggable);
                if (draggable) tag.addEventListener('pointerdown', (e) => startDrag(e, v.level, v.level.role, v.level.price));
                v.tags.replaceChildren(...parts, tag, v.tip);
            };

            const paint = (): void => {
                const { canvas, geo, root } = overlay;
                if (!canvas || !geo) return;
                const chart = chartOf(canvas);
                const symbol = chart ? chartSymbol(chart) : '';
                const spec = symbol ? feed().specOf(symbol) : undefined;
                const levels = symbol ? tradeLevels(feed().snapshot, symbol, overrides) : [];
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
                root.style.width = `${geo.coords.width}px`;
                const live = new Set<string>();
                const stack: StackRow[] = [];
                for (const l of levels) {
                    const y = priceY(geo, l.price);
                    if (y == null) continue;
                    live.add(l.key);
                    let v = views.get(l.key);
                    if (!v) {
                        const tags = el('div', 'vtl-tags');
                        const line = el('div', 'vtl-line', tags);
                        root.append(line);
                        v = { line, tags, tip: el('div', 'vtl-tip'), text: el('span'), shape: '', level: l };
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
                    const worth = l.role === 'entry' ? null : exitWorth(l, entryNow, spec, symbol);
                    // In R or percent, a value the trade cannot measure (no stop loss, no target) falls back to money.
                    const mode = tradeDisplay.get().lineValues;
                    const now = spec ? (l.side === 'buy' ? spec.bid : spec.ask) : 0;
                    // An open position keeps the stop it started with as 1R: a stop moved to break-even still reads in R.
                    const oneR = l.kind === 'position' ? initialStop(l.ticket, l.side, entryNow, l.sl) : l.sl;
                    const text = l.role !== 'entry' ? (exitValue(mode, l.side, entryNow, l.price, oneR) ?? worth ?? formatPrice(l.price, l.digits))
                        : l.kind === 'position' ? (entryValue(mode, l.side, l.entry, now, oneR, l.tp) ?? `${profit >= 0 ? '+' : ''}${profit.toFixed(2)}`)
                            : l.type.replace('_', ' ').replace(/^./, (c) => c.toUpperCase());
                    if (v.text.textContent !== text) v.text.textContent = text;
                    for (const b of v.tags.querySelectorAll<HTMLElement>('.vtl-tag > button[data-tool]')) {
                        const on = armed?.key === `${l.ticket}:${b.dataset.tool}`;
                        b.toggleAttribute('data-armed', on);
                        const label = on ? `${b.dataset.text}?` : b.dataset.text!;
                        if (b.textContent !== label) b.textContent = label;
                    }
                    const x = v.tags.querySelector('.vtl-tag > button[data-x]');
                    if (x) {
                        const on = armed?.key === l.key;
                        x.toggleAttribute('data-armed', on);
                        const label = on ? (l.role !== 'entry' ? 'Remove?' : l.kind === 'position' ? 'Close?' : 'Cancel?') : '×';
                        if (x.textContent !== label) x.textContent = label;
                    }
                    const tip = dragging && drag?.role === l.role ? `Price ${formatPrice(l.price, l.digits)}` : '';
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

            return layer;
        },
    });
}
