import type { Millis } from './time';

/** A single price bar. `time` is the bar's open time in epoch ms. */
export interface OHLCV {
    time: Millis;
    open: number;
    high: number;
    low: number;
    close: number;
    volume?: number;
}

/**
 * Index of the closed bar in `bars` (sorted by open time, the forming bar last) that opens
 * when `bar` does, or -1: the candle a late final value replaces.
 */
export function closedBarIndex(bars: readonly OHLCV[], bar: OHLCV): number {
    let lo = 0;
    let hi = bars.length - 2;
    while (lo <= hi) {
        const mid = (lo + hi) >> 1;
        const at = bars[mid]!;
        if (at.time === bar.time) return mid;
        if (at.time < bar.time) lo = mid + 1;
        else hi = mid - 1;
    }
    return -1;
}

/** Whether two bars hold the same open time, prices and volume. */
export function sameBarValues(a: OHLCV, b: OHLCV): boolean {
    return a.time === b.time && a.open === b.open && a.high === b.high && a.low === b.low && a.close === b.close && a.volume === b.volume;
}
