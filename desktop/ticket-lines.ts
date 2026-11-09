import { registerRendererLayer, type RendererLayerArgs } from '../src/plugin';
import type { Vela } from '../src/Vela';
import { chartSymbol } from './trading';
import { describeTicket, nextKind, ticket, type TicketEdit, type TicketKind, type TicketSide, type TicketView } from './ticket';

const SL_COLOR = '#ff9800';

const STYLE = `
.vtk { position:absolute; left:0; top:0; height:100%; pointer-events:none; overflow:hidden; z-index:5; font:11px/1 var(--vela-font, sans-serif); font-variant-numeric:tabular-nums; }
.vtk[hidden] { display:none; }
.vtk-line { position:absolute; left:0; right:0; height:0; border-top:1px dashed var(--c); }
.vtk-line[data-style=solid] { border-top-style:solid; }
.vtk-line[data-style=dotted] { border-top-style:dotted; }
.vtk-tags { position:absolute; top:0; right:12px; display:flex; gap:3px; align-items:center; translate:0 -50%; pointer-events:auto; user-select:none; }
.vtk-tag { display:flex; align-items:stretch; height:20px; overflow:hidden; border:1px solid var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--c); box-shadow:0 1px 3px rgb(0 0 0 / .35); }
.vtk-tag > span, .vtk-tag > button { display:flex; align-items:center; padding:0 7px; white-space:nowrap; }
.vtk-tag > * + * { border-left:1px solid var(--c); }
.vtk-tag[data-drag] { cursor:ns-resize; }
.vtk-tag button { border:0; background:transparent; color:var(--c); font:inherit; cursor:pointer; }
.vtk-tag button:hover:not(:disabled) { background:color-mix(in srgb, var(--c) 22%, transparent); }
.vtk-tag button:disabled { opacity:.5; cursor:default; }
.vtk-act { background:var(--c) !important; color:#fff !important; font-weight:600; }
.vtk-act[data-armed] { animation:vtk-pulse 1s ease-in-out infinite; }
.vtk-lots { background:color-mix(in srgb, var(--c) 16%, transparent); font-weight:600; }
.vtk-ghost { display:flex; align-items:center; height:20px; padding:0 6px; border:1px dashed var(--c); border-radius:3px; background:var(--vela-surface, #131722); color:var(--c); font-weight:600; opacity:.85; cursor:ns-resize; }
.vtk-ghost:hover { opacity:1; }
@keyframes vtk-pulse { 50% { filter:brightness(1.25); } }
`;

/** Which pending type a price makes, given the market: a buy below the ask is a limit, above it a stop. */
export function kindFor(side: TicketSide, price: number, bid: number, ask: number): TicketKind {
    return side === 'buy' ? (price < ask ? 'limit' : 'stop') : (price > bid ? 'limit' : 'stop');
}

/** The edit that follows a press on the type tag: swap Limit and Stop, mirroring the price across the market. */
export function toggleKind(view: TicketView): TicketEdit {
    const market = view.side === 'buy' ? view.ask : view.bid;
    const kind = nextKind(view.kind);
    if (view.kind === 'market' || !(view.entry > 0)) return { kind, price: market };
    return { kind, price: Number((2 * market - view.entry).toFixed(view.digits)) };
}

/** A take profit or stop loss a click puts on the chart before it is dragged: a sliver clear of the entry. */
export function defaultExit(view: TicketView, role: 'tp' | 'sl'): number {
    const away = Math.max(view.tickSize * 50, view.entry * 0.002);
    const up = (view.side === 'buy') === (role === 'tp');
    return Number((view.entry + (up ? away : -away)).toFixed(view.digits));
}

interface Geometry { coords: RendererLayerArgs['coords']; scale: RendererLayerArgs['scale']; bounds: RendererLayerArgs['bounds'] }
type Role = 'entry' | 'tp' | 'sl';

