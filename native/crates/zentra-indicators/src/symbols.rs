//! Brokers name the same market differently (NAS100, US100, USTEC) and add suffixes of their own
//! (XAUUSDc, XAUUSD.r), so a symbol saved on one account names nothing on another.

/// Names of one market at different brokers.
const GROUPS: [&[&str]; 8] = [
    &["NAS100", "US100", "USTEC", "USTECH", "NDX100", "NQ100"],
    &["SP500", "US500", "SPX500"],
    &["US30", "DJ30", "WS30", "DJI30", "DOW30"],
    &["GER40", "DE40", "DAX40", "GER30", "DE30"],
    &["UK100", "FTSE100"],
    &["JPN225", "JP225", "NIKKEI225"],
    &["XTIUSD", "USOIL", "WTI"],
    &["XBRUSD", "UKOIL", "BRENT"],
];

/// Usual correlated pairs, matched inside the chart ticker so a broker suffix carries over.
const PAIRS: [(&str, &str); 13] = [
    ("NAS100", "SP500"),
    ("SP500", "NAS100"),
    ("US100", "US500"),
    ("US500", "US100"),
    ("US30", "SP500"),
    ("USTEC", "US500"),
    ("SPX500", "US100"),
    ("XAUUSD", "XAGUSD"),
    ("XAGUSD", "XAUUSD"),
    ("EURUSD", "GBPUSD"),
    ("GBPUSD", "EURUSD"),
    ("BTC", "ETH"),
    ("ETH", "BTC"),
];

/// The provider prefix of a symbol with its colon, or "".
pub fn prefix(symbol: &str) -> &str {
    symbol.find(':').map_or("", |i| &symbol[..=i])
}

/// The ticker without its provider prefix or a separated suffix (`.r`, `-ecn`), upper case, with a known market name replaced by its group.
fn key(symbol: &str) -> String {
    let mut t = &symbol[prefix(symbol).len()..];
    if let Some(i) = t.rfind(['.', '_', '-']) {
        t = &t[..i];
    }
    let upper = t.to_uppercase();
    let mut names: Vec<(&str, usize)> = GROUPS.iter().enumerate().flat_map(|(i, g)| g.iter().map(move |n| (*n, i))).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
    match names.iter().find(|(n, _)| upper.contains(n)) {
        Some((n, group)) => upper.replacen(n, &format!("#{group}#"), 1),
        None => upper,
    }
}

/// The listed ticker that names the same market as `symbol`: the same ticker in any case, else one
/// that contains it or is contained in it once broker names are matched up, the closest in length first.
pub fn equivalent_ticker<'a>(symbol: &str, listed: &[&'a str]) -> Option<&'a str> {
    let want = key(symbol);
    let mut best: Option<(&str, usize)> = None;
    for &t in listed {
        let k = key(t);
        if k == want {
            return Some(t);
        }
        if !k.contains(&want) && !want.contains(&k) {
            continue;
        }
        let gap = k.len().abs_diff(want.len());
        if best.is_none_or(|b| gap < b.1) {
            best = Some((t, gap));
        }
    }
    best.map(|b| b.0)
}

/// `symbol` as the account names it now: unchanged when a provider serves it, else the listed
/// equivalent with the same provider prefix. `listed` holds the tickers of the symbol's provider
/// and `resolve` gives the ticker a symbol resolves to. `None` when nothing serves it.
pub fn served_symbol(symbol: &str, listed: &[&str], resolve: impl Fn(&str) -> Option<String>) -> Option<String> {
    // A provider prefix resolves any ticker, listed or not: only the account's list says it is served.
    if let Some(ticker) = resolve(symbol)
        && (listed.is_empty() || listed.iter().any(|t| t.to_uppercase() == ticker.to_uppercase()))
    {
        return Some(symbol.into());
    }
    let found = format!("{}{}", prefix(symbol), equivalent_ticker(symbol, listed)?);
    resolve(&found).map(|_| found)
}

/// The usual comparison symbol of a ticker (`NAS100.r` → `SP500.r`), or `None` when it has none.
pub fn paired_symbol(ticker: &str) -> Option<String> {
    let upper = ticker.to_ascii_uppercase();
    PAIRS.iter().find_map(|(from, to)| upper.find(from).map(|at| format!("{}{to}{}", &ticker[..at], &ticker[at + from.len()..])))
}
