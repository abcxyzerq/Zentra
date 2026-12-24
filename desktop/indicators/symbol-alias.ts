// Brokers name the same market differently (NAS100, US100, USTEC) and add suffixes of their own
// (XAUUSDc, XAUUSD.r), so a symbol saved on one account names nothing on another.

/** Names of one market at different brokers. */
const GROUPS: ReadonlyArray<readonly string[]> = [
    ['NAS100', 'US100', 'USTEC', 'USTECH', 'NDX100', 'NQ100'],
    ['SP500', 'US500', 'SPX500'],
    ['US30', 'DJ30', 'WS30', 'DJI30', 'DOW30'],
    ['GER40', 'DE40', 'DAX40', 'GER30', 'DE30'],
    ['UK100', 'FTSE100'],
    ['JPN225', 'JP225', 'NIKKEI225'],
    ['XTIUSD', 'USOIL', 'WTI'],
    ['XBRUSD', 'UKOIL', 'BRENT'],
];
const NAMES = GROUPS.flatMap((g, i) => g.map((name) => [name, `#${i}#`] as const)).sort((a, b) => b[0].length - a[0].length);

/** The ticker without its provider prefix or a separated suffix (`.r`, `-ecn`), upper case, with a known market name replaced by its group. */
function key(symbol: string): string {
    const upper = symbol.replace(/^[^:]*:/, '').replace(/[._-][^._-]*$/, '').toUpperCase();
    for (const [name, group] of NAMES) {
        const at = upper.indexOf(name);
        if (at >= 0) return upper.slice(0, at) + group + upper.slice(at + name.length);
    }
    return upper;
}

/**
 * The listed ticker that names the same market as `symbol`: the same ticker in any case, else one
 * that contains it or is contained in it once broker names are matched up, the closest in length
 * first. Null when none does.
 */
export function equivalentTicker(symbol: string, listed: readonly string[]): string | null {
    const want = key(symbol);
    let best: string | null = null;
    let bestGap = Infinity;
    for (const t of listed) {
        const k = key(t);
        if (k === want) return t;
        if (!k.includes(want) && !want.includes(k)) continue;
        const gap = Math.abs(k.length - want.length);
        if (gap < bestGap) {
            best = t;
            bestGap = gap;
        }
    }
    return best;
}

interface SymbolSource {
    resolve(symbol: string): { provider: string; ticker: string } | null;
    symbols(provider?: string): ReadonlyArray<{ ticker: string }>;
}

/**
 * `symbol` as the account names it now: unchanged when a provider serves it, else the listed
 * equivalent with the same provider prefix. Null when nothing serves it.
 */
export function servedSymbol(data: SymbolSource, symbol: string): string | null {
    const prefix = /^[^:]*:/.exec(symbol)?.[0] ?? '';
    const listed = data.symbols(prefix ? prefix.slice(0, -1) : undefined).map((d) => d.ticker);
    const resolved = data.resolve(symbol);
    // A provider prefix resolves any ticker, listed or not: only the account's list says it is served.
    if (resolved && (!listed.length || listed.some((t) => t.toUpperCase() === resolved.ticker.toUpperCase()))) return symbol;
    const found = equivalentTicker(symbol, listed);
    return found && data.resolve(prefix + found) ? prefix + found : null;
}
