//! SMT divergences against a correlated symbol. Swings confirm on closed bars, so the comparison is
//! asked for again, and the divergences recomputed, once per new chart bar rather than per tick.
//! Faster detection reads the forming candles too: the comparison then streams.

use crate::shared::{civil_from_days, color, fade, price_text, text_size, timeframe_name, timeframe_seconds, wall_clock, Values, Zone as TimeZone, DAY, MINUTE};
use crate::symbols::{paired_symbol, prefix};
use crate::{Context, Fetch, Indicator, Input, Inputs, Label, LabelStyle, Line, Ohlcv, Output, Request, TextSize, XLoc};

pub const TYPE: &str = "smt-divergence";
const RETRY_MS: i64 = 10_000;

const G_CF: &str = "Confluences";
const G_BEAR: &str = "Bearish (highs)";
const G_BULL: &str = "Bullish (lows)";
const G_LABEL: &str = "Label";
const MODES: [&str; 3] = ["Off", "Score", "Required"];

pub fn inputs() -> Vec<Input> {
    let cf = |key: &'static str, title: &'static str, default: &str, tip: &'static str| Input::text(key, title, default).options(&MODES).group(G_CF).tip(tip);
    let mut v = vec![
        Input::symbol("symbol", "Comparison symbol").tip("The correlated symbol to compare swings with. Empty picks the usual pair of the chart symbol: NAS100 and SP500, US30 with SP500, XAUUSD and XAGUSD, EURUSD and GBPUSD, BTC and ETH. A symbol that moves against the chart, such as a dollar index against EURUSD, is read upside down."),
        Input::symbol("symbol2", "Second comparison symbol").tip("An optional third symbol for the Second symbol confluence: it also fails to make the new high or low, so only one of the three does."),
        Input::int("length", "Swing length", 2).range(1.0, 20.0).tip("Bars on each side of a swing high or low; a swing is confirmed once this many bars closed after it."),
        Input::int("lookback", "Bars back", 300).range(10.0, 5000.0),
        Input::bool("fvg_show", "FVG based SMTs", true).tip("Also mark SMTs where one symbol trades back into a fair value gap both left at the same time and the other does not. Labeled SMT(F)."),
        Input::bool("remove_broken", "Remove broken SMTs", true).tip("Take an SMT off the chart once the symbol that held back trades through the level it failed to reach: the two agree again."),
        Input::bool("merge", "Merge SMTs", true).tip("Draw one line for SMTs that share the same extreme, the highest high or the lowest low, keeping the newest."),
        Input::bool("realtime", "Work in realtime", false).tip("Treat the newest high or low as a swing before the bars after it confirm it. Finds SMTs sooner; some disappear when the swing does not hold."),
        Input::bool("faster", "Faster detection", false).tip("Include the forming candle of both symbols and recompute on every tick. Finds SMTs sooner but costs more, and some break right away."),
        Input::int("cf_min", "Minimum confluences", 0).range(0.0, 10.0).group(G_CF).tip("Show an SMT only when at least this many of the confluences set to Score or Required hold, and every Required one does. Confluences that do not apply on the timeframe are left out of the count."),
        cf("cf_sweep", "Liquidity sweep", "Score", "The symbol that made the new extreme took liquidity on the way: the previous day high or low, the last Asia (20:00-00:00) or London (02:00-05:00) session high or low in New York time, equal highs or lows, or a major swing, none of them taken before."),
        cf("cf_time", "Kill zone", "Score", "The newer swing forms in a New York time kill zone: London 02:00-05:00, New York AM 07:00-11:00 or New York PM 13:30-16:00. Counts on timeframes up to 1 hour."),
        cf("cf_mss", "Structure shift", "Score", "Within this many bars after the newer swing, and before trading past it, a candle closes through the last opposite swing between the two swings, with a displacement candle, a body 1.5 times the recent average, on the way.").inline("mss"),
        Input::int("mss_bars", "", 20).range(1.0, 500.0).group(G_CF).inline("mss"),
        cf("cf_corr", "Correlation", "Off", "The bar-to-bar returns of the two symbols over this many bars up to the newer swing correlate at least this much. A low value means the two moved apart, not that one held back.").inline("corr"),
        Input::int("corr_len", "", 50).range(10.0, 1000.0).group(G_CF).inline("corr"),
        Input::float("corr_min", "", 0.7).range(-1.0, 1.0).step(0.05).group(G_CF).inline("corr"),
        cf("cf_shortfall", "Clear divergence", "Off", "The symbol that held back stays at least this many average true ranges (14 bars, its own) short of the level it failed to reach. A miss by a few ticks is noise.").inline("shortfall"),
        Input::float("shortfall_atr", "", 0.25).range(0.0, 10.0).step(0.05).group(G_CF).inline("shortfall"),
        cf("cf_multi", "Second symbol", "Score", "The second comparison symbol holds back too, so only one of the three symbols makes the new high or low. Counts once a second symbol is set."),
        Input::text("htf", "Higher timeframe", "Auto").options(&["Auto", "15m", "1h", "4h", "1D", "1W"]).group(G_CF).tip("The timeframe the four confluences below read. Auto takes 1 hour under 15 minutes, 4 hours under 1 hour, 1 day under 4 hours and 1 week above. Only its closed candles count."),
        cf("cf_zone", "HTF PD array", "Score", "The newer swing trades into a higher-timeframe fair value gap, order block or breaker facing it, one the price has not closed through, and its candle closes back short of the far edge."),
        cf("cf_premium", "Premium / discount", "Score", "A bearish SMT forms above the middle of the higher-timeframe range between its last swing high and swing low, a bullish one below it."),
        cf("cf_bias", "HTF bias", "Score", "The SMT points the way of the higher timeframe: bearish after its last close below a swing low, bullish after its last close above a swing high."),
        cf("cf_fractal", "Fractal SMT", "Required", "The higher timeframe shows an SMT of the same direction whose newer swing candle holds this one. It counts once the higher-timeframe swing is confirmed."),
    ];
    for (side, group, row) in [("bear", G_BEAR, "bear"), ("bull", G_BULL, "bull")] {
        v.push(Input::bool(format!("{side}_show"), "Show", true).group(group).inline(row));
        v.push(Input::color(format!("{side}_color"), "", color::BLACK).group(group).inline(row));
    }
    v.extend([
        Input::bool("label_show", "Label", true).group(G_LABEL).inline("label"),
        Input::color("label_color", "", fade(color::BLACK, 20.0)).group(G_LABEL).inline("label"),
        Input::text("label_size", "", "small").options(&["tiny", "small", "normal", "large", "huge"]).group(G_LABEL).inline("label"),
    ]);
    v
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub index: usize,
    pub time: i64,
    pub price: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bearish,
    Bullish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Chart,
    Comp,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Smt {
    pub kind: Kind,
    pub from: Point,
    pub to: Point,
    /// Found through a fair value gap rather than two swings.
    pub fvg: bool,
    /// The symbol that held back, and the price it failed to reach (for an SMT(F), its untapped gap's edge).
    pub laggard: Who,
    pub level: f64,
    /// Set once scored, see [`score_smts`].
    pub confluences: Confluences,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confluence {
    Sweep,
    Time,
    Mss,
    Corr,
    Shortfall,
    Multi,
    Zone,
    Premium,
    Bias,
    Fractal,
}

impl Confluence {
    pub const ALL: [Confluence; 10] = [Self::Sweep, Self::Time, Self::Mss, Self::Corr, Self::Shortfall, Self::Multi, Self::Zone, Self::Premium, Self::Bias, Self::Fractal];
    pub fn key(self) -> &'static str {
        ["sweep", "time", "mss", "corr", "shortfall", "multi", "zone", "premium", "bias", "fractal"][self as usize]
    }
}

/// The liquidity a sweep took, see [`swept_pool`], in the order one is picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pool {
    Day,
    Asia,
    London,
    Equal,
    Swing,
}