/**
 * The open Trade ticket drawn on the chart as price lines with tags, editable in place:
 * Buy / Sell sends it (a second press confirms), the TP and SL chips are dragged out to set a take
 * profit and a stop loss, the type tag swaps Limit and Stop, and × closes the ticket. Each exit's tag
 * shows what it is worth. Every change goes through the ticket, so the panel's fields follow.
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
            const colorOf = (role: Role, side: TicketSide): string => (role === 'sl' ? SL_COLOR : role === 'tp' ? 'var(--vela-up)' : side === 'buy' ? 'var(--vela-accent)' : 'var(--vela-down)');

            /** Drag `role` of the ticket from the element pressed; a press without movement runs `onClick`. */
            const startDrag = (e: PointerEvent, role: Role, onClick?: () => void): void => {
                const bridge = ticket.current();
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
                    if (role === 'entry') bridge.edit({ price, kind: kindFor(view.side, price, view.bid, view.ask) });
                    else bridge.edit({ [role]: price });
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
            const ghost = (role: 'tp' | 'sl'): HTMLElement => {
                const chip = cell('vtk-ghost');
                chip.textContent = role === 'tp' ? 'TP' : 'SL';
                chip.title = role === 'tp' ? 'Drag to set the take profit' : 'Drag to set the stop loss';
                chip.style.setProperty('--c', colorOf(role, 'buy'));
                chip.addEventListener('pointerdown', (e) => {
                    startDrag(e, role, () => {
                        const view = ticket.current()?.view();
                        if (view) ticket.current()?.edit({ [role]: defaultExit(view, role) });
                    });
                });
                return chip;
            };

            /** One line's tags, rebuilt only when their structure changes. Returns the cells whose text follows the ticket. */
            const build = (role: Role, view: TicketView): { tags: HTMLElement; shape: string } => {
                const tags = document.createElement('div');
                tags.className = 'vtk-tags';
                const bridge = ticket.current()!;
                if (role === 'entry') {
                    const act = button('', view.side === 'buy' ? 'Buy' : 'Sell', () => bridge.place(), 'vtk-act');
                    act.dataset.role = 'act';
                    const tag = cell('vtk-tag');
                    const lots = cell('vtk-lots');
                    lots.dataset.role = 'lots';
                    const type = button('', 'Order type', () => {
                        const v = bridge.view();
                        if (v) bridge.edit(toggleKind(v));
                    });
                    type.dataset.role = 'type';
                    const close = button('×', 'Close the ticket', () => bridge.close());
                    tag.append(act, lots, type, close);
                    tags.append(...(view.tp > 0 ? [] : [ghost('tp')]), ...(view.sl > 0 ? [] : [ghost('sl')]), tag);
                    tag.toggleAttribute('data-drag', view.kind !== 'market');
                    lots.addEventListener('pointerdown', (e) => view.kind !== 'market' && startDrag(e, 'entry'));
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
                const bridge = ticket.current();
                const view = bridge?.view() ?? null;
                const visible = view != null && view.open && chart != null && chartSymbol(chart).toUpperCase() === view.symbol.toUpperCase();
                overlay.hidden = !visible;
                if (!visible || !view) return;
                overlay.style.width = `${geo.coords.width}px`;
                const text = describeTicket(view);
                const rows: Array<[Role, number]> = [['entry', view.entry], ['tp', view.tp], ['sl', view.sl]];
                const live = new Set<Role>();
                for (const [role, price] of rows) {
                    const y = yOf(price);
                    if (y == null) continue;
                    live.add(role);
                    let v = lines.get(role);
                    const shape = role === 'entry' ? `${view.tp > 0}|${view.sl > 0}|${view.side}|${view.kind === 'market'}` : role;
                    if (!v || v.shape !== shape) {
                        v?.line.remove();
                        const line = document.createElement('div');
                        line.className = 'vtk-line';
                        const built = build(role, view);
                        line.append(built.tags);
                        overlay.append(line);
                        v = { line, tags: built.tags, shape };
                        lines.set(role, v);
                    }
                    v.line.style.setProperty('--c', colorOf(role, view.side));
                    v.line.style.top = `${y}px`;
                    v.line.dataset.style = role !== 'entry' ? 'dotted' : view.kind === 'market' ? 'solid' : 'dashed';
                    const set = (name: string, value: string): void => {
                        const node = v!.tags.querySelector<HTMLElement>(`[data-role=${name}]`);
                        if (node && node.textContent !== value) node.textContent = value;
                    };
                    set('lots', text.lots);
                    if (role === 'entry') {
                        set('type', text.type);
                        set('act', view.busy ? '…' : view.armed ? 'Confirm?' : view.side === 'buy' ? 'Buy' : 'Sell');
                        v.tags.querySelector<HTMLElement>('[data-role=act]')?.toggleAttribute('data-armed', view.armed);
                    } else set('worth', (role === 'tp' ? text.profit : text.loss) ?? '—');
                }
                for (const [role, v] of lines) {
                    if (live.has(role)) continue;
                    v.line.remove();
                    lines.delete(role);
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
                    overlay.className = 'vtk';
                    overlay.hidden = true;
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
