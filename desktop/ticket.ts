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
    /** Close the ticket: the Trade panel, or the lines a one-click Buy or Sell opened. */
    close(): void;
    /** Open a fresh market ticket on `side` on the chart, without the panel (a one-click Buy or Sell). */
    start(side: TicketSide): void;
    /** How the panel sizes an order now: its mode, the value set for it and that value's unit. */
    sizing(): { mode: 'risk-percent' | 'risk-money' | 'lots'; value: number; unit: string };
    /** Set the value of the current sizing mode. */
    setSize(value: number): void;
}

/** Every open Trade panel's ticket, newest last. Each tab's workspace has its own panel, and a
 *  chart's lines must edit and send the ticket of the panel in their own tab, never another's. */
const bridges: Array<{ scope: Element | null; bridge: TicketBridge }> = [];
const listeners = new Set<() => void>();

/** The workspace an element sits in, read when asked: a panel's body may mount before it is placed. */
const workspaceOf = (el: Element): Element | null => el.closest('.vela-workspace');

export const ticket = {
    /** `scope` is an element of the panel; its ticket serves the charts of the same workspace.
     *  Without one the ticket serves every chart. */
    attach(next: TicketBridge, scope: Element | null = null): () => void {
        const entry = { scope, bridge: next };
        bridges.push(entry);
        ticket.changed();
        return () => {
            const i = bridges.indexOf(entry);
            if (i >= 0) bridges.splice(i, 1);
            ticket.changed();
        };
    },
    /** The ticket for a chart element: the newest one whose workspace holds it. */
    current(from?: Element | null): TicketBridge | null {
        for (let i = bridges.length - 1; i >= 0; i--) {
            const { scope, bridge } = bridges[i]!;
            if (!scope || !from || workspaceOf(scope) === workspaceOf(from)) return bridge;
        }
        return null;
    },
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

/**
 * What leaving a `side` trade at `exit` is worth, signed by the side of the entry the price is on, not by
 * the line that holds it: a stop loss moved past break-even reads as a profit. Null at the entry itself,
 * or when nothing sizes the trade.
 */
export function exitText(side: TicketSide, entry: number, exit: number, lots: number, tickSize: number, tickValueProfit: number, tickValueLoss: number): string | null {
    const gain = (exit - entry) * (side === 'buy' ? 1 : -1);
    const amount = estimate(gain, lots, tickSize, gain > 0 ? tickValueProfit : tickValueLoss);
    return amount > 0 ? `${gain > 0 ? '+' : '−'}${money(amount)}` : null;
}

/** Which pending type a price makes, given the market: a buy below the ask is a limit, above it a stop. */
export function kindFor(side: TicketSide, price: number, bid: number, ask: number): TicketKind {
    return side === 'buy' ? (price < ask ? 'limit' : 'stop') : (price > bid ? 'limit' : 'stop');
}

/** The change a dragged entry line asks for: an order waiting at `price`, or, let go `near` the market, a market order. */
export function entryEdit(side: TicketSide, price: number, bid: number, ask: number, near: boolean): TicketEdit {
    return near ? { kind: 'market' } : { price, kind: kindFor(side, price, bid, ask) };
}

/** A stop loss or take profit carried to the other side of the entry, at the same distance, when the
 *  ticket changes direction: a stop under a buy entered at `from` becomes a stop over a sell entered at `to`. */
export function mirrorExit(exit: number, from: number, to: number, digits: number): number {
    return Number((to - (exit - from)).toFixed(digits));
}

/** Where a pending order starts when the ticket switches to it: a limit, a touch inside the market. */
export function pendingSeed(side: TicketSide, bid: number, ask: number, digits: number, tickSize: number): number {
    const market = side === 'buy' ? ask : bid;
    if (!(market > 0)) return 0;
    const away = Math.max(tickSize * 50, market * 0.001);
    return Number((side === 'buy' ? market - away : market + away).toFixed(digits));
}

const fixed = (v: number, digits: number): string => v.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const money = (v: number): string => v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/** The text of the lines' tags for `view`: entry-row type, and the signed estimate on a TP / SL tag. */
export function describeTicket(view: TicketView): { type: string; lots: string; profit: string | null; loss: string | null } {
    const worth = (exit: number): string | null => (exit > 0 ? (exitText(view.side, view.entry, exit, view.lots, view.tickSize, view.tickValueProfit, view.tickValueLoss) ?? money(0)) : null);
    const profit = worth(view.tp);
    const loss = worth(view.sl);
    return {
        type: view.kind === 'market' ? 'Market' : view.kind === 'limit' ? 'Limit' : 'Stop',
        lots: view.lots > 0 ? String(view.lots) : '—',
        profit,
        loss,
    };
}

export { fixed as formatPrice };