/// The higher-timeframe array a swing trades into, see [`htf_array`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Array {
    Fvg,
    Ob,
    Breaker,
}

/// Whether a confluence holds; a sweep names the pool it took, a PD array its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Met {
    Yes,
    No,
    Pool(Pool),
    Array(Array),
}

impl From<bool> for Met {
    fn from(v: bool) -> Self {
        if v { Met::Yes } else { Met::No }
    }
}

/// By [`Confluence`]; `None` when off or not applicable.
pub type Confluences = [Option<Met>; 10];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Off,
    Score,
    Required,
}

#[derive(Debug, Clone)]
pub struct ConfluenceSettings {
    /// By [`Confluence`].
    pub modes: [Mode; 10],
    pub min: usize,
    pub mss_bars: usize,
    pub corr_length: usize,
    pub corr_min: f64,
    /// In average true ranges.
    pub shortfall: f64,
}

/// What the confluences read besides the chart and the comparison.
#[derive(Debug, Clone, Copy, Default)]
pub struct Extra<'a> {
    /// The second comparison symbol's bars, on the chart's timeframe.
    pub comp2: &'a [Ohlcv],
    /// The chart's and the comparison's bars on the higher timeframe, `ms` long each.
    pub htf: Option<(i64, &'a [Ohlcv], &'a [Ohlcv])>,
}

fn at_time(list: &[Ohlcv], t: i64) -> Option<&Ohlcv> {
    list.binary_search_by_key(&t, |b| b.time_ms).ok().map(|i| &list[i])
}

fn side(b: &Ohlcv, high: bool) -> f64 {
    if high { b.high } else { b.low }
}

/// `a` beyond `b`: higher for highs, lower for lows.
fn beyond(high: bool, a: f64, b: f64) -> bool {
    if high { a > b } else { a < b }
}

fn extreme_of<'a>(high: bool, list: impl Iterator<Item = &'a Ohlcv>) -> Option<f64> {
    list.map(|b| side(b, high)).reduce(|v, x| if beyond(high, x, v) { x } else { v })
}

/// Swing highs (or lows): above (below) the `len` bars before it and not exceeded by the `len` bars
/// after it. `early` also takes the newest bars, before all `len` bars after them exist.
pub fn swings(bars: &[Ohlcv], len: usize, high: bool, from: usize, early: bool) -> Vec<usize> {
    let end = if early { bars.len() } else { bars.len().saturating_sub(len) };
    (len.max(from)..end)
        .filter(|&i| {
            let v = side(&bars[i], high);
            (1..=len).all(|k| beyond(high, v, side(&bars[i - k], high)) && bars.get(i + k).is_none_or(|a| !beyond(high, side(a, high), v)))
        })
        .collect()
}

/// The SMTs still standing: one is broken once its laggard trades through the level it failed to
/// reach (touches it, for a gap) after the swing, as the two symbols agree again.
pub fn without_broken(mut list: Vec<Smt>, bars: &[Ohlcv], comp: &[Ohlcv]) -> Vec<Smt> {
    list.retain(|d| {
        let high = d.kind == Kind::Bearish;
        (d.to.index + 1..bars.len()).all(|k| {
            let b = if d.laggard == Who::Chart { Some(&bars[k]) } else { at_time(comp, bars[k].time_ms) };
            b.is_none_or(|b| {
                let v = side(b, high);
                !(beyond(high, v, d.level) || (d.fvg && v == d.level))
            })
        })
    });
    list
}

/// One SMT per extreme: of those whose most extreme end (highest high, lowest low) is the same bar, the newest.
pub fn merge_smts(list: &[Smt]) -> Vec<Smt> {
    let mut kept: Vec<((Kind, bool, usize), Smt)> = Vec::new();
    for d in list {
        let from_is_end = if d.kind == Kind::Bearish { d.from.price >= d.to.price } else { d.from.price <= d.to.price };
        let key = (d.kind, d.fvg, if from_is_end { d.from.index } else { d.to.index });
        match kept.iter_mut().find(|k| k.0 == key) {
            None => kept.push((key, *d)),
            Some((_, k)) => {
                if d.to.index > k.to.index || (d.to.index == k.to.index && d.from.index < k.from.index) {
                    *k = *d;
                }
            }
        }
    }
    kept.into_iter().map(|k| k.1).collect()
}

