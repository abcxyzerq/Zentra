// Kept apart from the SMT indicator so the script engine can read it without loading the indicator.

/** Usual correlated pairs, matched inside the chart ticker so a broker suffix carries over. */
const PAIRS: ReadonlyArray<readonly [string, string]> = [
    ['NAS100', 'SP500'],
    ['SP500', 'NAS100'],
    ['US100', 'US500'],
    ['US500', 'US100'],
    ['US30', 'SP500'],
    ['USTEC', 'US500'],
    ['SPX500', 'US100'],
    ['XAUUSD', 'XAGUSD'],
    ['XAGUSD', 'XAUUSD'],
    ['EURUSD', 'GBPUSD'],
    ['GBPUSD', 'EURUSD'],
    ['BTC', 'ETH'],
    ['ETH', 'BTC'],
];

/** The usual comparison symbol of a ticker (`NAS100.r` → `SP500.r`), or null when it has none. */
export function pairedSymbol(ticker: string): string | null {
    const upper = ticker.toUpperCase();
    for (const [from, to] of PAIRS) {
        const at = upper.indexOf(from);
        if (at >= 0) return ticker.slice(0, at) + to + ticker.slice(at + from.length);
    }
    return null;
}
