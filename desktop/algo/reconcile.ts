/**
 * How a strategy's wanted position becomes trades. The backtest applies these actions to its
 * demo account; the ZentraAlgo EA follows the same rules on the real account, so a strategy
 * trades the same way in both.
 */
import type { ScriptTarget } from '../indicators/script/runtime';

export type Side = 'long' | 'short';

/** The strategy's open position, or null when it is flat. Prices of 0 mean no SL or TP. */
export interface Holding {
    side: Side;
    volume: number;
    sl: number;
    tp: number;
}

/** What the strategy wants after a bar's close. */
export interface Want {
    side: Side | 'flat';
    volume: number;
    sl: number;
    tp: number;
    /** The bar of the signal that chose this wish (-1 before any signal). */
    since: number;
}

export type Action = { kind: 'close' } | { kind: 'open'; side: Side; volume: number; sl: number; tp: number } | { kind: 'modify'; sl: number; tp: number };

/**
 * The wish at bar `i`: the side of the last non-null signal up to `i`, and that bar's SL and TP,
 * so a trailing stop moves bar by bar (null keeps the previous level). The volume is the one of the bar the side was chosen on:
 * a position is sized when it opens, never resized while held.
 */
export function wantAt(target: ScriptTarget, i: number, prev: Want | null): Want {
    const signal = target.signal[i];
    const side: Want['side'] = signal == null ? (prev?.side ?? 'flat') : signal > 0 ? 'long' : signal < 0 ? 'short' : 'flat';
    const held = side === prev?.side;
    const volume = held ? prev.volume : (target.volume[i] ?? 0);
    // A null stop keeps the one already wished for this side; a new side starts without one.
    return { side, volume, sl: target.sl[i] ?? (held ? prev.sl : 0), tp: target.tp[i] ?? (held ? prev.tp : 0), since: signal == null ? (prev?.since ?? -1) : i };
}

/**
 * Whether the position a signal opened has closed since (its stop, its target, or by hand):
 * then the strategy stays flat until its next signal instead of opening it again. `filled` is
 * the `since` of the last wish that held a position.
 */
export const spent = (current: Holding | null, want: Want, filled: number | null): boolean => !current && want.side !== 'flat' && want.since === filled;

/** Two prices match when they are closer than half a tick. */
export const samePrice = (a: number, b: number, tick: number): boolean => Math.abs(a - b) < tick / 2;

/**
 * The actions that turn `current` into `want`, in order. Resending the same wish must return
 * no actions: the EA receives it again after every reconnect.
 */
export function plan(current: Holding | null, want: Want, tick: number): Action[] {
    if (want.side === 'flat') return current ? [{ kind: 'close' }] : [];
    const open: Action = { kind: 'open', side: want.side, volume: want.volume, sl: want.sl, tp: want.tp };
    if (!current) return want.volume > 0 ? [open] : [];
    if (current.side !== want.side) return want.volume > 0 ? [{ kind: 'close' }, open] : [{ kind: 'close' }];
    // Same side: the size was set at entry; only the stops follow the strategy.
    if (samePrice(current.sl, want.sl, tick) && samePrice(current.tp, want.tp, tick)) return [];
    return [{ kind: 'modify', sl: want.sl, tp: want.tp }];
}