/// SMT divergences between the chart's bars and a correlated symbol's: two swing highs (lows) of the
/// chart, joined by a line no bar between them pokes through, where exactly one of the two symbols
/// made the higher high (lower low). The comparison's swing value is its extreme over the same bar
/// times, up to `len` bars either side as correlated swings often land a bar apart, the two windows
/// never sharing a bar. Each swing pairs with its newest diverging partner within the last
/// `lookback` bars. `early` takes unconfirmed swings at the end too (see [`swings`]).
pub fn find_smt(bars: &[Ohlcv], comp: &[Ohlcv], len: usize, lookback: usize, early: bool) -> Vec<Smt> {
    let from = bars.len().saturating_sub(lookback);
    let matched: Vec<Option<&Ohlcv>> = bars.iter().enumerate().map(|(i, b)| if i + len >= from { at_time(comp, b.time_ms) } else { None }).collect();
    let mut out = Vec::new();
    for high in [true, false] {
        let price = |i: usize| side(&bars[i], high);
        let comp_at = |i: usize, r: usize| extreme_of(high, matched[i.saturating_sub(r)..=(i + r).min(bars.len() - 1)].iter().flatten().copied());
        let piv = swings(bars, len, high, from, early);
        let mut is_swing = vec![false; bars.len()];
        for &i in &piv {
            is_swing[i] = true;
        }
        for &i2 in &piv {
            let p2 = price(i2);
            // Seen from the newer swing, a bar pokes through the line to an older one when it rises
            // (falls) more steeply than that swing does: track the steepest bar so far.
            let mut steepest = f64::NEG_INFINITY;
            for i1 in (from..i2).rev() {
                let p1 = price(i1);
                let slope = (if high { p1 - p2 } else { p2 - p1 }) / (i2 - i1) as f64;
                if is_swing[i1] && slope >= steepest && i2 - i1 >= 2 {
                    let r = len.min((i2 - i1 - 1) / 2);
                    if let (Some(c1), Some(c2)) = (comp_at(i1, r), comp_at(i2, r))
                        && beyond(high, p2, p1) != beyond(high, c2, c1)
                    {
                        let chart_led = beyond(high, p2, p1);
                        out.push(Smt {
                            kind: if high { Kind::Bearish } else { Kind::Bullish },
                            from: Point { index: i1, time: bars[i1].time_ms, price: p1 },
                            to: Point { index: i2, time: bars[i2].time_ms, price: p2 },
                            fvg: false,
                            laggard: if chart_led { Who::Comp } else { Who::Chart },
                            level: if chart_led { c1 } else { p1 },
                            confluences: Default::default(),
                        });
                        break;
                    }
                }
                if slope > steepest {
                    steepest = slope;
                }
            }
        }
    }
    out
}

/// FVG-based SMT divergences: both symbols leave a fair value gap on the same three bars, neither
/// trades back into its gap before a later swing low (high) of the chart, and around that swing,
/// `len` bars either side, exactly one of them taps its gap. The line runs from the low (high) of
/// the gap's middle bar to the swing. Each swing takes the newest such gap within `lookback` bars.
pub fn find_fvg_smt(bars: &[Ohlcv], comp: &[Ohlcv], len: usize, lookback: usize, early: bool) -> Vec<Smt> {
    let from = bars.len().saturating_sub(lookback);
    let chart: Vec<Option<&Ohlcv>> = bars.iter().enumerate().map(|(i, b)| (i >= from).then_some(b)).collect();
    let other: Vec<Option<&Ohlcv>> = bars.iter().enumerate().map(|(i, b)| if i >= from { at_time(comp, b.time_ms) } else { None }).collect();
    let mut out = Vec::new();
    for high in [true, false] {
        // A bearish gap (price falls through it) is retested from below at swing highs; a bullish one from above at swing lows.
        let edge = |s: &[Option<&Ohlcv>], a: usize| {
            let (b0, b2) = (s[a]?, s[a + 2]?);
            if high { (b0.low > b2.high).then_some(b2.high) } else { (b0.high < b2.low).then_some(b2.low) }
        };
        let first_tap = |s: &[Option<&Ohlcv>], a: usize, e: f64| {
            (a + 3..s.len()).find(|&k| s[k].is_some_and(|b| if high { b.high >= e } else { b.low <= e })).unwrap_or(usize::MAX)
        };
        // Start bar, first tap of each symbol, each gap's edge.
        let mut gaps = Vec::new();
        for a in from..bars.len().saturating_sub(2) {
            if let (Some(ce), Some(xe)) = (edge(&chart, a), edge(&other, a)) {
                gaps.push((a, first_tap(&chart, a, ce), first_tap(&other, a, xe), ce, xe));
            }
        }
        for i2 in swings(bars, len, high, from, early) {
            for &(a, chart_tap, comp_tap, chart_edge, comp_edge) in gaps.iter().rev() {
                // Both still untapped as the swing begins; exactly one taps around it.
                if a + 2 >= i2 || chart_tap.saturating_add(len) < i2 || comp_tap.saturating_add(len) < i2 {
                    continue;
                }
                let chart_tapped = chart_tap <= i2 + len;
                if chart_tapped == (comp_tap <= i2 + len) {
                    continue;
                }
                out.push(Smt {
                    kind: if high { Kind::Bearish } else { Kind::Bullish },
                    from: Point { index: a + 1, time: bars[a + 1].time_ms, price: side(&bars[a + 1], high) },
                    to: Point { index: i2, time: bars[i2].time_ms, price: side(&bars[i2], high) },
                    fvg: true,
                    laggard: if chart_tapped { Who::Comp } else { Who::Chart },
                    level: if chart_tapped { comp_edge } else { chart_edge },
                    confluences: Default::default(),
                });
                break;
            }
        }
    }
    out
}

/// Kill zones in New York minutes of the day: London, New York AM with its 10:00 silver bullet, New York PM.
const KILL_ZONES: [(i64, i64); 3] = [(120, 300), (420, 660), (810, 960)];

/// Mean true range of the `n` bars up to `i`.
pub fn atr(s: &[Ohlcv], i: usize, n: usize) -> f64 {
    if i >= s.len() {
        return 0.0;
    }
    let from = (i + 1).saturating_sub(n);
    let sum: f64 = (from..=i)
        .map(|k| {
            let b = &s[k];
            match k.checked_sub(1).map(|p| s[p].close) {
                None => b.high - b.low,
                Some(prev) => b.high.max(prev) - b.low.min(prev),
            }
        })
        .sum();
    sum / (i - from + 1) as f64
}

