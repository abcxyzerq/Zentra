/**
 * The order ticket as the chart sees it. The Trade panel owns the ticket's state and attaches a
 * {@link TicketBridge}; the chart's ticket lines read it and write edits back through it, so a
 * line dragged on the chart and a field typed in the panel are always the same ticket.
 */

export type TicketSide = 'buy' | 'sell';
export type TicketKind = 'market' | 'limit' | 'stop';

/** What the lines need to draw the ticket. */
export interface TicketView {
    /** The Trade panel is showing. */
    open: boolean;
    symbol: string;
    side: TicketSide;
    kind: TicketKind;
    /** Where the order enters: the typed price, or the market for a market order (0 = unknown). */
    entry: number;
    /** 0 = none. */
    sl: number;
    tp: number;
    /** The size the ticket resolves to (0 = not sizeable yet, e.g. risk sizing with no stop loss). */
    lots: number;
    digits: number;
    tickSize: number;
    tickValueProfit: number;
    tickValueLoss: number;
    bid: number;
    ask: number;
    /** The Buy / Sell button waits for its confirming click. */
    armed: boolean;
    busy: boolean;
}

/** A change a line asks for. `null` removes a stop loss or take profit. */
export interface TicketEdit {
    side?: TicketSide;
    kind?: TicketKind;
    price?: number;
    sl?: number | null;
    tp?: number | null;
}

export interface TicketBridge {
    view(): TicketView | null;
    edit(change: TicketEdit): void;
    /** Press the panel's submit button (the first press arms it, the second sends). */
    place(): void;
    /** Close the Trade panel: the lines go with it. */
    close(): void;
}

let bridge: TicketBridge | null = null;
const listeners = new Set<() => void>();

export const ticket = {
    attach(next: TicketBridge): () => void {
        bridge = next;
        ticket.changed();
        return () => {
            if (bridge === next) bridge = null;
            ticket.changed();
        };
    },
    current: (): TicketBridge | null => bridge,
    /** The ticket changed (typed, dragged, a new quote, the panel opened or closed). */
    changed(): void {
        for (const cb of [...listeners]) cb();
    },
    on(cb: () => void): () => void {
        listeners.add(cb);
        return () => listeners.delete(cb);
    },
};

/** What a distance from the entry is worth, in the account currency: ticks × tick value × lots. */
export function estimate(distance: number, lots: number, tickSize: number, tickValue: number): number {
    return tickSize > 0 && lots > 0 ? (Math.abs(distance) / tickSize) * tickValue * lots : 0;
}

/** Limit ⇄ Stop on a press of the type tag; a market order becomes the pending type its direction needs. */
export function nextKind(kind: TicketKind): TicketKind {
    return kind === 'limit' ? 'stop' : 'limit';
}

const fixed = (v: number, digits: number): string => v.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const money = (v: number): string => v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/** The text of the lines' tags for `view`: entry-row type, and the signed estimate on a TP / SL tag. */
export function describeTicket(view: TicketView): { type: string; lots: string; profit: string | null; loss: string | null } {
    const profit = view.tp > 0 ? `+${money(estimate(view.tp - view.entry, view.lots, view.tickSize, view.tickValueProfit))}` : null;
    const loss = view.sl > 0 ? `−${money(estimate(view.entry - view.sl, view.lots, view.tickSize, view.tickValueLoss))}` : null;
    return {
        type: view.kind === 'market' ? 'Market' : view.kind === 'limit' ? 'Limit' : 'Stop',
        lots: view.lots > 0 ? String(view.lots) : '—',
        profit,
        loss,
    };
}

export { fixed as formatPrice };
