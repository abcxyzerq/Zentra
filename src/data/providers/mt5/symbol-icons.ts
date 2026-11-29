import type { SymbolDescriptor } from '../../../core/ports/DataProvider';

// Flags and coins come from public CDNs that serve `Access-Control-Allow-Origin: *`, so a PNG
// export stays untainted; offline, or for a coin the CDN lacks, the initials badge shows instead.
const flag = (country: string): string => `https://cdn.jsdelivr.net/npm/flag-icons@7.6.0/flags/1x1/${country}.svg`;
const coin = (base: string): string => `https://crypto-icons.ledger.com/${encodeURIComponent(base)}.png`;

/** ISO currency → the flag of the country (or union) that issues it. */
const CURRENCY_FLAG: Readonly<Record<string, string>> = {
    USD: 'us', EUR: 'eu', GBP: 'gb', JPY: 'jp', CHF: 'ch', CAD: 'ca', AUD: 'au', NZD: 'nz',
    DKK: 'dk', NOK: 'no', SEK: 'se', PLN: 'pl', CZK: 'cz', HUF: 'hu', TRY: 'tr', ZAR: 'za',
    MXN: 'mx', BRL: 'br', HKD: 'hk', SGD: 'sg', CNH: 'cn', CNY: 'cn', INR: 'in', KRW: 'kr',
    ILS: 'il', RUB: 'ru', THB: 'th', TWD: 'tw', CLP: 'cl', COP: 'co', IDR: 'id', MYR: 'my',
    PHP: 'ph', SAR: 'sa', AED: 'ae',
};

const svg = (body: string): string =>
    `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">${body}</svg>`)}`;

/** A coin bearing a short label: a metal's element symbol, or an index's common ticker. */
const metal = (symbol: string, light: string, dark: string, ink: string, size = 13): string =>
    svg(
        `<defs><linearGradient id="m" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${light}"/><stop offset="1" stop-color="${dark}"/></linearGradient></defs>` +
            `<circle cx="16" cy="16" r="16" fill="url(#m)"/><circle cx="16" cy="16" r="12.5" fill="none" stroke="${ink}" stroke-opacity=".25"/>` +
            `<text x="16" y="${16 + size * 0.38}" text-anchor="middle" font-family="Arial,Helvetica,sans-serif" font-size="${size}" font-weight="700" fill="${ink}">${symbol}</text>`,
    );

/**
 * A stock index's icon, read from the broker's description first, then its ticker. Each US
 * index gets its own drawn coin: they share one home market, so a flag cannot tell them apart.
 * The bare US entry stays last, a fallback for a US index none of the others names.
 */
const INDEX_MARKETS: ReadonlyArray<{ icon: string; words: RegExp; tickers: RegExp }> = [
    { icon: metal('NDX', '#3b82f6', '#1e3a8a', '#ffffff', 10), words: /nasdaq/, tickers: /^(NAS|NDX|NQ|USTEC|US100)/ }, // palette-exempt: the index's own icon art, not a theme color
    { icon: metal('SPX', '#ef4444', '#7f1d1d', '#ffffff', 10), words: /s&p|standard and poor/, tickers: /^(US500|SPX|SP500)/ }, // palette-exempt: the index's own icon art, not a theme color
    { icon: metal('DJI', '#64748b', '#0f172a', '#ffffff', 10), words: /dow jones/, tickers: /^(US30|DJ|WS30)/ }, // palette-exempt: the index's own icon art, not a theme color
    { icon: metal('RUT', '#22c55e', '#14532d', '#ffffff', 10), words: /russell|small cap/, tickers: /^(US2000|RUT|RTY)/ }, // palette-exempt: the index's own icon art, not a theme color
    { icon: flag('de'), words: /\bdax\b|frankfurt|german/, tickers: /^(GER|DE30|DE40|DAX)/ },
    { icon: flag('gb'), words: /ftse|\buk\b|britain/, tickers: /^(UK100|FTSE)/ },
    { icon: flag('jp'), words: /nikkei|japan/, tickers: /^(JPN|JP225|N225|NIK)/ },
    { icon: flag('hk'), words: /hang seng|hong kong/, tickers: /^(HK50|HK33|HSI)/ },
    { icon: flag('au'), words: /australia|\basx\b/, tickers: /^(AUS|ASX)/ },
    { icon: flag('es'), words: /ibex|spain|spanish/, tickers: /^(ESP|IBX|IBEX)/ },
    { icon: flag('fr'), words: /\bcac\b|france|french/, tickers: /^(FRA|F40|CAC)/ },
    { icon: flag('eu'), words: /stoxx|europe/, tickers: /^(EU50|ESX|STOXX|SX5E)/ },
    { icon: flag('cn'), words: /china/, tickers: /^(CHINA|CN50|A50)/ },
    { icon: flag('us'), words: /\bus\b/, tickers: /^US\d/ },
];