#[derive(Debug, Clone, Copy)]
pub struct SweepOptions {
    pub from: usize,
    pub len: usize,
    pub tol: f64,
    pub intraday: bool,
    pub sessions: bool,
}

/// The liquidity `s` takes as it trades from bar `at` to `extreme` (a high for `high`): the previous
/// New York day's high (`intraday`), the last finished Asia (20:00-00:00) or London (02:00-05:00)
/// session's (`sessions`), two swings within `tol` of each other, or a swing of `3 × len` bars, each
/// still untaken by the bars between it and `at`. The first of those it takes, or `None`.
pub fn swept_pool(s: &[Ohlcv], at: usize, extreme: f64, high: bool, o: SweepOptions) -> Option<Pool> {
    let start = s.get(at)?;
    let past = |a: f64, b: f64| beyond(high, a, b);
    let marked = |len: usize| {
        let mut out = vec![false; s.len()];
        for i in swings(s, len, high, o.from, false) {
            out[i] = true;
        }
        out
    };
    let (swing, major) = (marked(o.len), marked(o.len * 3));
    let now = start.time_ms + TimeZone::NewYork.offset(start.time_ms);
    let today = now.div_euclid(DAY);
    let mut hits = [false; 5];
    // Session pools lock onto the newest instance met walking back: (day, level, what came after it).
    let mut pools: [Option<(i64, f64, f64)>; 3] = [None; 3];
    let mut add = |pool: Pool, key: i64, x: f64, taken: f64| match &mut pools[pool as usize] {
        None => pools[pool as usize] = Some((key, x, taken)),
        Some(p) => {
            if p.0 == key && past(x, p.1) {
                p.1 = x;
            }
        }
    };
    let mut newer: Vec<f64> = Vec::new();
    // Walking back, `taken` is the extreme of the bars between bar k and the sweep: once it is past
    // `extreme`, nothing older can be both untaken and taken now.
    let mut taken = if high { f64::NEG_INFINITY } else { f64::INFINITY };
    for k in (o.from..at).rev() {
        if past(taken, extreme) {
            break;
        }
        let x = side(&s[k], high);
        let c = wall_clock(s[k].time_ms, TimeZone::NewYork);
        if o.intraday && c.day < today {
            add(Pool::Day, c.day, x, taken);
        }
        if o.sessions && c.minute >= 1200 && now >= (c.day + 1) * DAY {
            add(Pool::Asia, c.day, x, taken);
        }
        if o.sessions && (120..300).contains(&c.minute) && now >= c.day * DAY + 300 * MINUTE {
            add(Pool::London, c.day, x, taken);
        }
        if swing[k] {
            for &y in &newer {
                let level = if past(x, y) { x } else { y };
                if (x - y).abs() <= o.tol && past(extreme, level) && !past(taken, level) {
                    hits[Pool::Equal as usize] = true;
                }
            }
            if major[k] && past(extreme, x) && !past(taken, x) {
                hits[Pool::Swing as usize] = true;
            }
            newer.push(x);
        }
        if past(x, taken) {
            taken = x;
        }
    }
    for (i, p) in pools.iter().enumerate() {
        if let Some((_, level, taken)) = *p
            && past(extreme, level)
            && !past(taken, level)
        {
            hits[i] = true;
        }
    }
    [Pool::Day, Pool::Asia, Pool::London, Pool::Equal, Pool::Swing].into_iter().find(|&p| hits[p as usize])
}

/// Whether the chart shifts structure after an SMT's newer swing: within `within` bars, before
/// trading past that swing, a candle closes through the last opposite swing between the two swings
/// (their most extreme bar if there is none), and a displacement candle, a body 1.5 times the mean
/// of the 20 before the swing in that direction, comes on the way or with the break.
pub fn shifts_structure(bars: &[Ohlcv], d: &Smt, len: usize, within: usize) -> bool {
    let bear = d.kind == Kind::Bearish;
    let opposite = swings(bars, len, !bear, d.from.index + 1, false).into_iter().take_while(|&i| i < d.to.index).last();
    let level = match opposite {
        Some(i) => side(&bars[i], !bear),
        None => extreme_of(!bear, bars[(d.from.index + 1).min(d.to.index)..d.to.index].iter()).unwrap_or(if bear { f64::INFINITY } else { f64::NEG_INFINITY }),
    };
    let n0 = d.to.index.saturating_sub(20);
    let body: f64 = bars[n0..d.to.index].iter().map(|b| (b.close - b.open).abs()).sum();
    let big = 1.5 * body / (d.to.index - n0).max(1) as f64;
    let mut displaced = false;
    for b in bars.iter().skip(d.to.index + 1).take(within) {
        if if bear { b.high > d.to.price } else { b.low < d.to.price } {
            return false;
        }
        if big > 0.0 && (if bear { b.open - b.close } else { b.close - b.open }) >= big {
            displaced = true;
        }
        if if bear { b.close < level } else { b.close > level } {
            return displaced;
        }
    }
    false
}

/// Pearson correlation of the two symbols' bar-to-bar returns over the `n` chart bars up to `end`; `None` below 10 pairs.
pub fn correlation(bars: &[Ohlcv], comp: &[Ohlcv], end: usize, n: usize) -> Option<f64> {
    let mut pairs = Vec::new();
    for k in (end + 1).saturating_sub(n).max(1)..=end.min(bars.len().saturating_sub(1)) {
        let (Some(a), Some(b)) = (at_time(comp, bars[k - 1].time_ms), at_time(comp, bars[k].time_ms)) else { continue };
        let prev = bars[k - 1].close;
        if a.close == 0.0 || prev == 0.0 {
            continue;
        }
        pairs.push(((bars[k].close - prev) / prev.abs(), (b.close - a.close) / a.close.abs()));
    }
    if pairs.len() < 10 {
        return None;
    }
    let count = pairs.len() as f64;
    let (mx, my) = (pairs.iter().map(|p| p.0).sum::<f64>() / count, pairs.iter().map(|p| p.1).sum::<f64>() / count);
    let (mut cov, mut vx, mut vy) = (0.0, 0.0, 0.0);
    for (x, y) in pairs {
        cov += (x - mx) * (y - my);
        vx += (x - mx).powi(2);
        vy += (y - my).powi(2);
    }
    (vx != 0.0 && vy != 0.0).then(|| cov / (vx * vy).sqrt())
}

