// Loads the other symbols a script compares against (its symbol inputs), for the worker to line up.
import type { InputSchema, InputValue, OHLCV } from '../../../src/plugin';
import { pairedSymbol } from '../pairs';
import type { ComparisonBars } from './runtime';

/** The values of a script's symbol inputs, each once; '' asks for the chart symbol's usual pair. */
export function comparisonKeys(schema: readonly InputSchema[], values: Record<string, InputValue>): string[] {
    return [...new Set(schema.filter((i) => i.type === 'symbol').map((i) => String(values[i.key] ?? i.defval ?? '')))];
}

/**
 * Loads each key's bars through `fetch`. A key with no symbol to read ('' on a symbol without a
 * usual pair) is left out: the script reports it when it asks for it.
 */
export async function loadComparisons(keys: readonly string[], chartSymbol: string, fetch: (symbol: string) => Promise<OHLCV[]>): Promise<ComparisonBars> {
    const out: ComparisonBars = {};
    await Promise.all(
        keys.map(async (key) => {
            const symbol = key || pairedSymbol(chartSymbol);
            if (symbol) out[key] = { symbol, bars: await fetch(symbol) };
        }),
    );
    return out;
}

/** Tells cached bar sets apart when their comparison symbols differ. */
export function comparisonTag(comparisons: ComparisonBars): string {
    const list = Object.entries(comparisons).map(([k, c]) => `${k}=${c.symbol}`);
    return list.length ? `|${list.sort().join(',')}` : '';
}
