/**
 * Pure filtering, ranking, and aggregation helpers for multi-symbol, multi-timeframe, and
 * parameter-sweep backtest runs.
 */
import { rankRuns, type RankBy, type RunFigures } from './sweep';

export interface FilterableSweepRun {
    symbol: string;
    timeframe: string;
    figures: RunFigures;
}

export interface SweepFilterState {
    /** Selected symbols (empty = all symbols). */
    symbols: string[];
    /** Selected timeframes (empty = all timeframes). */
    timeframes: string[];
    minTrades: number | null;
    maxTrades: number | null;
    minProfitFactor: number | null;
    /** Minimum win rate in percent (0..100). */
    minWinRatePct: number | null;
    /** Maximum drawdown in account currency (>= 0). */
    maxDrawdown: number | null;
    profitableOnly: boolean;
    rankBy: RankBy;
    /** Maximum rows to display (0 or Infinity = all). */
    limit: number;
}

export function defaultSweepFilter(rankBy: RankBy = 'net'): SweepFilterState {
    return {
        symbols: [],
        timeframes: [],
        minTrades: null,
        maxTrades: null,
        minProfitFactor: null,
        minWinRatePct: null,
        maxDrawdown: null,
        profitableOnly: false,
        rankBy,
        limit: 100,
    };
}

export function countActiveFilters(f: SweepFilterState): number {
    let n = 0;
    if (f.symbols.length > 0) n += 1;
    if (f.timeframes.length > 0) n += 1;
    if (f.minTrades !== null) n += 1;
    if (f.maxTrades !== null) n += 1;
    if (f.minProfitFactor !== null) n += 1;
    if (f.minWinRatePct !== null) n += 1;
    if (f.maxDrawdown !== null) n += 1;
    if (f.profitableOnly) n += 1;
    return n;
}

export function filterAndRankSweepRuns<T extends FilterableSweepRun>(
    runs: readonly T[],
    filter: SweepFilterState,
): { matched: T[]; visible: T[] } {
    const symSet = filter.symbols.length ? new Set(filter.symbols.map((s) => s.toUpperCase())) : null;
    const tfSet = filter.timeframes.length ? new Set(filter.timeframes) : null;

    const filtered = runs.filter((r) => {
        const fig = r.figures;
        if (symSet && !symSet.has(r.symbol.toUpperCase())) return false;
        if (tfSet && !tfSet.has(r.timeframe)) return false;
        if (filter.minTrades !== null && fig.trades < filter.minTrades) return false;
        if (filter.maxTrades !== null && fig.trades > filter.maxTrades) return false;
        if (filter.minProfitFactor !== null) {
            const pf = fig.profitFactor ?? (fig.net > 0 && fig.trades > 0 ? Infinity : 0);
            if (pf < filter.minProfitFactor) return false;
        }
        if (filter.minWinRatePct !== null) {
            const wr = fig.winRate === null ? -1 : fig.winRate * 100;
            if (wr < filter.minWinRatePct) return false;
        }
        if (filter.maxDrawdown !== null && fig.maxDrawdown > filter.maxDrawdown) return false;
        if (filter.profitableOnly && fig.net <= 0) return false;
        return true;
    });

    const ranked = rankRuns(filtered, (r) => r.figures, filter.rankBy);
    const visible = filter.limit > 0 && Number.isFinite(filter.limit) ? ranked.slice(0, filter.limit) : ranked;
    return { matched: ranked, visible };
}

/** Pick the top-ranked matching run per symbol, preserving overall rank order. */
export function bestPerSymbol<T extends FilterableSweepRun>(rankedRuns: readonly T[]): T[] {
    const seen = new Set<string>();
    const out: T[] = [];
    for (const r of rankedRuns) {
        const key = r.symbol.toUpperCase();
        if (seen.has(key)) continue;
        seen.add(key);
        out.push(r);
    }
    return out;
}

/** Build a Symbol × Timeframe matrix holding the top-ranked run for each `(symbol, timeframe)` cell. */
export function buildSymbolTimeframeMatrix<T extends FilterableSweepRun>(
    rankedRuns: readonly T[],
    symbols: readonly string[],
    timeframes: readonly string[],
): Map<string, T> {
    const map = new Map<string, T>();
    const allowedSyms = new Set(symbols.map((s) => s.toUpperCase()));
    const allowedTfs = new Set(timeframes);
    for (const r of rankedRuns) {
        const symKey = r.symbol.toUpperCase();
        if (!allowedSyms.has(symKey) || !allowedTfs.has(r.timeframe)) continue;
        const cellKey = `${symKey}|${r.timeframe}`;
        if (!map.has(cellKey)) map.set(cellKey, r);
    }
    return map;
}