const COMMODITIES: ReadonlyArray<{ icon: string; words: RegExp; tickers: RegExp }> = [
    { icon: metal('Au', '#f7d774', '#b8860b', '#5a3d00'), words: /\bgold\b/, tickers: /^(XAU|GOLD)/ }, // palette-exempt: the metal's or fuel's own icon art, not a theme color
    { icon: metal('Ag', '#eef1f4', '#8e98a3', '#2f3a45'), words: /\bsilver\b/, tickers: /^(XAG|SILVER)/ }, // palette-exempt: the metal's or fuel's own icon art, not a theme color
    { icon: metal('Pt', '#e9e7f2', '#8f8ca6', '#2e2b45'), words: /platinum/, tickers: /^(XPT|PLAT)/ }, // palette-exempt: the metal's or fuel's own icon art, not a theme color
    { icon: metal('Pd', '#dfe7e6', '#7f9693', '#243634'), words: /palladium/, tickers: /^(XPD|PALL)/ }, // palette-exempt: the metal's or fuel's own icon art, not a theme color
    { icon: metal('Cu', '#f0a36b', '#9c4a1c', '#3d1a05'), words: /copper/, tickers: /^(XCU|COPPER)/ }, // palette-exempt: the metal's or fuel's own icon art, not a theme color
    {
        icon: svg('<circle cx="16" cy="16" r="16" fill="#f2a516"/><path d="M16 6.5c-3.6 5-6 8.6-6 11.7a6 6 0 0 0 12 0c0-3.1-2.4-6.7-6-11.7z" fill="#1c1917"/>'), // palette-exempt: the metal's or fuel's own icon art, not a theme color
        words: /crude|brent|\boil\b|\bwti\b/,
        tickers: /^(XBR|XTI|UKOIL|USOIL|BRENT|WTI|OIL)/,
    },
    {
        icon: svg('<circle cx="16" cy="16" r="16" fill="#2563eb"/><path d="M16.5 5.5c.6 3.6-1.6 5.4-3.1 7.4-1.4 1.8-2.4 3.4-2.4 5.6a5 5 0 0 0 10 0c0-1.8-.7-3.2-1.6-4.4-.3 1.3-1 2.2-2 2.6.6-3.8-.2-7.6-.9-11.2z" fill="#fff"/>'), // palette-exempt: the metal's or fuel's own icon art, not a theme color
        words: /natural gas|natgas/,
        tickers: /^(XNG|NGAS|NATGAS|NG)/,
    },
];

/** Coins a ticker alone reveals, before the provider's symbol list says the type. */
const KNOWN_COINS = new Set(['BTC', 'ETH', 'XRP', 'LTC', 'SOL', 'DOGE', 'ADA', 'DOT', 'BNB', 'LINK', 'AVAX', 'BCH', 'XLM', 'TRX', 'SHIB', 'TON', 'UNI']);
/** Broker spellings of a coin, by what Zentra's coin icons call it. */
const COIN_ALIASES: Readonly<Record<string, string>> = { DOG: 'DOGE', XBT: 'BTC' };

/**
 * The icon for an MT5 symbol: a coin for crypto, the base currency's flag for forex, the
 * index's own drawn coin or its home market's flag, and a drawn coin or glyph for metals and energy.
 * MT5 names the same instrument differently at each broker (`NAS100`, `USTEC`, `DAX40`,
 * `F40EUR`), so the broker's own description and asset type decide, with the ticker as
 * the fallback while the symbol list has not arrived. Undefined: the initials badge.
 */
export function mt5SymbolIcon(d: Pick<SymbolDescriptor, 'ticker' | 'description' | 'type'>): string | undefined {
    // Suffixes such as `.m`, `m`, `_i` or `#` mark a broker's account type, not the instrument.
    const ticker = (d.ticker.match(/^[A-Z0-9]+/)?.[0] ?? d.ticker).toUpperCase();
    const words = (d.description ?? '').toLowerCase();
    const type = d.type ?? '';
    if (type === 'stock' || type === 'bond') return undefined;
    // No type yet, or one that says how the symbol trades rather than what it is.
    const unknown = type === '' || type === 'cfd' || type === 'futures';

    if (type !== 'forex' && type !== 'crypto' && type !== 'index') {
        const commodity = COMMODITIES.find((c) => c.words.test(words) || c.tickers.test(ticker));
        if (commodity) return commodity.icon;
    }

    const quote = ticker.match(/(USDT|USDC|USD|EUR|GBP|JPY|AUD|CAD|CHF|HKD)$/)?.[1];
    const base = quote ? ticker.slice(0, -quote.length) : ticker;
    const coinName = COIN_ALIASES[base] ?? base;
    if (type === 'crypto' || (unknown && KNOWN_COINS.has(coinName))) return coinName ? coin(coinName) : undefined;

    if (type === 'index' || unknown) {
        // Only an index's description names its market: a pair's reads "Euro vs US Dollar".
        const market =
            (type === 'index' ? INDEX_MARKETS.find((m) => m.words.test(words)) : undefined) ??
            INDEX_MARKETS.find((m) => m.tickers.test(ticker));
        if (market) return market.icon;
        // A broker that names indices by their currency (`HSIHKD`, `ASXAUD`) still says where they trade.
        if (type === 'index') return quote && quote in CURRENCY_FLAG ? flag(CURRENCY_FLAG[quote]!) : undefined;
    }

    const pair = /^[A-Z]{6}$/.test(ticker) ? [ticker.slice(0, 3), ticker.slice(3)] : null;
    if (pair && (type === 'forex' || (pair[0]! in CURRENCY_FLAG && pair[1]! in CURRENCY_FLAG))) {
        const country = CURRENCY_FLAG[pair[0]!] ?? CURRENCY_FLAG[pair[1]!];
        return country ? flag(country) : undefined;
    }
    return undefined;
}
