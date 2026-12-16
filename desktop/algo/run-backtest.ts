import { servedSymbol } from '../indicators/symbol-alias';
import type { InputSchema, InputValue, OHLCV } from '../../src/plugin';
import type { DataControl } from '../../src/core/DataControl';
import { timeframeToMs } from '../../src/data/timeframe';
import { fallbackSpec, type createScriptRunner, type SpecLookup } from '../indicators/script/engine';
import { comparisonKeys, loadComparisons } from '../indicators/script/comparison';
import type { ComparisonBars } from '../indicators/script/runtime';
import { runBacktest, type BacktestResult } from './backtest';
import { backtestReport, type BacktestReport } from './backtest-report';
import { strategyProps, type StrategyProps } from './properties';

/** Bars loaded before the range so the script's averages and levels are settled when trading starts. */
export const WARM_UP_BARS = 300;
/** Loaded bars are used again for this long when only the strategy or its properties change. */
export const BARS_FRESH_MS = 5 * 60_000;

export interface BarCache {
    key: string;
    at: number;
    list: OHLCV[];
    /** The other symbols the last run compared against, for the same range. */
    comparisons?: { key: string; bars: ComparisonBars };
}

const isoDay = (t: number): string => new Date(t).toISOString().slice(0, 10);
const shortDate = (t: number): string => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

export interface BacktestOptions {
    source: string;
    data: DataControl;
    symbol: string;
    timeframe: string;
    from: number;
    to: number;
    inputs: Record<string, InputValue>;
    propValues: Record<string, InputValue>;
    runner: ReturnType<typeof createScriptRunner>;
    specOf?: SpecLookup;
    cache?: { current: BarCache | null };
    /** Names the script in the "not a strategy" message. */
    name?: string;
}

export interface LoadedBars {
    /** The bars from the warm-up start to `to`. */
    loaded: OHLCV[];
    /** How many of them fall in `from`..`to`. */
    traded: number;
    comparisons?: ComparisonBars;
    /** The symbol as this account names it, which may differ from the one asked for. */
    symbol: string;
}

/**
 * Load a strategy's bars (warm-up included) and the other symbols it compares against.
 * `inputsOf` reads the script's input list; it runs only for a script that calls symbolBars().
 */
export async function loadStrategyBars(
    o: Pick<BacktestOptions, 'source' | 'data' | 'symbol' | 'timeframe' | 'from' | 'to' | 'inputs' | 'cache'>,
    inputsOf: () => Promise<readonly InputSchema[]>,
): Promise<LoadedBars> {
    const { timeframe: tf, from, to } = o;
    const symbol = servedSymbol(o.data, o.symbol) ?? o.symbol;
    const resolved = o.data.resolve(symbol);
    const provider = resolved && o.data.providerInstance(resolved.provider);
    if (!resolved || !provider) throw new Error(`No data provider serves ${symbol}.`);
    const step = timeframeToMs(tf) || 60_000;
    const key = `${symbol}|${tf}|${isoDay(from)}|${isoDay(to)}`;
    let cached = o.cache?.current ?? null;
    if (!cached || cached.key !== key || Date.now() - cached.at > BARS_FRESH_MS) {
        const list = (await provider.getBars(resolved.ticker, tf, { from: from - WARM_UP_BARS * step, to })).filter((b) => b.time <= to);
        cached = { key, at: Date.now(), list };
        if (o.cache) o.cache.current = cached;
    }
    const loaded = cached.list;
    const traded = loaded.filter((b) => b.time >= from).length;
    if (!traded) throw new Error(`No ${symbol} bars between ${shortDate(from)} and ${shortDate(to)}.`);
    // Only a script that calls symbolBars() reads other symbols: the rest skip reading the inputs first.
    const keys = /\bsymbolBars\b/.test(o.source) ? comparisonKeys(await inputsOf(), o.inputs) : [];
    if (!keys.length) return { loaded, traded, symbol };
    const cmpKey = keys.join(',');
    if (cached.comparisons?.key !== cmpKey) {
        const fetch = async (sym: string): Promise<OHLCV[]> => {
            const served = servedSymbol(o.data, sym);
            const r = served ? o.data.resolve(served) : null;
            const p = r && o.data.providerInstance(r.provider);
            if (!r || !p) throw new Error(`No data provider serves ${sym}.`);
            return (await p.getBars(r.ticker, tf, { from: from - WARM_UP_BARS * step, to })).filter((b) => b.time <= to);
        };
        cached.comparisons = { key: cmpKey, bars: await loadComparisons(keys, symbol, fetch) };
    }
    return { loaded, traded, comparisons: cached.comparisons.bars, symbol };
}

/** Load the bars (warm-up included), run the script and trade its target over `from`..`to`. */
export async function backtestStrategy(o: BacktestOptions): Promise<{ result: BacktestResult; props: StrategyProps; report: BacktestReport; bars: number; first: number }> {
    const { from } = o;
    const { loaded, traded, comparisons, symbol } = await loadStrategyBars(o, async () => (await o.runner.run(o.source, [], {}, true)).inputs);
    const out = await o.runner.run(o.source, loaded, o.inputs, false, comparisons);
    if (!out.target || !out.strategy) throw new Error(`${o.name || 'This script'} is not a strategy: it never calls target().`);
    const spec = (await o.specOf?.(symbol).catch(() => undefined)) ?? fallbackSpec(symbol, loaded);
    const props = strategyProps(o.propValues, out.strategy.volume);
    const result = runBacktest(loaded, out.target, { spec, props, start: from });
    return { result, props, report: backtestReport(result, props.capital, symbol), bars: traded, first: Math.max(from, loaded[0]!.time) };
}