/// Whether a comparison moves against the chart: its bar-to-bar returns correlate negatively over all the bars.
pub fn moves_opposite(bars: &[Ohlcv], comp: &[Ohlcv]) -> bool {
    !bars.is_empty() && correlation(bars, comp, bars.len() - 1, bars.len()).unwrap_or(0.0) < 0.0
}

/// A bar upside down, so a symbol that moves against the chart reads as one that moves with it.
pub fn flip_bar(b: Ohlcv) -> Ohlcv {
    Ohlcv { open: -b.open, high: -b.low, low: -b.high, close: -b.close, ..b }
}

/// The higher timeframe a choice names; Auto steps up from the chart's.
pub fn htf_timeframe(choice: &str, chart: &str) -> &'static str {
    match choice {
        "15m" => "15",
        "1h" => "60",
        "4h" => "240",
        "1D" => "D",
        "1W" => "W",
        _ => match timeframe_seconds(chart) {
            s if s < 900 => "60",
            s if s < 3600 => "240",
            s if s < 14_400 => "D",
            _ => "W",
        },
    }
}

/// The higher-timeframe array a swing trades into, among the newest 100 of the first `n` bars of
/// `h`: a fair value gap, an order block (the last candle against a move whose next candle closes
/// past it) or a breaker (an opposite order block the price later closed through), facing the swing
/// (bearish ones for highs) and not closed through on their far side since. The swing's `extreme`
/// reaches the near edge and its candle's `close` stays short of the far edge.
pub fn htf_array(h: &[Ohlcv], n: usize, high: bool, extreme: f64, close: f64) -> Option<Array> {
    let n = n.min(h.len());
    let from = n.saturating_sub(100);
    let standing = |far: f64, k: usize| h[k.min(n)..n].iter().all(|b| !beyond(high, b.close, far));
    let hit = |lo: f64, hi: f64, k: usize| (if high { extreme >= lo && close <= hi } else { extreme <= hi && close >= lo }) && standing(if high { hi } else { lo }, k);
    for a in (from..n.saturating_sub(2)).rev() {
        let (b0, b2) = (&h[a], &h[a + 2]);
        if if high { b0.low > b2.high && hit(b2.high, b0.low, a + 3) } else { b0.high < b2.low && hit(b0.high, b2.low, a + 3) } {
            return Some(Array::Fvg);
        }
    }
    // An up candle before a close under its low is a bearish block; a down candle before a close over its high, a bullish one.
    let block = |k: usize, bearish: bool| {
        let (b, next) = (&h[k], &h[k + 1]);
        if bearish { b.close > b.open && next.close < b.low } else { b.close < b.open && next.close > b.high }
    };
    let blocks = (from..n.saturating_sub(1)).rev();
    if blocks.clone().any(|k| block(k, high) && hit(h[k].low, h[k].high, k + 2)) {
        return Some(Array::Ob);
    }
    for k in blocks {
        if !block(k, !high) {
            continue;
        }
        let broken = (k + 2..n).find(|&j| if high { h[j].close < h[k].low } else { h[j].close > h[k].high });
        if broken.is_some_and(|j| hit(h[k].low, h[k].high, j + 1)) {
            return Some(Array::Breaker);
        }
    }
    None
}

/// Whether `price` sits in the premium half (for highs) or the discount half of the range between
/// the last swing high and swing low of `len` bars among the first `n` bars of `h`. `None` without both.
pub fn in_premium(h: &[Ohlcv], n: usize, len: usize, high: bool, price: f64) -> Option<bool> {
    let n = n.min(h.len());
    let closed = &h[n.saturating_sub(200)..n];
    let top = *swings(closed, len, true, 0, false).last()?;
    let bottom = *swings(closed, len, false, 0, false).last()?;
    let mid = (closed[top].high + closed[bottom].low) / 2.0;
    Some(if high { price > mid } else { price < mid })
}

/// The direction of the last close above a swing high (bullish) or below a swing low (bearish) among the first `n` bars of `h`.
pub fn htf_bias(h: &[Ohlcv], n: usize, len: usize) -> Option<Kind> {
    let n = n.min(h.len());
    let closed = &h[n.saturating_sub(300)..n];
    let (hs, ls) = (swings(closed, len, true, 0, false), swings(closed, len, false, 0, false));
    let (mut top, mut bottom, mut bias) = (None, None, None);
    for (k, b) in closed.iter().enumerate() {
        // A swing counts from the bar that confirms it.
        if let Some(i) = k.checked_sub(len) {
            if hs.binary_search(&i).is_ok() {
                top = Some(closed[i].high);
            }
            if ls.binary_search(&i).is_ok() {
                bottom = Some(closed[i].low);
            }
        }
        if top.is_some_and(|t| b.close > t) {
            (bias, top) = (Some(Kind::Bullish), None);
        }
        if bottom.is_some_and(|t| b.close < t) {
            (bias, bottom) = (Some(Kind::Bearish), None);
        }
    }
    bias
}

