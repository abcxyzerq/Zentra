import { registerRendererLayer, type RendererLayerArgs } from '../src/plugin';
import type { Vela } from '../src/Vela';
import { chartSymbol } from './trading';
import { describeTicket, entryEdit, ticket, type TicketSide, type TicketView } from './ticket';
import { stackTags, type StackRow } from './tag-stack';
import { exitValue, tradeDisplay } from './trade-display';

const SL_COLOR = '#ff9800';
// Fixed, not the theme's up/down tokens: those follow the candle colors, which may be black or white.
const TP_COLOR = '#089981';
const SELL_COLOR = '#f23645';

const STYLE = `
.vtk { position:absolute; left:0; top:0; height:100%; pointer-events:none; overflow:hidden; z-index:5; font:11px/1 var(--vd-mono, var(--vela-font, sans-serif)); font-variant-numeric:tabular-nums; }
.vtk[hidden] { display:none; }
.vtk-line { position:absolute; left:0; right:0; height:0; border-top:1px dashed var(--c); }
.vtk-line[data-style=solid] { border-top-style:solid; }
.vtk-line[data-style=dotted] { border-top-style:dotted; }
.vtk-grab { position:absolute; left:0; right:0; top:-5px; height:9px; pointer-events:auto; cursor:ns-resize; }
.vtk-tags { position:absolute; top:0; right:12px; display:flex; gap:3px; align-items:center; translate:0 -50%; pointer-events:auto; user-select:none; }
.vtk-tag { display:flex; align-items:stretch; height:20px; overflow:hidden; border:1px solid var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--vela-fg-bright, #f0f3fa); box-shadow:0 1px 3px rgb(0 0 0 / .35); }
.vtk-tag > span, .vtk-tag > button { display:flex; align-items:center; padding:0 7px; white-space:nowrap; }
.vtk-tag > * + * { border-left:1px solid var(--c); }
.vtk-tag[data-drag] { cursor:ns-resize; }
.vtk-tag button { border:0; background:transparent; color:inherit; font:inherit; cursor:pointer; }
.vtk-tag button:hover:not(:disabled) { background:color-mix(in srgb, var(--c) 22%, transparent); }
.vtk-tag button:disabled { opacity:.5; cursor:default; }
.vtk-act { background:var(--c) !important; color:#fff !important; font-weight:600; }
.vtk-act[data-armed] { animation:vtk-pulse 1s ease-in-out infinite; }
.vtk-lots { background:color-mix(in srgb, var(--c) 16%, transparent); font-weight:600; }
.vtk-ghost { display:flex; align-items:center; height:20px; padding:0 6px; border:1px dashed var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--c); font-weight:600; opacity:.85; cursor:ns-resize; }
.vtk-ghost:hover { opacity:1; }
@keyframes vtk-pulse { 50% { filter:brightness(1.25); } }
`;

/** A dragged entry this close to the market (px) becomes a market order. */
const MARKET_SNAP_PX = 10;
/** A new take profit sits this many times the stop's distance from the entry. */
const DEFAULT_REWARD = 2;
/** With no other exit to measure from, a new one sits this share of the visible price range from the entry. */
const DEFAULT_SHARE = 0.12;
/** A new exit that would land off the chart is pulled this share of the visible range inside its edge. */
const EDGE_SHARE = 0.06;

/**
 * Where a click on a TP or SL chip puts the line before it is dragged. With the other exit set,
 * a take profit lands at twice the stop's distance and a stop loss at half the target's; alone, it
 * lands a readable distance from the entry at the chart's zoom. `visible` is the price range on
 * screen: a line that would land outside it is pulled just inside, while it stays on its side of the entry.
 */
export function defaultExit(view: TicketView, role: 'tp' | 'sl', visible?: { min: number; max: number }): number {
    const span = visible ? visible.max - visible.min : 0;
    const other = role === 'tp' ? view.sl : view.tp;
    const measured = other > 0 ? Math.abs(view.entry - other) * (role === 'tp' ? DEFAULT_REWARD : 1 / DEFAULT_REWARD) : 0;
    const floor = view.tickSize * 50;
    const away = Math.max(floor, measured || span * DEFAULT_SHARE || view.entry * 0.002);
    const up = (view.side === 'buy') === (role === 'tp');
    let price = view.entry + (up ? away : -away);
    if (visible && span > 0) {
        const edge = up ? visible.max - span * EDGE_SHARE : visible.min + span * EDGE_SHARE;
        if (up ? price > edge && edge - view.entry >= floor : price < edge && view.entry - edge >= floor) price = edge;
    }
    return Number(price.toFixed(view.digits));
}

interface Geometry { coords: RendererLayerArgs['coords']; scale: RendererLayerArgs['scale']; bounds: RendererLayerArgs['bounds'] }
type Role = 'entry' | 'tp' | 'sl';

