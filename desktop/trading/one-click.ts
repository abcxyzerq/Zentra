import { registerLegendStrip, type LegendStripItem } from '../../src/plugin';
import type { Vela } from '../../src/Vela';
import { chartSymbol } from './trade-feed';
import { formatPrice } from '../lib/format';
import { ticket, type TicketSide } from './ticket';
import type { TradeRouter } from './trade-route';
import { tradeDisplay } from './trade-display';

// Fixed, not the theme's up/down tokens: those follow the candle colors, which may be black or white.
const SELL_COLOR = '#f23645';
const BUY_COLOR = '#2962ff';

/**
 * One-click trading under each chart's symbol: Sell at the bid and Buy at the ask, around the
 * size the Trade panel sizes by. A click opens a fresh market ticket on that chart — entry, stop
 * loss and take profit lines to drag — without opening the panel; the order goes out from the
 * entry line's own Buy / Sell, with its confirming second press. The size field edits the
 * panel's current sizing (a risk %, an amount, or lots), which the panel keeps across restarts.
 */
export function registerOneClick(router: TradeRouter): () => void {
    return registerLegendStrip({
        id: 'desktop.one-click',
        items(ctx, chart): LegendStripItem[] | null {
            // A chart only shown, such as one on the Strategies canvas, trades nothing.
            if (!tradeDisplay.get().oneClick || ctx.host.closest('[data-chart-only]')) return null;
            const symbol = chartSymbol(chart);
            const feed = router.feedFor(ctx.host);
            const bridge = ticket.current(ctx.host);
            if (!symbol || !feed.snapshot || !bridge) return null;
            const spec = feed.specOf(symbol);
            const sizing = bridge.sizing();
            const quote = (v: number | undefined): string => (spec && v ? formatPrice(v, spec.digits) : '—');
            const side = (s: TicketSide): LegendStripItem => ({
                type: 'button',
                id: s,
                label: s === 'buy' ? 'Buy' : 'Sell',
                value: quote(s === 'buy' ? spec?.ask : spec?.bid),
                color: s === 'buy' ? BUY_COLOR : SELL_COLOR,
                disabled: !spec,
                tooltip: `${s === 'buy' ? 'Buy' : 'Sell'} ${symbol}: place the stop loss and take profit on the chart, then send from the entry line`,
                run: (c) => ticket.current(c.host)?.start(s),
            });
            return [
                side('sell'),
                {
                    type: 'number',
                    id: 'size',
                    value: sizing.value,
                    unit: sizing.unit,
                    // The spread in points, the smallest price step the symbol quotes.
                    ...(spec ? { caption: String(Math.round((spec.ask - spec.bid) * 10 ** spec.digits)) } : {}),
                    tooltip: sizing.mode === 'lots' ? 'Order size in lots' : sizing.mode === 'risk-percent' ? 'Risk per trade, % of the balance' : 'Risk per trade, in the account currency',
                    step: sizing.mode === 'lots' ? spec?.volumeStep ?? 0.01 : sizing.mode === 'risk-percent' ? 0.1 : 1,
                    onChange: (c, _chart, value) => ticket.current(c.host)?.setSize(value),
                },
                side('buy'),
            ];
        },
        subscribe(_ctx, chart: Vela, changed) {
            // Every chart quotes its own symbol, whichever chart the Trade panel follows.
            let unwatch = watch(router, chartSymbol(chart));
            const offs = [
                router.on(changed),
                ticket.on(changed),
                tradeDisplay.on(changed),
                chart.on('market:changed', () => {
                    unwatch();
                    unwatch = watch(router, chartSymbol(chart));
                    changed();
                }),
            ];
            return () => {
                unwatch();
                for (const off of offs) off();
            };
        },
    });
}

const watch = (router: TradeRouter, symbol: string): (() => void) => (symbol ? router.live.watch(symbol) : () => {});
