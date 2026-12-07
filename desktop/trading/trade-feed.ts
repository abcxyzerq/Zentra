import { Mt5Trading, type Mt5Provider, type Mt5Snapshot, type Mt5SymbolSpec } from '../../src/data/providers/mt5';
import type { Vela } from '../../src/Vela';
import type { ToastNotice } from '../../src/plugin';
import { createEmitter } from '../lib/emitter';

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
    const changes = createEmitter<[Mt5Snapshot | null]>();
    let snapshot: Mt5Snapshot | null = null;
    /** Watched symbols by upper-case name: their name as asked for, and how many watch them. */
    const watched = new Map<string, { name: string; count: number }>();
    const specs = new Map<string, { spec: Mt5SymbolSpec; at: number }>();
    let busy = false;
    /** A refresh asked for while one was in flight: run it after, so a change just made shows. */
    let again = false;
    const emit = (next: Mt5Snapshot | null): void => {
        snapshot = next;
        changes.emit(next);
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
        on: changes.on,
    };
}

/** A trade's in-app notice: `title` and the symbol, then the side and lots, and the price when there is one. */
export function tradeNotice(title: string, symbol: string, side: 'buy' | 'sell', volume: number, price?: string): ToastNotice {
    const tag = { text: `${side === 'buy' ? 'Buy' : 'Sell'} ${volume}`, side };
    return price ? { title, symbol, tag, detail: `at ${price}` } : { title, symbol, tag };
}

/** The MetaTrader 5 symbol a chart shows (its provider prefix stripped). */
export function chartSymbol(chart: Vela): string {
    const symbol = chart.market.symbol ?? '';
    return chart.data.resolve(symbol)?.ticker ?? symbol.replace(/^[^:]*:/, '');
}
