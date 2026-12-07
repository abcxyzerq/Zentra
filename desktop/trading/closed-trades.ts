import { registerRendererLayer, type RendererLayerArgs } from '../../src/plugin';
import type { Mt5Provider } from '../../src/data/providers/mt5';
import type { Vela } from '../../src/Vela';
import { chartSymbol } from './trade-feed';
import type { TradeRouter } from './trade-route';
import { tradeDisplay } from './trade-display';
import { formatPrice } from '../lib/format';
import { createEmitter } from '../lib/emitter';

// The account's closed trades on the chart: an arrow at every fill, up for a buy and down for a
// sell, labelled with its signed lots and price ("+2 @ 25,997.00"), and a dashed line from each
// entry to its exit, green for a profit and red for a loss.

/** A deal as the Expert Advisor reports it; only what the chart draws. */
export interface Deal {
    position: number;
    time: number;
    type: string;
    entry: string;
    symbol: string;
    volume: number;
    price: number;
    profit: number;
    swap: number;
    commission: number;
    fee: number;
}

export interface Fill {
    time: number;
    price: number;
    side: 'buy' | 'sell';
    volume: number;
}

export interface TradeLink {
    from: Fill;
    to: Fill;
    profit: number;
}

/** `symbol`'s fills, and a link from each position's first entry to each of its exits. */
export function closedTrades(deals: readonly Deal[], symbol: string): { fills: Fill[]; links: TradeLink[] } {
    const sym = symbol.toUpperCase();
    const mine = deals.filter((d) => (d.type === 'buy' || d.type === 'sell') && d.symbol.toUpperCase() === sym);
    const fills = mine.map((d): Fill => ({ time: d.time, price: d.price, side: d.type as 'buy' | 'sell', volume: d.volume }));
    const entries = new Map<number, Fill>();
    const links: TradeLink[] = [];
    mine.forEach((d, i) => {
        if (d.entry === 'in') {
            if (!entries.has(d.position)) entries.set(d.position, fills[i]!);
            return;
        }
        const from = entries.get(d.position);
        if (from) links.push({ from, to: fills[i]!, profit: d.profit + d.swap + d.commission + d.fee });
    });
    return { fills, links };
}

/** A fill's label: its lots signed by side, and its price. */
export const fillLabel = (f: Fill, digits: number): string => `${f.side === 'buy' ? '+' : '-'}${f.volume} @ ${formatPrice(f.price, digits)}`;

/** The account's deals from `from` (epoch ms) on, every page of them. */
export async function loadDeals(provider: Pick<Mt5Provider, 'call'>, from: number): Promise<Deal[]> {
    const out: Deal[] = [];
    for (let offset = 0; ; ) {
        const page = await provider.call<{ total: number; deals: Deal[] }>('deals', { from, offset });
        out.push(...page.deals);
        offset += page.deals.length;
        if (!page.deals.length || offset >= page.total) break;
    }
    return out;
}

const DAY = 86_400_000;
/** The deals of a closed trade are written a moment after the position leaves the snapshot. */
const SETTLE_MS = 1_500;
const BUY = '#2962ff';
const SELL = '#f23645';
const WIN = '#089981';
const LOSS = '#f23645';
const ARROW_ALPHA = 0.45;

/**
 * Draws the closed trades of the terminal's account on every chart of its symbol while
 * **Closed trades on the chart** is on. The deals reload when a position closes or opens, when
 * the account or the number of days changes; a replaying tab shows none.
 */
