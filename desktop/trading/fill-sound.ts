import type { Mt5Position, Mt5Snapshot } from '../../src/data/providers/mt5';
import type { TradeFeed } from './trade-feed';
import type { TradeRouter } from './trade-route';
import { tradeDisplay } from './trade-display';
import { playSound, preloadSound } from './sounds';

/** What filled: an entry, or an exit at the take profit or the stop loss. */
export type FillKind = 'entry' | 'tp' | 'sl';

/**
 * Which level a closed position left at: the take profit or stop loss the price stood nearer
 * to than to the entry, or, for a close by hand far from both, the side its profit was on.
 */
function exitKind(p: Mt5Position): 'tp' | 'sl' {
    const away = Math.abs(p.current - p.price);
    const toTp = p.tp > 0 ? Math.abs(p.current - p.tp) : Infinity;
    const toSl = p.sl > 0 ? Math.abs(p.current - p.sl) : Infinity;
    if (Math.min(toTp, toSl) <= away) return toTp < toSl ? 'tp' : 'sl';
    return p.profit >= 0 ? 'tp' : 'sl';
}

/**
 * What filled between two snapshots of the same account: a position opened or grew (an entry:
 * a market order, or a pending order that triggered), or closed or shrank (an exit, read
 * from the position as last seen). Several at once sound the most telling one: a stop loss,
 * then a take profit, then an entry. A missing snapshot or another account is a reconnect or
 * a login, not a fill.
 */
export function fillKind(prev: Mt5Snapshot | null, next: Mt5Snapshot | null): FillKind | null {
    if (!prev || !next) return null;
    if (prev.account.login !== next.account.login || prev.account.server !== next.account.server) return null;
    const after = new Map(next.positions.map((p) => [p.ticket, p.volume]));
    let exit: 'tp' | 'sl' | null = null;
    for (const p of prev.positions) {
        const volume = after.get(p.ticket);
        if (volume !== undefined && volume >= p.volume) continue;
        if (exitKind(p) === 'sl') return 'sl';
        exit = 'tp';
    }
    if (exit) return exit;
    const before = new Map(prev.positions.map((p) => [p.ticket, p.volume]));
    return next.positions.some((p) => p.volume > (before.get(p.ticket) ?? 0)) ? 'entry' : null;
}

/** Plays the sound chosen for each kind of fill, while the execution sound is on: on the
 *  terminal's account, and on the demo account of every tab that replays. */
export function registerFillSound(router: TradeRouter): void {
    const preload = (): void => {
        const s = tradeDisplay.get();
        if (s.sound) for (const id of [s.entrySound, s.tpSound, s.slSound]) void preloadSound(id);
    };
    preload();
    tradeDisplay.on(preload);
    // Each feed against its own last snapshot: a new replay session is a new feed, so its empty start is no fill.
    const last = new WeakMap<TradeFeed, Mt5Snapshot>();
    const check = (): void => {
        const s = tradeDisplay.get();
        for (const feed of router.feeds()) {
            const next = feed.snapshot;
            const kind = fillKind(last.get(feed) ?? null, next);
            // Keep the last known positions through a dropped snapshot, so a fill during a reconnect still sounds.
            if (next) last.set(feed, next);
            // The webview may refuse to play before the user's first click; a fill then stays silent.
            if (kind && s.sound) playSound(kind === 'entry' ? s.entrySound : kind === 'tp' ? s.tpSound : s.slSound, s.volume);
        }
    };
    check();
    router.on(check);
}