/// The SMTs with their confluences read, on bars `tf_seconds` long.
#[allow(clippy::too_many_arguments)]
pub fn score_smts(list: Vec<Smt>, bars: &[Ohlcv], comp: &[Ohlcv], len: usize, lookback: usize, tf_seconds: i64, c: &ConfluenceSettings, x: Extra) -> Vec<Smt> {
    let mut htf_smts: Option<Vec<Smt>> = None;
    let series = |who: Who| if who == Who::Chart { bars } else { comp };
    // A chart bar's index in the comparison: its first bar at or after that time.
    let index_in = |who: Who, i: usize| match who {
        Who::Chart => i,
        Who::Comp => comp.partition_point(|b| b.time_ms < bars[i].time_ms).min(comp.len().saturating_sub(1)),
    };
    let on = |k: Confluence| c.modes[k as usize] != Mode::Off;
    list.into_iter()
        .map(|mut d| {
            let high = d.kind == Kind::Bearish;
            // The same window around the newer swing that found the SMT.
            let r = if d.fvg { len } else { len.min(d.to.index.saturating_sub(d.from.index + 1) / 2) };
            let w0 = d.to.index.saturating_sub(r);
            let span = |a: usize, i: usize| a..(i + r + 1).min(bars.len());
            let extreme = |who: Who| extreme_of(high, span(w0, d.to.index).filter_map(|k| if who == Who::Chart { Some(&bars[k]) } else { at_time(comp, bars[k].time_ms) }));
            let lag = d.laggard;
            let lead = if lag == Who::Chart { Who::Comp } else { Who::Chart };
            let mut out: Confluences = Default::default();
            let mut set = |k: Confluence, v: Met| out[k as usize] = Some(v);
            if on(Confluence::Sweep) {
                let s = series(lead);
                let at = index_in(lead, w0);
                let pool = extreme(lead).filter(|_| at > 0).and_then(|e| {
                    let o = SweepOptions { from: at.saturating_sub(lookback), len, tol: 0.1 * atr(s, at, 14), intraday: tf_seconds < 86_400, sessions: tf_seconds <= 3600 };
                    swept_pool(s, at, e, high, o)
                });
                set(Confluence::Sweep, pool.map_or(Met::No, Met::Pool));
            }
            if on(Confluence::Time) && tf_seconds <= 3600 {
                let minute = wall_clock(d.to.time, TimeZone::NewYork).minute;
                set(Confluence::Time, KILL_ZONES.iter().any(|&(a, b)| minute >= a && minute < b).into());
            }
            if on(Confluence::Mss) {
                set(Confluence::Mss, shifts_structure(bars, &d, len, c.mss_bars).into());
            }
            if on(Confluence::Corr) {
                set(Confluence::Corr, correlation(bars, comp, d.to.index, c.corr_length).is_some_and(|v| v >= c.corr_min).into());
            }
            if on(Confluence::Shortfall) {
                let s = series(lag);
                let gap = extreme(lag).map_or(f64::NEG_INFINITY, |e| if high { d.level - e } else { e - d.level });
                set(Confluence::Shortfall, (!s.is_empty() && gap >= c.shortfall * atr(s, index_in(lag, d.to.index), 14)).into());
            }
            if on(Confluence::Multi) && !x.comp2.is_empty() {
                // Read like the first comparison: its extreme around each of the chart's two swings.
                let near = |i: usize| extreme_of(high, span(i.saturating_sub(r), i).filter_map(|k| at_time(x.comp2, bars[k].time_ms)));
                let held = matches!((near(d.from.index), near(d.to.index)), (Some(a), Some(b)) if !beyond(high, b, a));
                set(Confluence::Multi, held.into());
            }
            if let Some((ms, h, hc)) = x.htf.filter(|h| !h.1.is_empty()) {
                // How many of the higher-timeframe bars have closed by the newer swing.
                let n = h.partition_point(|b| b.time_ms + ms <= d.to.time);
                if on(Confluence::Zone) {
                    set(Confluence::Zone, htf_array(h, n, high, d.to.price, bars[d.to.index].close).map_or(Met::No, Met::Array));
                }
                if on(Confluence::Premium) {
                    set(Confluence::Premium, in_premium(h, n, len, high, d.to.price).unwrap_or(false).into());
                }
                if on(Confluence::Bias) {
                    set(Confluence::Bias, (htf_bias(h, n, len) == Some(d.kind)).into());
                }
                if on(Confluence::Fractal) {
                    let found = htf_smts.get_or_insert_with(|| find_smt(h, hc, len, h.len(), false));
                    set(Confluence::Fractal, found.iter().any(|m| m.kind == d.kind && m.to.time <= d.to.time && d.to.time < m.to.time + ms).into());
                }
            }
            d.confluences = out;
            d
        })
        .collect()
}

/// Met and counted confluences of a scored SMT.
pub fn confluence_score(d: &Smt) -> (usize, usize) {
    let all = d.confluences.iter().flatten();
    (all.clone().filter(|&&v| v != Met::No).count(), all.count())
}

/// Whether a scored SMT holds every Required confluence and at least `min` of those counted.
pub fn passes_confluences(d: &Smt, c: &ConfluenceSettings) -> bool {
    let missed = d.confluences.iter().zip(c.modes).any(|(v, m)| m == Mode::Required && *v == Some(Met::No));
    let (met, of) = confluence_score(d);
    !missed && met >= c.min.min(of)
}

#[derive(Debug, Clone)]
pub struct Settings {
    symbol: String,
    symbol2: String,
    htf: String,
    length: usize,
    lookback: usize,
    fvg: bool,
    remove_broken: bool,
    merge: bool,
    realtime: bool,
    faster: bool,
    confluence: ConfluenceSettings,
    bear: Option<String>,
    bull: Option<String>,
    label: Option<(String, TextSize)>,
}

fn settings(given: &Inputs) -> Settings {
    let v = Values::new(given, &inputs());
    let mode = |k: Confluence| match v.s(&format!("cf_{}", k.key())).as_str() {
        "Required" => Mode::Required,
        "Score" => Mode::Score,
        _ => Mode::Off,
    };
    Settings {
        symbol: v.s("symbol").trim().into(),
        symbol2: v.s("symbol2").trim().into(),
        htf: v.s("htf"),
        length: v.count("length", 1.0).min(1000),
        lookback: v.count("lookback", 10.0).min(100_000),
        fvg: v.b("fvg_show"),
        remove_broken: v.b("remove_broken"),
        merge: v.b("merge"),
        realtime: v.b("realtime"),
        faster: v.b("faster"),
        confluence: ConfluenceSettings {
            modes: Confluence::ALL.map(mode),
            min: v.count("cf_min", 0.0),
            mss_bars: v.count("mss_bars", 1.0),
            corr_length: v.count("corr_len", 10.0),
            corr_min: v.n("corr_min"),
            shortfall: v.n("shortfall_atr").max(0.0),
        },
        bear: v.b("bear_show").then(|| v.s("bear_color")),
        bull: v.b("bull_show").then(|| v.s("bull_color")),
        label: v.b("label_show").then(|| (v.s("label_color"), text_size(&v.s("label_size")))),
    }
}

// shortcut: times read in UTC, the chart's default zone; the indicator is not told the chart's own zone.
fn time_text(t: i64) -> String {
    let (_, m, d) = civil_from_days(t.div_euclid(DAY));
    let minute = t.rem_euclid(DAY) / MINUTE;
    format!("{m:02}-{d:02} {:02}:{:02} UTC", minute / 60, minute % 60)
}

