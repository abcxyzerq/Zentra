/// <reference types="vite/client" />
import type { Mt5Snapshot } from '../src/data/providers/mt5';
import type { TradeFeed } from './trading';
import fillSoundUrl from '../Order_Filled.mp3?url';

/**
 * Whether a trade filled between two snapshots of the same account: a position opened (a
 * market order, or a pending order that triggered), closed (take profit, stop loss, or a
 * close) or changed volume (a partial fill or close). A missing snapshot or another account
 * is a reconnect or a login, not a fill.
 */
export function positionsChanged(prev: Mt5Snapshot | null, next: Mt5Snapshot | null): boolean {
    if (!prev || !next) return false;
    if (prev.account.login !== next.account.login || prev.account.server !== next.account.server) return false;
    if (prev.positions.length !== next.positions.length) return true;
    const before = new Map(prev.positions.map((p) => [p.ticket, p.volume]));
    return next.positions.some((p) => before.get(p.ticket) !== p.volume);
}

/** Plays the order-filled sound whenever {@link positionsChanged} says a trade filled. */
export function registerFillSound(feed: TradeFeed): void {
    const audio = new Audio(fillSoundUrl);
    audio.preload = 'auto';
    let prev = feed.snapshot;
    feed.on((next) => {
        if (positionsChanged(prev, next)) {
            audio.currentTime = 0;
            // The webview may refuse to play before the user's first click; a fill then stays silent.
            void audio.play().catch(() => {});
        }
        // Keep the last known positions through a dropped snapshot, so a fill during a reconnect still sounds.
        if (next) prev = next;
    });
}
