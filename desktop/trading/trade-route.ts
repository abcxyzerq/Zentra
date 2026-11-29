import type { Mt5Snapshot, Mt5SymbolSpec, Mt5TradeResult } from '../../src/data/providers/mt5';
import type { PaperAccount } from '../replay/paper';
import type { TradeFeed } from './trade-feed';
import { createEmitter } from '../lib/emitter';

/**
 * Which account each tab trades on: the terminal's, unless the tab replays, when its Trade
 * panel and order lines trade on the replay's demo account instead. A tab is its workspace
 * root (`.vela-workspace`); any element inside it finds its tab.
 */
export interface TradeRouter {
    readonly live: TradeFeed;
    feedFor(el: Element | null | undefined): TradeFeed;
    /** Route `host`'s tab to `feed`, or back to the terminal with null. */
    setPaper(host: Element, feed: TradeFeed | null): void;
    /** Any account changed, or a tab changed accounts. */
    on(cb: () => void): () => void;
    /** A feed that always answers for `el`'s tab, whichever account it trades on now. */
    routed(el: Element): TradeFeed;
    /** The terminal's feed, then every replaying tab's. */
    feeds(): TradeFeed[];
}

const tabOf = (el: Element | null | undefined): Element | null => el?.closest('.vela-workspace') ?? null;

export function createTradeRouter(live: TradeFeed): TradeRouter {
    const papers = new Map<Element, { feed: TradeFeed; off: () => void }>();
    const changes = createEmitter();
    const emit = changes.emit;
    live.on(emit);
    const feedFor = (el: Element | null | undefined): TradeFeed => {
        const tab = tabOf(el);
        return (tab && papers.get(tab)?.feed) ?? live;
    };
    return {
        live,
        feedFor,
        setPaper(host, feed) {
            const tab = tabOf(host) ?? host;
            papers.get(tab)?.off();
            papers.delete(tab);
            if (feed) papers.set(tab, { feed, off: feed.on(emit) });
            emit();
        },
        on: changes.on,
        feeds: () => [live, ...[...papers.values()].map((p) => p.feed)],
        routed(el) {
            return {
                get trading() {
                    return feedFor(el).trading;
                },
                get snapshot() {
                    return feedFor(el).snapshot;
                },
                watch: (symbol) => live.watch(symbol),
                specOf: (symbol) => feedFor(el).specOf(symbol),
                refresh: () => feedFor(el).refresh(),
                on: (cb) => changes.on(() => cb(feedFor(el).snapshot)),
            };
        },
    };
}

/** A trade feed over a replay's demo account. Symbol details (tick value, volume limits, spread)
 *  come from the terminal, prices from the replayed bars. `spreadOf` sets a symbol's spread
 *  (price units) in place of the terminal's current one, which widens out of trading hours. */
export function createPaperFeed(
    account: PaperAccount,
    live: TradeFeed,
    spreadOf: (symbol: string, digits: number) => number | undefined = () => undefined,
): TradeFeed & { changed(): void } {
    const changes = createEmitter<[Mt5Snapshot | null]>();
    let snapshot = account.snapshot();
    const changed = (): void => {
        snapshot = account.snapshot();
        changes.emit(snapshot);
    };
    /** The terminal's details of `symbol`, kept on the account, with the replay's prices. */
    const specOf = (symbol: string): Mt5SymbolSpec | undefined => {
        const s = live.specOf(symbol);
        if (s) account.setSpec({ ...s, spread: spreadOf(symbol, s.digits) ?? Math.max(0, s.ask - s.bid) });
        const q = account.quote(symbol);
        return s && q ? { ...s, bid: q.bid, ask: q.ask } : undefined;
    };
    const run = (op: () => Mt5TradeResult): Promise<Mt5TradeResult> => {
        try {
            const result = op();
            changed();
            return Promise.resolve(result);
        } catch (err) {
            changed();
            return Promise.reject(err instanceof Error ? err : new Error(String(err)));
        }
    };
    return {
        trading: {
            placeOrder: (req) =>
                run(() => {
                    specOf(req.symbol); // the latest details reach the account before it sizes the margin
                    return account.place(req);
                }),
            closePosition: (ticket) => run(() => account.closePosition(ticket)),
            cancelOrder: (ticket) => run(() => account.cancelOrder(ticket)),
            modifyPosition: (ticket, sl, tp) => run(() => account.modifyPosition(ticket, sl, tp)),
            modifyOrder: (ticket, price, sl, tp) => run(() => account.modifyOrder(ticket, price, sl, tp)),
        },
        get snapshot() {
            return snapshot;
        },
        watch: (symbol) => live.watch(symbol),
        specOf,
        refresh: changed,
        changed,
        on: changes.on,
    };
}