fn duration_text(ms: i64) -> String {
    let m = (ms as f64 / 60_000.0).round() as i64;
    if m < 60 {
        format!("{m}m")
    } else if m % 60 != 0 {
        format!("{}h {}m", m / 60, m % 60)
    } else {
        format!("{}h", m / 60)
    }
}

/// The confluences an SMT holds, as tooltip text.
fn met_text(d: &Smt) -> String {
    let met: Vec<String> = Confluence::ALL
        .into_iter()
        .zip(d.confluences)
        .filter_map(|(k, v)| {
            Some(match v? {
                Met::No => return None,
                Met::Pool(p) => format!("sweep of {}", ["previous day", "Asia session", "London session", "equal swings", "major swing"][p as usize]),
                Met::Array(a) => format!("HTF {}", ["fair value gap", "order block", "breaker"][a as usize]),
                Met::Yes => ["sweep", "kill zone", "structure shift", "correlation", "clear divergence", "second symbol", "HTF", "premium / discount", "HTF bias", "fractal SMT"][k as usize].into(),
            })
        })
        .collect();
    if met.is_empty() { "none".into() } else { met.join(", ") }
}

/// The lines and labels of the divergences.
fn render(list: &[Smt], s: &Settings, name: &str, timeframe: &str) -> Output {
    let mut out = Output::default();
    for d in list {
        let bear = d.kind == Kind::Bearish;
        let Some(color) = (if bear { &s.bear } else { &s.bull }) else { continue };
        let f = if d.fvg { "f" } else { "" };
        let word = if bear { "bearish" } else { "bullish" };
        let id = format!("smt{f}.{word}.{}.{}", d.from.time, d.to.time);
        out.lines.push(Line { id: id.clone(), xloc: XLoc::Bar, x1: d.from.index as f64, y1: d.from.price, x2: d.to.index as f64, y2: d.to.price, color: color.clone(), width: 1.0, ..Line::default() });
        let Some((text_color, size)) = &s.label else { continue };
        let (met, of) = confluence_score(d);
        let score = (of > 0).then(|| format!("{met}/{of}"));
        let mut tooltip = vec![
            format!("{} {timeframe} SMT formed", if bear { "Bearish" } else { "Bullish" }),
            format!("From: {} @ {} - {} @ {}", price_text(d.from.price), time_text(d.from.time), price_text(d.to.price), time_text(d.to.time)),
            format!("Duration: {}", duration_text(d.to.time - d.from.time)),
        ];
        if d.fvg {
            tooltip.push("FVG based".into());
        }
        let tag = if d.fvg { "SMT(F)" } else { "SMT" };
        let text = match &score {
            Some(score) => {
                tooltip.push(format!("Confluences {score}: {}", met_text(d)));
                format!("{tag} {score} - {name}")
            }
            None => format!("{tag} - {name}"),
        };
        out.labels.push(Label {
            id: format!("{id}.label"),
            xloc: XLoc::Bar,
            x: (d.from.index + d.to.index) as f64 / 2.0,
            y: (d.from.price + d.to.price) / 2.0,
            text,
            tooltip: Some(tooltip.join("\n")),
            style: if bear { LabelStyle::Down } else { LabelStyle::Up },
            text_color: text_color.clone(),
            size: *size,
            ..Label::default()
        });
    }
    out
}

struct Comparison {
    ticker: String,
    bars: Vec<Ohlcv>,
    /// The comparison moves against the chart, so its bars are kept upside down.
    inverted: bool,
    bars2: Vec<Ohlcv>,
    /// Higher-timeframe bar length, the chart's bars and the comparison's.
    htf: Option<(i64, Vec<Ohlcv>, Vec<Ohlcv>)>,
}

struct Pending {
    id: u64,
    ticker: String,
    second: bool,
    /// The higher timeframe's bar length when its bars were asked for, and whether the comparison's were.
    htf: Option<(i64, bool)>,
    last_time: i64,
}

type Drawn = (usize, Option<(i64, u64, u64)>, usize, Option<(i64, u64, u64)>, usize, usize);

#[derive(Default)]
pub struct SmtIndicator {
    settings: Option<Settings>,
    comp: Option<Comparison>,
    /// The last chart bar time the comparison was asked for.
    asked: Option<i64>,
    /// When to ask once more: the terminal had no bars yet of a market it had not shown before.
    retry_at: Option<i64>,
    pending: Option<Pending>,
    next_id: u64,
    drawn: Option<(Drawn, Output)>,
}

impl SmtIndicator {
    fn ask(&mut self, ctx: &Context, s: &Settings, last_time: i64) -> Option<Fetch> {
        (self.asked, self.retry_at) = (Some(last_time), None);
        let own = &ctx.symbol[prefix(ctx.symbol).len()..];
        let wanted = if s.symbol.is_empty() { paired_symbol(own)? } else { s.symbol.clone() };
        let htf_on = [Confluence::Zone, Confluence::Premium, Confluence::Bias, Confluence::Fractal].iter().any(|&k| s.confluence.modes[k as usize] != Mode::Off);
        let htf_tf = htf_timeframe(&s.htf, ctx.timeframe);
        let htf_ms = timeframe_seconds(htf_tf) * 1000;
        // Closed higher-timeframe candles only change once its newest candle has closed.
        let last_htf = self.comp.as_ref().and_then(|c| c.htf.as_ref()).and_then(|h| h.1.last());
        let due = htf_on && last_htf.is_none_or(|b| last_time >= b.time_ms + htf_ms);
        let fractal = s.confluence.modes[Confluence::Fractal as usize] != Mode::Off;
        let to = (!ctx.live).then_some(last_time);
        let limit = s.lookback + s.length * 2 + 5;
        let htf_limit = ((s.lookback as i64 * timeframe_seconds(ctx.timeframe) * 1000 + htf_ms - 1) / htf_ms) as usize + 150;
        let request = |symbol: &str, timeframe: &str, limit| Request { symbol: symbol.into(), timeframe: timeframe.into(), limit, from: None, to };
        let mut requests = vec![request(&wanted, ctx.timeframe, limit)];
        if !s.symbol2.is_empty() {
            requests.push(request(&s.symbol2, ctx.timeframe, limit));
        }
        if due {
            requests.push(request(ctx.symbol, htf_tf, htf_limit));
            if fractal {
                requests.push(request(&wanted, htf_tf, htf_limit));
            }
        }
        self.next_id += 1;
        self.pending = Some(Pending { id: self.next_id, ticker: wanted, second: !s.symbol2.is_empty(), htf: due.then_some((htf_ms, fractal)), last_time });
        Some(Fetch { id: self.next_id, requests })
    }
}