export function registerClosedTrades(router: TradeRouter, provider: Pick<Mt5Provider, 'call'>, chartOf: (canvas: HTMLCanvasElement) => Vela | undefined): void {
    const repaints = createEmitter();
    let deals: Deal[] = [];
    let loadedFor = '';
    let loading = false;
    let positions = '';
    let timer: ReturnType<typeof setTimeout> | undefined;

    const load = async (key: string, days: number): Promise<void> => {
        if (loading) return;
        loading = true;
        try {
            deals = await loadDeals(provider, Date.now() - days * DAY);
            loadedFor = key;
            repaints.emit();
        } catch {
            // An older Expert Advisor without deals, or the terminal busy: try on the next change.
        } finally {
            loading = false;
        }
    };
    const refresh = (): void => {
        const s = tradeDisplay.get();
        const a = router.live.snapshot?.account;
        if (!s.closedTrades || !a) return;
        void load(`${a.login}@${a.server}|${s.closedTradesDays}`, s.closedTradesDays);
    };
    router.live.on((snap) => {
        const a = snap?.account;
        const key = a ? `${a.login}@${a.server}|${tradeDisplay.get().closedTradesDays}` : '';
        const now = snap ? snap.positions.map((p) => `${p.ticket}:${p.volume}`).join() : positions;
        if (key && key !== loadedFor) refresh();
        else if (now !== positions) {
            clearTimeout(timer);
            timer = setTimeout(refresh, SETTLE_MS);
        }
        positions = now;
    });
    tradeDisplay.on(() => {
        refresh();
        repaints.emit();
    });

    registerRendererLayer({
        id: 'desktop.closed-trades',
        create() {
            let canvas: HTMLCanvasElement | null = null;
            let last: RendererLayerArgs | null = null;
            let off = (): void => {};
            const draw = (): void => {
                const g = canvas?.getContext('2d');
                if (!canvas || !g || !last) return;
                g.setTransform(1, 0, 0, 1, 0, 0);
                g.clearRect(0, 0, canvas.width, canvas.height);
                const chart = chartOf(canvas);
                if (!chart || !tradeDisplay.get().closedTrades || router.feedFor(canvas) !== router.live) return;
                const symbol = chartSymbol(chart);
                const { fills, links } = closedTrades(deals, symbol);
                if (!fills.length) return;
                const { coords: c, scale, bounds, theme } = last;
                const digits = router.live.specOf(symbol)?.digits ?? 2;
                const half = c.pxPerBar() / 2;
                const xOf = (t: number): number => c.logicalToX(Math.floor(c.timeToLogical(t))) + half;
                const yOf = (p: number): number => c.priceToY(p, scale, bounds);
                const dpr = c.dpr || 1;
                g.setTransform(dpr, 0, 0, dpr, 0, 0);
                g.save();
                g.beginPath();
                g.rect(0, bounds.top, c.width, bounds.height);
                g.clip();
                g.lineWidth = 1;
                g.setLineDash([4, 3]);
                for (const l of links) {
                    g.strokeStyle = l.profit >= 0 ? WIN : LOSS;
                    g.beginPath();
                    g.moveTo(xOf(l.from.time), yOf(l.from.price));
                    g.lineTo(xOf(l.to.time), yOf(l.to.price));
                    g.stroke();
                }
                g.setLineDash([]);
                g.font = `11px ${theme.fontFamily}`;
                g.textAlign = 'center';
                for (const f of fills) {
                    const x = xOf(f.time);
                    const y = yOf(f.price);
                    if (x < -100 || x > c.width + 100) continue;
                    const up = f.side === 'buy';
                    const dir = up ? 1 : -1;
                    // An arrow whose tip touches the fill price from below (buy) or above (sell).
                    g.fillStyle = up ? BUY : SELL;
                    // Faint, so the arrows never hide the candles they sit on.
                    g.globalAlpha = ARROW_ALPHA;
                    g.beginPath();
                    g.moveTo(x, y + dir * 2);
                    g.lineTo(x - 5, y + dir * 8);
                    g.lineTo(x - 2, y + dir * 8);
                    g.lineTo(x - 2, y + dir * 16);
                    g.lineTo(x + 2, y + dir * 16);
                    g.lineTo(x + 2, y + dir * 8);
                    g.lineTo(x + 5, y + dir * 8);
                    g.closePath();
                    g.fill();
                    g.globalAlpha = 1;
                    g.fillStyle = theme.textColor;
                    g.textBaseline = up ? 'top' : 'bottom';
                    g.fillText(fillLabel(f, digits), x, y + dir * 20);
                }
                g.restore();
            };
            return {
                mount(c) {
                    canvas = c;
                    off = repaints.on(draw);
                },
                destroy() {
                    off();
                },
                render(args) {
                    last = args;
                    draw();
                },
            };
        },
    });
}
