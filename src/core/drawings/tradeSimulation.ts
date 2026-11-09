/** The bar fields the simulation reads. */
export interface SimBar {
    time: number;
    high: number;
    low: number;
    close: number;
}

/** How a simulated trade went: filled on `entryTime`, left on `exitTime` at `exitPrice`. */
export interface TradeSimulation {
    entryTime: number;
    exitTime: number;
    exitPrice: number;
    /** `TP` / `SL` when a level was hit, `OPEN` when the range ended first (the exit is the last close). */
    reason: 'TP' | 'SL' | 'OPEN';
    /** The exit is on the profitable side of the entry. */
    win: boolean;
}

/**
 * Replays a position over the bars of its time range.
 *
 * The fill is the first bar whose range holds the entry. The exit is searched from the NEXT bar on
 * (the fill bar itself is never checked against TP / SL), and a bar that touches both levels counts as
 * the stop loss — the bars say nothing about which came first, so the pessimistic reading wins.
 * With neither level hit, the trade is still open at the last bar's close. `null` when nothing fills.
 */
export function simulateTrade(side: 'long' | 'short', entry: number, tp: number, sl: number, bars: readonly SimBar[]): TradeSimulation | null {
    const long = side === 'long';
    const fill = bars.findIndex((b) => b.low <= entry && entry <= b.high);
    if (fill < 0) return null;
    const entryTime = bars[fill]!.time;
    for (let i = fill + 1; i < bars.length; i += 1) {
        const b = bars[i]!;
        const hitTp = long ? b.high >= tp : b.low <= tp;
        const hitSl = long ? b.low <= sl : b.high >= sl;
        if (hitSl) return { entryTime, exitTime: b.time, exitPrice: sl, reason: 'SL', win: false };
        if (hitTp) return { entryTime, exitTime: b.time, exitPrice: tp, reason: 'TP', win: true };
    }
    const last = bars[bars.length - 1]!;
    return { entryTime, exitTime: last.time, exitPrice: last.close, reason: 'OPEN', win: long ? last.close > entry : last.close < entry };
}