impl Indicator for SmtIndicator {
    fn set_inputs(&mut self, given: &Inputs, _timeframe: &str) {
        self.settings = Some(settings(given));
        (self.comp, self.asked, self.pending, self.drawn) = (None, None, None, None);
    }

    fn reset(&mut self) {
        self.drawn = None;
    }

    fn resume(&mut self) {
        // Ask again: the comparison may have moved while hidden.
        (self.asked, self.drawn) = (None, None);
    }

    fn update(&mut self, ctx: &Context) -> Output {
        let Some(s) = self.settings.clone() else { return Output::default() };
        let Some(last) = ctx.bars.last() else { return Output::default() };
        let due = self.asked != Some(last.time_ms) || self.retry_at.is_some_and(|at| ctx.live && ctx.now_ms >= at);
        let fetch = if self.pending.is_none() && due { self.ask(ctx, &s, last.time_ms) } else { None };
        // A live chart's last bar is still forming: only faster detection reads it.
        let bars = if ctx.live && !s.faster { &ctx.bars[..ctx.bars.len() - 1] } else { ctx.bars };
        let end = |b: Option<&Ohlcv>| b.map(|b| (b.time_ms, b.high.to_bits(), b.low.to_bits()));
        let comp = self.comp.as_ref();
        let key: Drawn = (
            bars.len(),
            end(bars.last()),
            comp.map_or(0, |c| c.bars.len()),
            end(comp.and_then(|c| c.bars.last())),
            comp.map_or(0, |c| c.bars2.len()),
            comp.and_then(|c| c.htf.as_ref()).map_or(0, |h| h.1.len()),
        );
        if self.drawn.as_ref().is_none_or(|d| d.0 != key) {
            let mut list = Vec::new();
            if let Some(c) = comp {
                let (len, lookback) = (s.length, s.lookback);
                list = find_smt(bars, &c.bars, len, lookback, s.realtime);
                if s.fvg {
                    list.extend(find_fvg_smt(bars, &c.bars, len, lookback, s.realtime));
                }
                if s.remove_broken {
                    list = without_broken(list, bars, &c.bars);
                }
                // Filter before merging, so a weak newer SMT does not hide a strong one on the same extreme.
                if s.confluence.modes.iter().any(|&m| m != Mode::Off) {
                    let extra = Extra { comp2: &c.bars2, htf: c.htf.as_ref().map(|h| (h.0, h.1.as_slice(), h.2.as_slice())) };
                    list = score_smts(list, bars, &c.bars, len, lookback, timeframe_seconds(ctx.timeframe), &s.confluence, extra);
                    list.retain(|d| passes_confluences(d, &s.confluence));
                }
                if s.merge {
                    list = merge_smts(&list);
                }
            }
            let ticker = comp.map_or("", |c| &c.ticker[prefix(&c.ticker).len()..]);
            self.drawn = Some((key, render(&list, &s, ticker, &timeframe_name(ctx.timeframe))));
        }
        let mut out = self.drawn.as_ref().map(|d| d.1.clone()).unwrap_or_default();
        out.fetch.extend(fetch);
        if let Some(c) = self.comp.as_ref().filter(|_| s.faster && ctx.live) {
            out.stream = Some(Request { symbol: c.ticker.clone(), timeframe: ctx.timeframe.into(), limit: 0, from: None, to: None });
        }
        out
    }

    fn supply(&mut self, ctx: &Context, id: u64, answers: Vec<Vec<Ohlcv>>) {
        if self.pending.as_ref().is_none_or(|p| p.id != id) {
            return;
        }
        let Some(p) = self.pending.take() else { return };
        let mut answers = answers.into_iter();
        let mut next = || answers.next().unwrap_or_default();
        let bars = next();
        let bars2 = if p.second { next() } else { Vec::new() };
        let htf_chart = if p.htf.is_some() { next() } else { Vec::new() };
        let htf_comp = if p.htf.is_some_and(|h| h.1) { next() } else { Vec::new() };
        self.retry_at = bars.is_empty().then_some(ctx.now_ms + RETRY_MS);
        // A failed answer keeps what an earlier one gave.
        if bars.is_empty() && self.comp.is_some() {
            return;
        }
        let inverted = !bars.is_empty() && moves_opposite(ctx.bars, &bars);
        let up_to = |mut list: Vec<Ohlcv>| {
            if !ctx.live {
                list.retain(|b| b.time_ms <= p.last_time);
            }
            list
        };
        let read = |list: Vec<Ohlcv>, flip: bool| up_to(if flip { list.into_iter().map(flip_bar).collect() } else { list });
        let old = self.comp.take();
        let (old2, old_htf) = old.map_or((Vec::new(), None), |c| (c.bars2, c.htf));
        let htf_on = self.settings.as_ref().is_some_and(|s| [6, 7, 8, 9].iter().any(|&i| s.confluence.modes[i] != Mode::Off));
        let bars2 = if !bars2.is_empty() {
            let flip = moves_opposite(ctx.bars, &bars2);
            read(bars2, flip)
        } else if p.second {
            old2
        } else {
            Vec::new()
        };
        let htf = match p.htf {
            Some((ms, _)) if !htf_chart.is_empty() => Some((ms, up_to(htf_chart), read(htf_comp, inverted))),
            _ => old_htf.filter(|_| htf_on),
        };
        self.comp = Some(Comparison { ticker: p.ticker, bars: read(bars, inverted), inverted, bars2, htf });
    }

    fn stream_bar(&mut self, raw: Ohlcv) {
        let Some(c) = &mut self.comp else { return };
        let bar = if c.inverted { flip_bar(raw) } else { raw };
        match c.bars.last_mut() {
            Some(last) if bar.time_ms == last.time_ms => *last = bar,
            Some(last) if bar.time_ms < last.time_ms => {}
            _ => c.bars.push(bar),
        }
    }
}