/**
 * The open Trade ticket drawn on the chart as price lines with tags, editable in place:
 * Buy / Sell sends it (a second press confirms), the TP and SL chips are dragged out to set a take
 * profit and a stop loss, and × closes the ticket. Every line drags by its tag or anywhere along
 * it: a market order's entry dragged away from the market becomes an order waiting at that price,
 * and one dragged back onto the market becomes a market order again. Each exit's tag shows what it
 * is worth. Every change goes through the ticket, so the panel's fields follow.
 */
export function registerTicketLines(chartOf: (canvas: HTMLCanvasElement) => Vela | undefined): void {
    if (!document.getElementById('vela-ticket-lines-style')) {
        const style = document.createElement('style');
        style.id = 'vela-ticket-lines-style';
        style.textContent = STYLE;
        document.head.append(style);
    }
    const repaints = new Set<() => void>();
    ticket.on(() => { for (const r of repaints) r(); });
    tradeDisplay.on(() => { for (const r of repaints) r(); });

    registerRendererLayer({
        id: 'desktop.ticket-lines',
        create() {
            let canvas: HTMLCanvasElement | null = null;
            let overlay: HTMLElement | null = null;
            let geo: Geometry | null = null;
            const lines = new Map<Role, { line: HTMLElement; tags: HTMLElement; shape: string }>();

            const yOf = (price: number): number | null => {
                if (!geo || !(price > 0)) return null;
                const y = geo.coords.priceToY(price, geo.scale, geo.bounds);
                return y >= geo.bounds.top && y <= geo.bounds.top + geo.bounds.height ? y : null;
            };
            const colorOf = (role: Role, side: TicketSide): string => (role === 'sl' ? SL_COLOR : role === 'tp' ? TP_COLOR : side === 'buy' ? 'var(--vela-accent, #2962ff)' : SELL_COLOR);

            /** Drag `role` of the ticket from the element pressed; a press without movement runs `onClick`. */
            const startDrag = (e: PointerEvent, role: Role, onClick?: () => void): void => {
                const bridge = ticket.current(canvas);
                if (e.button !== 0 || !overlay || !bridge) return;
                e.preventDefault();
                e.stopPropagation();
                const startY = e.clientY;
                let moved = false;
                const move = (ev: PointerEvent): void => {
                    if (ev.pointerId !== e.pointerId) return;
                    ev.stopPropagation();
                    const view = bridge.view();
                    if (!overlay || !geo || !view) return;
                    moved ||= Math.abs(ev.clientY - startY) > 3;
                    if (!moved) return;
                    const y = ev.clientY - overlay.getBoundingClientRect().top;
                    const price = Number(geo.coords.yToPrice(y, geo.scale, geo.bounds).toFixed(view.digits));
                    if (!(price > 0)) return;
                    if (role !== 'entry') return bridge.edit({ [role]: price });
                    const market = view.side === 'buy' ? view.ask : view.bid;
                    const near = market > 0 && Math.abs(y - geo.coords.priceToY(market, geo.scale, geo.bounds)) <= MARKET_SNAP_PX;
                    bridge.edit(entryEdit(view.side, price, view.bid, view.ask, near));
                };
                const end = (ev: PointerEvent): void => {
                    if (ev.pointerId !== e.pointerId) return;
                    window.removeEventListener('pointermove', move, true);
                    window.removeEventListener('pointerup', end, true);
                    window.removeEventListener('pointercancel', end, true);
                    if (!moved) onClick?.();
                };
                // Window-level: the first edit of a ghost chip rebuilds the lines and removes the pressed
                // element mid-drag, which would drop its pointer capture and end the drag.
                window.addEventListener('pointermove', move, true);
                window.addEventListener('pointerup', end, true);
                window.addEventListener('pointercancel', end, true);
            };

            const button = (text: string, label: string, onClick: () => void, className = ''): HTMLButtonElement => {
                const b = document.createElement('button');
                b.type = 'button';
                b.textContent = text;
                b.className = className;
                b.setAttribute('aria-label', label);
                b.addEventListener('pointerdown', (e) => e.stopPropagation());
                b.addEventListener('click', onClick);
                return b;
            };
            const cell = (className: string): HTMLSpanElement => {
                const s = document.createElement('span');
                s.className = className;
                return s;
            };
            /** The price range the plot shows now. */
            const visibleRange = (): { min: number; max: number } | undefined => {
                if (!geo) return undefined;
                const { top, height } = geo.bounds;
                const edges = [geo.coords.yToPrice(top, geo.scale, geo.bounds), geo.coords.yToPrice(top + height, geo.scale, geo.bounds)];
                return { min: Math.min(...edges), max: Math.max(...edges) };
            };
            const ghost = (role: 'tp' | 'sl'): HTMLElement => {
                const chip = cell('vtk-ghost');
                chip.textContent = role === 'tp' ? 'TP' : 'SL';
                chip.title = role === 'tp' ? 'Drag to set the take profit' : 'Drag to set the stop loss';
                chip.style.setProperty('--c', colorOf(role, 'buy'));
                chip.addEventListener('pointerdown', (e) => {
                    startDrag(e, role, () => {
                        const view = ticket.current(canvas)?.view();
                        if (!view || !geo) return;
                        ticket.current(canvas)?.edit({ [role]: defaultExit(view, role, visibleRange()) });
                    });
                });
                return chip;
            };

            /** One line's tags, rebuilt only when their structure changes. Returns the cells whose text follows the ticket. */
            const build = (role: Role, view: TicketView): { tags: HTMLElement; shape: string } => {
                const tags = document.createElement('div');
                tags.className = 'vtk-tags';
                const bridge = ticket.current(canvas)!;
                if (role === 'entry') {
                    const act = button('', view.side === 'buy' ? 'Buy' : 'Sell', () => bridge.place(), 'vtk-act');
                    act.dataset.role = 'act';
                    const tag = cell('vtk-tag');
                    const lots = cell('vtk-lots');
                    lots.dataset.role = 'lots';
                    const type = cell('');
                    type.dataset.role = 'type';
                    const close = button('×', 'Close the ticket', () => bridge.close());
                    tag.append(act, lots, type, close);
                    tags.append(...(view.tp > 0 ? [] : [ghost('tp')]), ...(view.sl > 0 ? [] : [ghost('sl')]), tag);
                    tag.setAttribute('data-drag', '');
                    tag.addEventListener('pointerdown', (e) => startDrag(e, 'entry'));
                } else {
                    const tag = cell('vtk-tag');
                    tag.setAttribute('data-drag', '');
                    const lots = cell('vtk-lots');
                    const worth = cell('');
                    worth.dataset.role = 'worth';
                    const x = button('×', role === 'tp' ? 'Remove the take profit' : 'Remove the stop loss', () => bridge.edit({ [role]: null }));
                    tag.append(lots, worth, x);
                    lots.dataset.role = 'lots';
                    tag.addEventListener('pointerdown', (e) => startDrag(e, role));
                    tags.append(tag);
                }
                return { tags, shape: '' };
            };

            const paint = (): void => {
                if (!overlay || !canvas || !geo) return;
                const chart = chartOf(canvas);
                const bridge = ticket.current(canvas);
                const view = bridge?.view() ?? null;
                const visible = view != null && view.open && chart != null && chartSymbol(chart).toUpperCase() === view.symbol.toUpperCase();
                overlay.hidden = !visible;
                if (!visible || !view) return;
                overlay.style.width = `${geo.coords.width}px`;
                const text = describeTicket(view);
                const rows: Array<[Role, number]> = [['entry', view.entry], ['tp', view.tp], ['sl', view.sl]];
                const live = new Set<Role>();
                const stack: StackRow[] = [];
                for (const [role, price] of rows) {
                    const y = yOf(price);
                    if (y == null) continue;
                    live.add(role);
                    let v = lines.get(role);
                    const shape = role === 'entry' ? `${view.tp > 0}|${view.sl > 0}|${view.side}` : role;
                    if (!v || v.shape !== shape) {
                        v?.line.remove();
                        const line = document.createElement('div');
                        line.className = 'vtk-line';
                        const built = build(role, view);
                        const grab = cell('vtk-grab');
                        grab.addEventListener('pointerdown', (e) => startDrag(e, role));
                        line.append(grab, built.tags);
                        overlay.append(line);
                        v = { line, tags: built.tags, shape };
                        lines.set(role, v);
                    }
                    v.line.style.setProperty('--c', colorOf(role, view.side));
                    v.line.style.top = `${y}px`;
                    stack.push({ el: v.tags, y, rank: role === 'entry' ? 0 : role === 'tp' ? 1 : 2 });
                    v.line.dataset.style = role !== 'entry' ? 'dotted' : view.kind === 'market' ? 'solid' : 'dashed';
                    const set = (name: string, value: string): void => {
                        const node = v!.tags.querySelector<HTMLElement>(`[data-role=${name}]`);
                        if (node && node.textContent !== value) node.textContent = value;
                    };
                    set('lots', text.lots);
                    if (role === 'entry') {
                        set('type', text.type);
                        set('act', view.busy ? '…' : view.armed ? 'Confirm?' : view.side === 'buy' ? 'Buy' : 'Sell');
                        const act = v.tags.querySelector<HTMLButtonElement>('[data-role=act]');
                        act?.toggleAttribute('data-armed', view.armed);
                        // Nothing to send until the ticket sizes: sized by risk, that takes a stop loss.
                        if (act) {
                            act.disabled = !(view.lots > 0);
                            act.title = act.disabled ? 'Drag the SL chip to set a stop loss' : '';
                        }
                    } else set('worth', exitValue(tradeDisplay.get().lineValues, view.side, view.entry, role === 'tp' ? view.tp : view.sl, view.sl) ?? (role === 'tp' ? text.profit : text.loss) ?? '—');
                }
                for (const [role, v] of lines) {
                    if (live.has(role)) continue;
                    v.line.remove();
                    lines.delete(role);
                }
                stackTags(stack);
            };

            // The lines are DOM over the plot: a change redraws them from the geometry the chart last
            // painted with, without making the chart paint again.
            return {
                mount(c) {
                    canvas = c;
                    overlay = document.createElement('div');
                    overlay.className = 'vtk';
                    overlay.hidden = true;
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
