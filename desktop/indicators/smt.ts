import {
    msg,
    type NativeIndicator,
    type NativeIndicatorContext,
    type NativeIndicatorDescriptor,
    type NativeIndicatorOutput,
    type InputValue,
    type OHLCV,
    type BarRange,
    type DrawingLine,
    type DrawingLabel,
    type BoxTextSize,
} from '../../src/plugin';
import { sourceText } from '../../src/core/i18n/text';
import { num, str, bool } from '../../src/core/native-indicators/classics/define';
import { COLOR, fade, schema, defaults, textSize, priceText, zoneOffset, wallClock, timeframeSeconds } from './shared';
import { timeframeName } from './htf-candles';

export const SMT_TYPE = 'smt-divergence';

const G = { confluence: 'Confluences', bearish: 'Bearish', bullish: 'Bullish', label: 'Label' } as const;
const GROUPS = {
    [G.confluence]: msg('desktop.smt.group.confluence', 'Confluences'),
    [G.bearish]: msg('desktop.smt.group.bearish', 'Bearish (highs)'),
    [G.bullish]: msg('desktop.smt.group.bullish', 'Bullish (lows)'),
    [G.label]: msg('desktop.smt.group.label', 'Label'),
};

const MODES = ['Off', 'Score', 'Required'];

const INPUTS = schema(
    [
        {
            key: 'symbol',
            title: msg('desktop.smt.symbol', 'Comparison symbol'),
            type: 'symbol',
            defval: '',
            tooltip: msg('desktop.smt.symbol.tip', 'The correlated symbol to compare swings with. Empty picks the usual pair of the chart symbol: NAS100 and SP500, US30 with SP500, XAUUSD and XAGUSD, EURUSD and GBPUSD. A symbol that moves against the chart, such as a dollar index against EURUSD, is read upside down.'),
        },
        {
            key: 'symbol2',
            title: msg('desktop.smt.symbol2', 'Second comparison symbol'),
            type: 'symbol',
            defval: '',
            tooltip: msg('desktop.smt.symbol2.tip', 'An optional third symbol for the Second symbol confluence: it also fails to make the new high or low, so only one of the three does.'),
        },
        { key: 'length', title: msg('desktop.smt.length', 'Swing length'), type: 'int', defval: 2, min: 1, max: 20, tooltip: msg('desktop.smt.length.tip', 'Bars on each side of a swing high or low; a swing is confirmed once this many bars closed after it.') },
        { key: 'lookback', title: msg('desktop.smt.lookback', 'Bars back'), type: 'int', defval: 300, min: 10, max: 5000 },
        { key: 'fvg_show', title: msg('desktop.smt.fvg', 'FVG based SMTs'), type: 'bool', defval: true, tooltip: msg('desktop.smt.fvg.tip', 'Also mark SMTs where one symbol trades back into a fair value gap both left at the same time and the other does not. Labeled SMT(F).') },
        { key: 'remove_broken', title: msg('desktop.smt.removeBroken', 'Remove broken SMTs'), type: 'bool', defval: true, tooltip: msg('desktop.smt.removeBroken.tip', 'Take an SMT off the chart once the symbol that held back trades through the level it failed to reach: the two agree again.') },
        { key: 'merge', title: msg('desktop.smt.merge', 'Merge SMTs'), type: 'bool', defval: true, tooltip: msg('desktop.smt.merge.tip', 'Draw one line for SMTs that share the same extreme, the highest high or the lowest low, keeping the newest.') },
        { key: 'realtime', title: msg('desktop.smt.realtime', 'Work in realtime'), type: 'bool', defval: false, tooltip: msg('desktop.smt.realtime.tip', 'Treat the newest high or low as a swing before the bars after it confirm it. Finds SMTs sooner; some disappear when the swing does not hold.') },
        { key: 'faster', title: msg('desktop.smt.faster', 'Faster detection'), type: 'bool', defval: false, tooltip: msg('desktop.smt.faster.tip', 'Include the forming candle of both symbols and recompute on every tick. Finds SMTs sooner but costs more, and some break right away.') },
        {
            key: 'cf_min',
            title: msg('desktop.smt.cf.min', 'Minimum confluences'),
            type: 'int',
            defval: 0,
            min: 0,
            max: 10,
            group: G.confluence,
            tooltip: msg('desktop.smt.cf.min.tip', 'Show an SMT only when at least this many of the confluences set to Score or Required hold, and every Required one does. Confluences that do not apply on the timeframe are left out of the count.'),
        },
        { key: 'cf_sweep', title: msg('desktop.smt.cf.sweep', 'Liquidity sweep'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.sweep.tip', 'The symbol that made the new extreme took liquidity on the way: the previous day high or low, the last Asia (20:00-00:00) or London (02:00-05:00) session high or low in New York time, equal highs or lows, or a major swing, none of them taken before.') },
        { key: 'cf_time', title: msg('desktop.smt.cf.time', 'Kill zone'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.time.tip', 'The newer swing forms in a New York time kill zone: London 02:00-05:00, New York AM 07:00-11:00 or New York PM 13:30-16:00. Counts on timeframes up to 1 hour.') },
        { key: 'cf_mss', title: msg('desktop.smt.cf.mss', 'Structure shift'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, inline: 'mss', tooltip: msg('desktop.smt.cf.mss.tip', 'Within this many bars after the newer swing, and before trading past it, a candle closes through the last opposite swing between the two swings, with a displacement candle, a body 1.5 times the recent average, on the way.') },
        { key: 'mss_bars', title: '', type: 'int', defval: 20, min: 1, max: 500, group: G.confluence, inline: 'mss' },
        { key: 'cf_corr', title: msg('desktop.smt.cf.corr', 'Correlation'), type: 'string', defval: 'Off', options: MODES, group: G.confluence, inline: 'corr', tooltip: msg('desktop.smt.cf.corr.tip', 'The bar-to-bar returns of the two symbols over this many bars up to the newer swing correlate at least this much. A low value means the two moved apart, not that one held back.') },
        { key: 'corr_len', title: '', type: 'int', defval: 50, min: 10, max: 1000, group: G.confluence, inline: 'corr' },
        { key: 'corr_min', title: '', type: 'float', defval: 0.7, min: -1, max: 1, step: 0.05, group: G.confluence, inline: 'corr' },
        { key: 'cf_shortfall', title: msg('desktop.smt.cf.shortfall', 'Clear divergence'), type: 'string', defval: 'Off', options: MODES, group: G.confluence, inline: 'shortfall', tooltip: msg('desktop.smt.cf.shortfall.tip', 'The symbol that held back stays at least this many average true ranges (14 bars, its own) short of the level it failed to reach. A miss by a few ticks is noise.') },
        { key: 'shortfall_atr', title: '', type: 'float', defval: 0.25, min: 0, max: 10, step: 0.05, group: G.confluence, inline: 'shortfall' },
        { key: 'cf_multi', title: msg('desktop.smt.cf.multi', 'Second symbol'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.multi.tip', 'The second comparison symbol holds back too, so only one of the three symbols makes the new high or low. Counts once a second symbol is set.') },
        {
            key: 'htf',
            title: msg('desktop.smt.htf', 'Higher timeframe'),
            type: 'string',
            defval: 'Auto',
            options: ['Auto', '15m', '1h', '4h', '1D', '1W'],
            group: G.confluence,
            tooltip: msg('desktop.smt.htf.tip', 'The timeframe the four confluences below read. Auto takes 1 hour under 15 minutes, 4 hours under 1 hour, 1 day under 4 hours and 1 week above. Only its closed candles count.'),
        },
        { key: 'cf_zone', title: msg('desktop.smt.cf.zone', 'HTF PD array'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.zone.tip', 'The newer swing trades into a higher-timeframe fair value gap, order block or breaker facing it, one the price has not closed through, and its candle closes back short of the far edge.') },
        { key: 'cf_premium', title: msg('desktop.smt.cf.premium', 'Premium / discount'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.premium.tip', 'A bearish SMT forms above the middle of the higher-timeframe range between its last swing high and swing low, a bullish one below it.') },
        { key: 'cf_bias', title: msg('desktop.smt.cf.bias', 'HTF bias'), type: 'string', defval: 'Score', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.bias.tip', 'The SMT points the way of the higher timeframe: bearish after its last close below a swing low, bullish after its last close above a swing high.') },
        { key: 'cf_fractal', title: msg('desktop.smt.cf.fractal', 'Fractal SMT'), type: 'string', defval: 'Required', options: MODES, group: G.confluence, tooltip: msg('desktop.smt.cf.fractal.tip', 'The higher timeframe shows an SMT of the same direction whose newer swing candle holds this one. It counts once the higher-timeframe swing is confirmed.') },
        { key: 'bear_show', title: msg('desktop.smt.show', 'Show'), type: 'bool', defval: true, group: G.bearish, inline: 'bear' },
        { key: 'bear_color', title: '', type: 'color', defval: COLOR.black, group: G.bearish, inline: 'bear' },
        { key: 'bull_show', title: msg('desktop.smt.show', 'Show'), type: 'bool', defval: true, group: G.bullish, inline: 'bull' },
        { key: 'bull_color', title: '', type: 'color', defval: COLOR.black, group: G.bullish, inline: 'bull' },
        { key: 'label_show', title: msg('desktop.smt.label', 'Label'), type: 'bool', defval: true, group: G.label, inline: 'label' },
        { key: 'label_color', title: '', type: 'color', defval: fade(COLOR.black, 20), group: G.label, inline: 'label' },
        { key: 'label_size', title: '', type: 'string', defval: 'small', options: ['tiny', 'small', 'normal', 'large', 'huge'], group: G.label, inline: 'label' },
    ],
    GROUPS,
);

export const smtInputs = () => INPUTS;

const TEXT = {
    label: msg('desktop.smt.labelText', 'SMT - {symbol}'),
    fvgLabel: msg('desktop.smt.fvgLabelText', 'SMT(F) - {symbol}'),
    fvgBased: msg('desktop.smt.tip.fvg', 'FVG based'),
    bearish: msg('desktop.smt.tip.bearish', 'Bearish {timeframe} SMT formed'),
    bullish: msg('desktop.smt.tip.bullish', 'Bullish {timeframe} SMT formed'),
    range: msg('desktop.smt.tip.range', 'From: {from} - {to}'),
    duration: msg('desktop.smt.tip.duration', 'Duration: {duration}'),
    scoreLabel: msg('desktop.smt.scoreLabelText', 'SMT {score} - {symbol}'),
    fvgScoreLabel: msg('desktop.smt.fvgScoreLabelText', 'SMT(F) {score} - {symbol}'),
    confluences: msg('desktop.smt.tip.confluences', 'Confluences {score}: {list}'),
    none: msg('desktop.smt.tip.none', 'none'),
};

const CONFLUENCE_TEXT = {
    sweep: msg('desktop.smt.tip.sweep', 'sweep of {pool}'),
    time: msg('desktop.smt.tip.time', 'kill zone'),
    mss: msg('desktop.smt.tip.mss', 'structure shift'),
    corr: msg('desktop.smt.tip.corr', 'correlation'),
    shortfall: msg('desktop.smt.tip.shortfall', 'clear divergence'),
    zone: msg('desktop.smt.tip.zone', 'HTF {zone}'),
    premium: msg('desktop.smt.tip.premium', 'premium / discount'),
    bias: msg('desktop.smt.tip.bias', 'HTF bias'),
    fractal: msg('desktop.smt.tip.fractal', 'fractal SMT'),
    multi: msg('desktop.smt.tip.multi', 'second symbol'),
};
const ZONE_TEXT = {
    fvg: msg('desktop.smt.zone.fvg', 'fair value gap'),
    ob: msg('desktop.smt.zone.ob', 'order block'),
    breaker: msg('desktop.smt.zone.breaker', 'breaker'),
};
const POOL_TEXT = {
    day: msg('desktop.smt.pool.day', 'previous day'),
    asia: msg('desktop.smt.pool.asia', 'Asia session'),
    london: msg('desktop.smt.pool.london', 'London session'),
    equal: msg('desktop.smt.pool.equal', 'equal swings'),
    swing: msg('desktop.smt.pool.swing', 'major swing'),
};

/** Usual correlated pairs, matched inside the chart ticker so a broker suffix carries over. */
const PAIRS: ReadonlyArray<readonly [string, string]> = [
    ['NAS100', 'SP500'],
    ['SP500', 'NAS100'],
    ['US100', 'US500'],
    ['US500', 'US100'],
    ['US30', 'SP500'],
    ['XAUUSD', 'XAGUSD'],
    ['XAGUSD', 'XAUUSD'],
    ['EURUSD', 'GBPUSD'],
    ['GBPUSD', 'EURUSD'],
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

export interface SmtPoint {
    index: number;
    time: number;
    price: number;
}
export interface Smt {
    kind: 'bearish' | 'bullish';
    from: SmtPoint;
    to: SmtPoint;
    /** Found through a fair value gap rather than two swings. */
    fvg?: true;
    /** The symbol that held back, and the price it failed to reach (for an SMT(F), its untapped gap's edge). */
    laggard: 'chart' | 'comp';
    level: number;
    /** Set once scored, see {@link scoreSmts}. */
    confluences?: Confluences;
}

export const CONFLUENCES = ['sweep', 'time', 'mss', 'corr', 'shortfall', 'multi', 'zone', 'premium', 'bias', 'fractal'] as const;
export type ConfluenceKey = (typeof CONFLUENCES)[number];
export type ConfluenceMode = 'off' | 'score' | 'required';
/** The liquidity a sweep took, see {@link sweptPool}. */
export type Pool = keyof typeof POOL_TEXT;
/** The higher-timeframe array a swing trades into, see {@link htfArray}. */
export type Zone = keyof typeof ZONE_TEXT;
/** Per confluence: whether it holds (a sweep names the pool it took, a PD array its kind). Absent when off or not applicable. */
export type Confluences = Partial<Record<ConfluenceKey, boolean | Pool | Zone>>;

/** What the confluences read besides the chart and the comparison. */
export interface SmtExtra {
    /** The second comparison symbol's bars, on the chart's timeframe. */
    comp2?: readonly OHLCV[];
    /** The chart's and the comparison's bars on the higher timeframe, `ms` long each. */
    htf?: { ms: number; chart: readonly OHLCV[]; comp: readonly OHLCV[] };
}

export interface ConfluenceSettings {
    modes: Record<ConfluenceKey, ConfluenceMode>;
    min: number;
    mssBars: number;
    corrLength: number;
    corrMin: number;
    /** In average true ranges. */
    shortfall: number;
}

/**
 * Swing highs (or lows): above (below) the `len` bars before it and not exceeded by the `len` bars
 * after it. `early` also takes the newest bars, before all `len` bars after them exist.
 */
export function swings(bars: readonly OHLCV[], len: number, high: boolean, from = 0, early = false): number[] {
    const out: number[] = [];
    for (let i = Math.max(len, from); i < bars.length && (early || i + len < bars.length); i++) {
        const v = high ? bars[i]!.high : bars[i]!.low;
        let ok = true;
        for (let k = 1; k <= len && ok; k++) {
            const l = high ? bars[i - k]!.high : bars[i - k]!.low;
            const after = bars[i + k];
            ok = high ? l < v && (!after || after.high <= v) : l > v && (!after || after.low >= v);
        }
        if (ok) out.push(i);
    }
    return out;
}

/**
 * The SMTs still standing: one is broken once its laggard trades through the level it failed to
 * reach (touches it, for a gap) after the swing, as the two symbols agree again.
 */
export function withoutBroken(list: readonly Smt[], bars: readonly OHLCV[], comp: readonly OHLCV[]): Smt[] {
    const byTime = new Map(comp.map((b) => [b.time, b]));
    return list.filter((d) => {
        const high = d.kind === 'bearish';
        for (let k = d.to.index + 1; k < bars.length; k++) {
            const b = d.laggard === 'chart' ? bars[k] : byTime.get(bars[k]!.time);
            if (!b) continue;
            const v = high ? b.high : b.low;
            if ((high ? v > d.level : v < d.level) || (d.fvg && v === d.level)) return false;
        }
        return true;
    });
}

/** One SMT per extreme: of those whose most extreme end (highest high, lowest low) is the same bar, the newest. */
export function mergeSmts(list: readonly Smt[]): Smt[] {
    const kept = new Map<string, Smt>();
    for (const d of list) {
        const fromIsEnd = d.kind === 'bearish' ? d.from.price >= d.to.price : d.from.price <= d.to.price;
        const key = `${d.kind}.${d.fvg ? 'f' : ''}.${(fromIsEnd ? d.from : d.to).index}`;
        const k = kept.get(key);
        if (!k || d.to.index > k.to.index || (d.to.index === k.to.index && d.from.index < k.from.index)) kept.set(key, d);
    }
    return [...kept.values()];
}

/**
 * SMT divergences between the chart's bars and a correlated symbol's: two swing highs (lows) of the
 * chart, joined by a line no bar between them pokes through, where exactly one of the two symbols
 * made the higher high (lower low). The comparison's swing value is its extreme over the same bar
 * times, up to `len` bars either side as correlated swings often land a bar apart, the two windows
 * never sharing a bar. Each swing pairs with its newest diverging partner within the last
 * `lookback` bars. `early` takes unconfirmed swings at the end too (see {@link swings}).
 */
export function findSmt(bars: readonly OHLCV[], comp: readonly OHLCV[], len: number, lookback: number, early = false): Smt[] {
    const byTime = new Map(comp.map((b) => [b.time, b]));
    const from = Math.max(0, bars.length - lookback);
    const out: Smt[] = [];
    for (const high of [true, false]) {
        const price = (i: number) => (high ? bars[i]!.high : bars[i]!.low);
        // `a` beyond `b` in this side's direction: higher for highs, lower for lows.
        const beyond = (a: number, b: number) => (high ? a > b : a < b);
        const compAt = (i: number, r: number): number | null => {
            let v: number | null = null;
            for (let k = Math.max(0, i - r); k <= Math.min(bars.length - 1, i + r); k++) {
                const c = byTime.get(bars[k]!.time);
                if (!c) continue;
                const x = high ? c.high : c.low;
                if (v === null || beyond(x, v)) v = x;
            }
            return v;
        };
        const piv = swings(bars, len, high, from, early);
        const isSwing = new Set(piv);
        for (const i2 of piv) {
            const p2 = price(i2);
            // Seen from the newer swing, a bar pokes through the line to an older one when it rises
            // (falls) more steeply than that swing does: track the steepest bar so far.
            let steepest = -Infinity;
            for (let i1 = i2 - 1; i1 >= from; i1--) {
                const p1 = price(i1);
                const slope = (high ? p1 - p2 : p2 - p1) / (i2 - i1);
                if (isSwing.has(i1) && slope >= steepest && i2 - i1 >= 2) {
                    const r = Math.min(len, Math.floor((i2 - i1 - 1) / 2));
                    const c1 = compAt(i1, r);
                    const c2 = compAt(i2, r);
                    if (c1 !== null && c2 !== null && beyond(p2, p1) !== beyond(c2, c1)) {
                        const chartLed = beyond(p2, p1);
                        out.push({
                            kind: high ? 'bearish' : 'bullish',
                            from: { index: i1, time: bars[i1]!.time, price: p1 },
                            to: { index: i2, time: bars[i2]!.time, price: p2 },
                            laggard: chartLed ? 'comp' : 'chart',
                            level: chartLed ? c1 : p1,
                        });
                        break;
                    }
                }
                if (slope > steepest) steepest = slope;
            }
        }
    }
    return out;
}

/**
 * FVG-based SMT divergences: both symbols leave a fair value gap on the same three bars, neither
 * trades back into its gap before a later swing low (high) of the chart, and around that swing,
 * `len` bars either side, exactly one of them taps its gap. The line runs from the low (high) of
 * the gap's middle bar to the swing. Each swing takes the newest such gap within `lookback` bars.
 */
export function findFvgSmt(bars: readonly OHLCV[], comp: readonly OHLCV[], len: number, lookback: number, early = false): Smt[] {
    const byTime = new Map(comp.map((b) => [b.time, b]));
    const other = bars.map((b) => byTime.get(b.time));
    const from = Math.max(0, bars.length - lookback);
    const out: Smt[] = [];
    for (const high of [true, false]) {
        // A bearish gap (price falls through it) is retested from below at swing highs; a bullish one from above at swing lows.
        const edge = (s: ReadonlyArray<OHLCV | undefined>, a: number): number | null => {
            const b0 = s[a];
            const b2 = s[a + 2];
            if (!b0 || !b2) return null;
            return high ? (b0.low > b2.high ? b2.high : null) : b0.high < b2.low ? b2.low : null;
        };
        const firstTap = (s: ReadonlyArray<OHLCV | undefined>, a: number, e: number): number => {
            for (let k = a + 3; k < s.length; k++) {
                const b = s[k];
                if (b && (high ? b.high >= e : b.low <= e)) return k;
            }
            return Infinity;
        };
        const gaps: Array<{ a: number; chart: number; comp: number; chartEdge: number; compEdge: number }> = [];
        for (let a = from; a + 2 < bars.length; a++) {
            const ce = edge(bars, a);
            const xe = ce === null ? null : edge(other, a);
            if (ce !== null && xe !== null) gaps.push({ a, chart: firstTap(bars, a, ce), comp: firstTap(other, a, xe), chartEdge: ce, compEdge: xe });
        }
        for (const i2 of swings(bars, len, high, from, early)) {
            for (let g = gaps.length - 1; g >= 0; g--) {
                const { a, chart, comp: c, chartEdge, compEdge } = gaps[g]!;
                if (a + 2 >= i2) continue;
                // Both still untapped as the swing begins; exactly one taps around it.
                if (chart < i2 - len || c < i2 - len) continue;
                const chartTapped = chart <= i2 + len;
                if (chartTapped === c <= i2 + len) continue;
                const p1 = high ? bars[a + 1]!.high : bars[a + 1]!.low;
                const p2 = high ? bars[i2]!.high : bars[i2]!.low;
                out.push({
                    kind: high ? 'bearish' : 'bullish',
                    from: { index: a + 1, time: bars[a + 1]!.time, price: p1 },
                    to: { index: i2, time: bars[i2]!.time, price: p2 },
                    fvg: true,
                    laggard: chartTapped ? 'comp' : 'chart',
                    level: chartTapped ? compEdge : chartEdge,
                });
                break;
            }
        }
    }
    return out;
}

const NY = zoneOffset('America/New_York');
const MINUTE = 60_000;
const DAY = 86_400_000;
/** Kill zones in New York minutes of the day: London, New York AM with its 10:00 silver bullet, New York PM. */
const KILL_ZONES: ReadonlyArray<readonly [number, number]> = [
    [120, 300],
    [420, 660],
    [810, 960],
];

/** Mean true range of the `n` bars up to `i`. */
export function atr(s: readonly OHLCV[], i: number, n = 14): number {
    const from = Math.max(0, i - n + 1);
    let sum = 0;
    for (let k = from; k <= i; k++) {
        const b = s[k]!;
        const prev = s[k - 1]?.close;
        sum += prev === undefined ? b.high - b.low : Math.max(b.high, prev) - Math.min(b.low, prev);
    }
    return i >= from ? sum / (i - from + 1) : 0;
}

/**
 * The liquidity `s` takes as it trades from bar `at` to `extreme` (a high for `high`): the previous
 * New York day's high (`intraday`), the last finished Asia (20:00-00:00) or London (02:00-05:00)
 * session's (`sessions`), two swings within `tol` of each other, or a swing of `3 × len` bars, each
 * still untaken by the bars between it and `at`. The first of those it takes, or null.
 */
export function sweptPool(
    s: readonly OHLCV[],
    at: number,
    extreme: number,
    high: boolean,
    o: { from: number; len: number; tol: number; intraday: boolean; sessions: boolean },
): Pool | null {
    const start = s[at];
    if (!start) return null;
    const beyond = (a: number, b: number) => (high ? a > b : a < b);
    const swing = new Set(swings(s, o.len, high, o.from));
    const major = new Set(swings(s, o.len * 3, high, o.from));
    const now = start.time + NY(start.time);
    const today = Math.floor(now / DAY);
    const hits = new Set<Pool>();
    // Session pools lock onto the newest instance met walking back; `taken` is what came after it.
    const pools = new Map<Pool, { key: number; level: number; taken: number }>();
    const add = (pool: Pool, key: number, x: number, taken: number) => {
        const p = pools.get(pool);
        if (!p) pools.set(pool, { key, level: x, taken });
        else if (p.key === key && beyond(x, p.level)) p.level = x;
    };
    const newer: number[] = [];
    // Walking back, `taken` is the extreme of the bars between bar k and the sweep: once it is past
    // `extreme`, nothing older can be both untaken and taken now.
    let taken = high ? -Infinity : Infinity;
    for (let k = at - 1; k >= o.from && !beyond(taken, extreme); k--) {
        const b = s[k]!;
        const x = high ? b.high : b.low;
        const { minute, day } = wallClock(b.time, NY);
        if (o.intraday && day < today) add('day', day, x, taken);
        if (o.sessions && minute >= 1200 && now >= (day + 1) * DAY) add('asia', day, x, taken);
        if (o.sessions && minute >= 120 && minute < 300 && now >= day * DAY + 300 * MINUTE) add('london', day, x, taken);
        if (swing.has(k)) {
            for (const y of newer) {
                const level = beyond(x, y) ? x : y;
                if (Math.abs(x - y) <= o.tol && beyond(extreme, level) && !beyond(taken, level)) hits.add('equal');
            }
            if (major.has(k) && beyond(extreme, x) && !beyond(taken, x)) hits.add('swing');
            newer.push(x);
        }
        if (beyond(x, taken)) taken = x;
    }
    for (const [pool, p] of pools) if (beyond(extreme, p.level) && !beyond(p.taken, p.level)) hits.add(pool);
    return (['day', 'asia', 'london', 'equal', 'swing'] as const).find((p) => hits.has(p)) ?? null;
}

/**
 * Whether the chart shifts structure after an SMT's newer swing: within `within` bars, before
 * trading past that swing, a candle closes through the last opposite swing between the two swings
 * (their most extreme bar if there is none), and a displacement candle, a body 1.5 times the mean
 * of the 20 before the swing in that direction, comes on the way or with the break.
 */
export function shiftsStructure(bars: readonly OHLCV[], d: Smt, len: number, within: number): boolean {
    const bear = d.kind === 'bearish';
    const opposite = swings(bars, len, !bear, d.from.index + 1).filter((i) => i < d.to.index);
    let level = bear ? Infinity : -Infinity;
    if (opposite.length) level = bear ? bars[opposite[opposite.length - 1]!]!.low : bars[opposite[opposite.length - 1]!]!.high;
    else for (let k = d.from.index + 1; k < d.to.index; k++) level = bear ? Math.min(level, bars[k]!.low) : Math.max(level, bars[k]!.high);
    const n0 = Math.max(0, d.to.index - 20);
    let body = 0;
    for (let k = n0; k < d.to.index; k++) body += Math.abs(bars[k]!.close - bars[k]!.open);
    const big = (1.5 * body) / Math.max(1, d.to.index - n0);
    let displaced = false;
    for (let k = d.to.index + 1; k < bars.length && k <= d.to.index + within; k++) {
        const b = bars[k]!;
        if (bear ? b.high > d.to.price : b.low < d.to.price) return false;
        if (big > 0 && (bear ? b.open - b.close : b.close - b.open) >= big) displaced = true;
        if (bear ? b.close < level : b.close > level) return displaced;
    }
    return false;
}

/** Pearson correlation of the two symbols' bar-to-bar returns over the `n` chart bars up to `end`; null below 10 pairs. */
export function correlation(bars: readonly OHLCV[], comp: ReadonlyMap<number, OHLCV>, end: number, n: number): number | null {
    const xs: number[] = [];
    const ys: number[] = [];
    for (let k = Math.max(1, end - n + 1); k <= end; k++) {
        const a = comp.get(bars[k - 1]!.time);
        const b = comp.get(bars[k]!.time);
        if (!a || !b || !a.close || !bars[k - 1]!.close) continue;
        xs.push((bars[k]!.close - bars[k - 1]!.close) / Math.abs(bars[k - 1]!.close));
        ys.push((b.close - a.close) / Math.abs(a.close));
    }
    if (xs.length < 10) return null;
    const mean = (v: number[]) => v.reduce((a, b) => a + b, 0) / v.length;
    const mx = mean(xs);
    const my = mean(ys);
    let cov = 0;
    let vx = 0;
    let vy = 0;
    for (let i = 0; i < xs.length; i++) {
        cov += (xs[i]! - mx) * (ys[i]! - my);
        vx += (xs[i]! - mx) ** 2;
        vy += (ys[i]! - my) ** 2;
    }
    return vx && vy ? cov / Math.sqrt(vx * vy) : null;
}

/** Whether a comparison moves against the chart: its bar-to-bar returns correlate negatively over all the bars. */
export const movesOpposite = (bars: readonly OHLCV[], comp: readonly OHLCV[]): boolean =>
    (correlation(bars, new Map(comp.map((b) => [b.time, b])), bars.length - 1, bars.length) ?? 0) < 0;

/** A bar upside down, so a symbol that moves against the chart reads as one that moves with it. */
export const flipBar = (b: OHLCV): OHLCV => ({ ...b, open: -b.open, high: -b.low, low: -b.high, close: -b.close });

const HTF_CHOICES: Record<string, string> = { '15m': '15', '1h': '60', '4h': '240', '1D': 'D', '1W': 'W' };

/** The higher timeframe a choice names; Auto steps up from the chart's. */
export function htfTimeframe(choice: string, chart: string): string {
    const fixed = HTF_CHOICES[choice];
    if (fixed) return fixed;
    const sec = timeframeSeconds(chart);
    return sec < 900 ? '60' : sec < 3600 ? '240' : sec < 14_400 ? 'D' : 'W';
}

/** How many of the bars, `ms` long each, have closed by `t`. */
function closedBy(h: readonly OHLCV[], ms: number, t: number): number {
    let lo = 0;
    let hi = h.length;
    while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (h[mid]!.time + ms <= t) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}

/**
 * The higher-timeframe array a swing trades into, among the newest 100 of the first `n` bars of
 * `h`: a fair value gap, an order block (the last candle against a move whose next candle closes
 * past it) or a breaker (an opposite order block the price later closed through), facing the swing
 * (bearish ones for highs) and not closed through on their far side since. The swing's `extreme`
 * reaches the near edge and its candle's `close` stays short of the far edge. Null when none.
 */
export function htfArray(h: readonly OHLCV[], n: number, high: boolean, extreme: number, close: number): Zone | null {
    const from = Math.max(0, n - 100);
    const standing = (far: number, k: number) => {
        for (let j = k; j < n; j++) if (high ? h[j]!.close > far : h[j]!.close < far) return false;
        return true;
    };
    const hit = (lo: number, hi: number, k: number) => (high ? extreme >= lo && close <= hi : extreme <= hi && close >= lo) && standing(high ? hi : lo, k);
    for (let a = n - 3; a >= from; a--) {
        const b0 = h[a]!;
        const b2 = h[a + 2]!;
        if (high ? b0.low > b2.high && hit(b2.high, b0.low, a + 3) : b0.high < b2.low && hit(b0.high, b2.low, a + 3)) return 'fvg';
    }
    // An up candle before a close under its low is a bearish block; a down candle before a close over its high, a bullish one.
    const block = (k: number, bearish: boolean) => {
        const b = h[k]!;
        const next = h[k + 1]!;
        return bearish ? b.close > b.open && next.close < b.low : b.close < b.open && next.close > b.high;
    };
    for (let k = n - 2; k >= from; k--) if (block(k, high) && hit(h[k]!.low, h[k]!.high, k + 2)) return 'ob';
    for (let k = n - 2; k >= from; k--) {
        if (!block(k, !high)) continue;
        let j = k + 2;
        while (j < n && !(high ? h[j]!.close < h[k]!.low : h[j]!.close > h[k]!.high)) j++;
        if (j < n && hit(h[k]!.low, h[k]!.high, j + 1)) return 'breaker';
    }
    return null;
}

/**
 * Whether `price` sits in the premium half (for highs) or the discount half of the range between
 * the last swing high and swing low of `len` bars among the first `n` bars of `h`. Null without both.
 */
export function inPremium(h: readonly OHLCV[], n: number, len: number, high: boolean, price: number): boolean | null {
    const closed = h.slice(Math.max(0, n - 200), n);
    const hs = swings(closed, len, true);
    const ls = swings(closed, len, false);
    if (!hs.length || !ls.length) return null;
    const mid = (closed[hs[hs.length - 1]!]!.high + closed[ls[ls.length - 1]!]!.low) / 2;
    return high ? price > mid : price < mid;
}

/** The direction of the last close above a swing high (bullish) or below a swing low (bearish) among the first `n` bars of `h`. */
export function htfBias(h: readonly OHLCV[], n: number, len: number): Smt['kind'] | null {
    const closed = h.slice(Math.max(0, n - 300), n);
    const hs = new Set(swings(closed, len, true));
    const ls = new Set(swings(closed, len, false));
    let top: number | null = null;
    let bottom: number | null = null;
    let bias: Smt['kind'] | null = null;
    for (let k = 0; k < closed.length; k++) {
        // A swing counts from the bar that confirms it.
        if (hs.has(k - len)) top = closed[k - len]!.high;
        if (ls.has(k - len)) bottom = closed[k - len]!.low;
        const c = closed[k]!.close;
        if (top !== null && c > top) [bias, top] = ['bullish', null];
        if (bottom !== null && c < bottom) [bias, bottom] = ['bearish', null];
    }
    return bias;
}

/** The SMTs with their confluences read, on bars `tfSeconds` long. */
export function scoreSmts(
    list: readonly Smt[],
    bars: readonly OHLCV[],
    comp: readonly OHLCV[],
    len: number,
    lookback: number,
    tfSeconds: number,
    c: ConfluenceSettings,
    x: SmtExtra = {},
): Smt[] {
    const byTime = new Map(comp.map((b) => [b.time, b]));
    const byTime2 = new Map((x.comp2 ?? []).map((b) => [b.time, b]));
    let htfSmts: Smt[] | null = null;
    const series = (who: 'chart' | 'comp') => (who === 'chart' ? bars : comp);
    // A chart bar's index in the comparison: its first bar at or after that time.
    const indexIn = (who: 'chart' | 'comp', i: number): number => {
        if (who === 'chart') return i;
        const t = bars[i]!.time;
        let lo = 0;
        let hi = comp.length;
        while (lo < hi) {
            const mid = (lo + hi) >> 1;
            if (comp[mid]!.time < t) lo = mid + 1;
            else hi = mid;
        }
        return Math.min(lo, comp.length - 1);
    };
    const on = (k: ConfluenceKey) => c.modes[k] !== 'off';
    return list.map((d) => {
        const high = d.kind === 'bearish';
        // The same window around the newer swing that found the SMT.
        const r = d.fvg ? len : Math.min(len, Math.floor((d.to.index - d.from.index - 1) / 2));
        const w0 = d.to.index - r;
        const near = (get: (k: number) => OHLCV | undefined, i: number): number | null => {
            let v: number | null = null;
            for (let k = Math.max(0, i - r); k <= Math.min(bars.length - 1, i + r); k++) {
                const b = get(k);
                if (!b) continue;
                const x = high ? b.high : b.low;
                if (v === null || (high ? x > v : x < v)) v = x;
            }
            return v;
        };
        const extreme = (who: 'chart' | 'comp'): number | null => {
            let v: number | null = null;
            for (let k = w0; k <= Math.min(bars.length - 1, d.to.index + r); k++) {
                const b = who === 'chart' ? bars[k] : byTime.get(bars[k]!.time);
                if (!b) continue;
                const x = high ? b.high : b.low;
                if (v === null || (high ? x > v : x < v)) v = x;
            }
            return v;
        };
        const lag = d.laggard;
        const lead = lag === 'chart' ? 'comp' : 'chart';
        const out: Confluences = {};
        if (on('sweep')) {
            const e = extreme(lead);
            const s = series(lead);
            const at = indexIn(lead, w0);
            out.sweep = (e !== null && at > 0 && sweptPool(s, at, e, high, { from: Math.max(0, at - lookback), len, tol: 0.1 * atr(s, at), intraday: tfSeconds < 86_400, sessions: tfSeconds <= 3600 })) || false;
        }
        if (on('time') && tfSeconds <= 3600) {
            const { minute } = wallClock(d.to.time, NY);
            out.time = KILL_ZONES.some(([a, b]) => minute >= a && minute < b);
        }
        if (on('mss')) out.mss = shiftsStructure(bars, d, len, c.mssBars);
        if (on('corr')) {
            const x = correlation(bars, byTime, d.to.index, c.corrLength);
            out.corr = x !== null && x >= c.corrMin;
        }
        if (on('shortfall')) {
            const e = extreme(lag);
            const s = series(lag);
            const gap = e === null ? -Infinity : high ? d.level - e : e - d.level;
            out.shortfall = s.length > 0 && gap >= c.shortfall * atr(s, indexIn(lag, d.to.index));
        }
        if (on('multi') && byTime2.size) {
            // Read like the first comparison: its extreme around each of the chart's two swings.
            const get = (k: number) => byTime2.get(bars[k]!.time);
            const a = near(get, d.from.index);
            const b = near(get, d.to.index);
            out.multi = a !== null && b !== null && !(high ? b > a : b < a);
        }
        const htf = x.htf;
        if (htf?.chart.length) {
            const h = htf.chart;
            const n = closedBy(h, htf.ms, d.to.time);
            if (on('zone')) out.zone = htfArray(h, n, high, d.to.price, bars[d.to.index]!.close) ?? false;
            if (on('premium')) out.premium = inPremium(h, n, len, high, d.to.price) ?? false;
            if (on('bias')) out.bias = htfBias(h, n, len) === d.kind;
            if (on('fractal')) {
                htfSmts ??= findSmt(h, htf.comp, len, h.length);
                out.fractal = htfSmts.some((m) => m.kind === d.kind && m.to.time <= d.to.time && d.to.time < m.to.time + htf.ms);
            }
        }
        return { ...d, confluences: out };
    });
}

/** Met and counted confluences of a scored SMT. */
export function confluenceScore(d: Smt): { met: number; of: number } {
    const all = Object.values(d.confluences ?? {});
    return { met: all.filter(Boolean).length, of: all.length };
}

/** Whether a scored SMT holds every Required confluence and at least `min` of those counted. */
export function passesConfluences(d: Smt, c: ConfluenceSettings): boolean {
    const r = d.confluences ?? {};
    for (const k of CONFLUENCES) if (c.modes[k] === 'required' && k in r && !r[k]) return false;
    const { met, of } = confluenceScore(d);
    return met >= Math.min(c.min, of);
}

interface SmtSettings {
    symbol: string;
    symbol2: string;
    htf: string;
    length: number;
    lookback: number;
    fvg: boolean;
    removeBroken: boolean;
    merge: boolean;
    realtime: boolean;
    faster: boolean;
    confluence: ConfluenceSettings;
    bear: string | null;
    bull: string | null;
    label: { color: string; size: BoxTextSize } | null;
}

function smtSettings(inputs: Record<string, InputValue>): SmtSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    const n = (key: string) => num(inputs, key, Number(d[key]));
    const mode = (key: string): ConfluenceMode => (s(key) === 'Required' ? 'required' : s(key) === 'Score' ? 'score' : 'off');
    return {
        symbol: typeof inputs.symbol === 'string' ? inputs.symbol.trim() : '',
        symbol2: typeof inputs.symbol2 === 'string' ? inputs.symbol2.trim() : '',
        htf: s('htf'),
        length: Math.max(1, Math.round(num(inputs, 'length', Number(d.length)))),
        lookback: Math.max(10, Math.round(num(inputs, 'lookback', Number(d.lookback)))),
        fvg: b('fvg_show'),
        removeBroken: b('remove_broken'),
        merge: b('merge'),
        realtime: b('realtime'),
        faster: b('faster'),
        confluence: {
            modes: Object.fromEntries(CONFLUENCES.map((k) => [k, mode(`cf_${k}`)])) as Record<ConfluenceKey, ConfluenceMode>,
            min: Math.max(0, Math.round(n('cf_min'))),
            mssBars: Math.max(1, Math.round(n('mss_bars'))),
            corrLength: Math.max(10, Math.round(n('corr_len'))),
            corrMin: n('corr_min'),
            shortfall: Math.max(0, n('shortfall_atr')),
        },
        bear: b('bear_show') ? s('bear_color') : null,
        bull: b('bull_show') ? s('bull_color') : null,
        label: b('label_show') ? { color: s('label_color'), size: textSize(s('label_size')) } : null,
    };
}

const pad = (v: number) => String(v).padStart(2, '0');
// shortcut: times read in UTC, the chart's default zone; a native indicator is not told the chart's own zone.
const timeText = (t: number) => {
    const d = new Date(t);
    return `${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())} UTC`;
};
const durationText = (ms: number) => {
    const m = Math.round(ms / 60_000);
    return m < 60 ? `${m}m` : m % 60 ? `${Math.floor(m / 60)}h ${m % 60}m` : `${m / 60}h`;
};

/** The confluences an SMT holds, as tooltip text. */
const metText = (d: Smt): string => {
    const met = CONFLUENCES.flatMap((k) => {
        const v = d.confluences?.[k];
        if (!v) return [];
        if (k === 'sweep' && typeof v === 'string') return [sourceText(CONFLUENCE_TEXT.sweep, { pool: sourceText(POOL_TEXT[v as Pool]) })];
        if (k === 'zone' && typeof v === 'string') return [sourceText(CONFLUENCE_TEXT.zone, { zone: sourceText(ZONE_TEXT[v as Zone]) })];
        return [sourceText(CONFLUENCE_TEXT[k], { zone: '', pool: '' })];
    });
    return met.length ? met.join(', ') : sourceText(TEXT.none);
};

/** The lines and labels of the divergences. */
export function renderSmt(list: readonly Smt[], s: SmtSettings, name: string, timeframe: string): NativeIndicatorOutput {
    const lines: DrawingLine[] = [];
    const labels: DrawingLabel[] = [];
    for (const d of list) {
        const color = d.kind === 'bearish' ? s.bear : s.bull;
        if (!color) continue;
        const id = `smt${d.fvg ? 'f' : ''}.${d.kind}.${d.from.time}.${d.to.time}`;
        lines.push({ id, paneId: '', xloc: 'bar_index', x1: d.from.index, y1: d.from.price, x2: d.to.index, y2: d.to.price, extend: 'none', color, invisible: false, width: 1, style: 'solid', arrowLeft: false, arrowRight: false });
        if (!s.label) continue;
        const { met, of } = confluenceScore(d);
        const score = of ? `${met}/${of}` : '';
        const tooltip = [
            sourceText(TEXT[d.kind], { timeframe }),
            sourceText(TEXT.range, { from: `${priceText(d.from.price)} @ ${timeText(d.from.time)}`, to: `${priceText(d.to.price)} @ ${timeText(d.to.time)}` }),
            sourceText(TEXT.duration, { duration: durationText(d.to.time - d.from.time) }),
            ...(d.fvg ? [sourceText(TEXT.fvgBased)] : []),
            ...(score ? [sourceText(TEXT.confluences, { score, list: metText(d) })] : []),
        ].join('\n');
        labels.push({
            id: `${id}.label`, paneId: '', xloc: 'bar_index', x: (d.from.index + d.to.index) / 2, y: (d.from.price + d.to.price) / 2, yloc: 'price',
            text: score ? sourceText(d.fvg ? TEXT.fvgScoreLabel : TEXT.scoreLabel, { score, symbol: name }) : sourceText(d.fvg ? TEXT.fvgLabel : TEXT.label, { symbol: name }), tooltip, style: d.kind === 'bearish' ? 'label_down' : 'label_up', noFill: true,
            textColor: s.label.color, size: s.label.size, textAlign: 'center', fontFamily: 'default',
        });
    }
    return { lines, labels };
}

/**
 * SMT divergences against a correlated symbol, its bars fetched from the chart's own data source.
 * Swings confirm on closed bars, so the comparison is fetched again, and the divergences
 * recomputed, once per new chart bar rather than per tick. Faster detection reads the forming
 * candles too: the comparison then streams, and every tick recomputes.
 */
export class SmtIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private settings: SmtSettings | null = null;
    private comp: {
        ticker: string;
        bars: OHLCV[];
        /** The comparison moves against the chart, so its bars are kept upside down. */
        inverted: boolean;
        bars2?: OHLCV[];
        htf?: { ms: number; chart: OHLCV[]; comp: OHLCV[] };
    } | null = null;
    /** The last chart bar time the comparison was fetched for. */
    private asked: number | null = null;
    private pending = false;
    private token = 0;
    private drawn = '';
    private stream: (() => void) | null = null;

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.setInputs(inputs);
    }

    onBars(): void {
        this.render();
    }

    onViewport(): void {}

    setInputs(inputs: Record<string, InputValue>): void {
        if (!this.ctx) return;
        this.settings = smtSettings(inputs);
        this.unstream();
        this.token++;
        this.pending = false;
        this.comp = null;
        this.asked = null;
        this.drawn = '';
        this.render();
    }

    suspend(): void {
        this.unstream();
    }

    resume(): void {
        // Fetch again: the comparison may have moved while hidden, and a fetch restarts its stream.
        this.asked = null;
        this.drawn = '';
        this.render();
    }

    stop(): void {
        this.unstream();
        this.token++;
        this.ctx = null;
    }

    private unstream(): void {
        this.stream?.();
        this.stream = null;
    }

    private render(): void {
        const ctx = this.ctx;
        const s = this.settings;
        if (!ctx || !s) return;
        const all = ctx.bars();
        const last = all[all.length - 1];
        if (!last) return;
        if (!this.pending && this.asked !== last.time) void this.fetch(s, last.time);
        // A live chart's last bar is still forming: only faster detection reads it.
        const bars = ctx.live && !s.faster ? all.slice(0, -1) : all;
        const end = (b: OHLCV | undefined) => (b ? `${b.time}/${b.high}/${b.low}` : '');
        const key = `${bars.length}:${end(bars[bars.length - 1])}:${this.comp?.bars.length}:${end(this.comp?.bars[this.comp.bars.length - 1])}:${this.comp?.bars2?.length}:${this.comp?.htf?.chart.length}`;
        if (key === this.drawn) return;
        this.drawn = key;
        let list: Smt[] = [];
        if (this.comp) {
            const comp = this.comp.bars;
            const early = s.realtime;
            list = [...findSmt(bars, comp, s.length, s.lookback, early), ...(s.fvg ? findFvgSmt(bars, comp, s.length, s.lookback, early) : [])];
            if (s.removeBroken) list = withoutBroken(list, bars, comp);
            // Filter before merging, so a weak newer SMT does not hide a strong one on the same extreme.
            if (CONFLUENCES.some((k) => s.confluence.modes[k] !== 'off')) {
                const extra = { comp2: this.comp.bars2, htf: this.comp.htf };
                list = scoreSmts(list, bars, comp, s.length, s.lookback, timeframeSeconds(ctx.timeframe), s.confluence, extra).filter((d) => passesConfluences(d, s.confluence));
            }
            if (s.merge) list = mergeSmts(list);
        }
        ctx.emit(renderSmt(list, s, this.comp?.ticker ?? '', timeframeName(ctx.timeframe)));
    }

    private async fetch(s: SmtSettings, lastTime: number): Promise<void> {
        const ctx = this.ctx!;
        this.asked = lastTime;
        const own = ctx.data.resolve(ctx.symbol);
        const wanted = s.symbol || (own && pairedSymbol(own.ticker));
        const resolved = wanted ? ctx.data.resolve(wanted) : null;
        const provider = resolved && ctx.data.providerInstance(resolved.provider);
        if (!resolved || !provider) return;
        const second = s.symbol2 ? ctx.data.resolve(s.symbol2) : null;
        const provider2 = second && ctx.data.providerInstance(second.provider);
        const ownProvider = own && ctx.data.providerInstance(own.provider);
        const htfOn = (['zone', 'premium', 'bias', 'fractal'] as const).some((k) => s.confluence.modes[k] !== 'off');
        const htfTf = htfTimeframe(s.htf, ctx.timeframe);
        const htfMs = timeframeSeconds(htfTf) * 1000;
        // Closed higher-timeframe candles only change once its newest candle has closed.
        const lastHtf = this.comp?.htf?.chart[this.comp.htf.chart.length - 1];
        const htfDue = htfOn && !!ownProvider && (!lastHtf || lastTime >= lastHtf.time + htfMs);
        const token = ++this.token;
        this.pending = true;
        const range: BarRange = { limit: s.lookback + s.length * 2 + 5 };
        const htfRange: BarRange = { limit: Math.ceil((s.lookback * timeframeSeconds(ctx.timeframe) * 1000) / htfMs) + 150 };
        for (const r of [range, htfRange]) {
            if (ctx.session) r.session = ctx.session;
            if (!ctx.live) r.to = lastTime;
        }
        const load = async (p: typeof provider, ticker: string, tf: string, r: BarRange): Promise<OHLCV[]> => {
            try {
                return await p.getBars(ticker, tf, r);
            } catch (e) {
                console.warn(`[desktop] SMT comparison ${ticker} failed to load (${e instanceof Error ? e.message : String(e)})`);
                return [];
            }
        };
        const none = Promise.resolve([] as OHLCV[]);
        const [bars, bars2, htfChart, htfComp] = await Promise.all([
            load(provider, resolved.ticker, ctx.timeframe, range),
            provider2 ? load(provider2, second!.ticker, ctx.timeframe, range) : none,
            htfDue ? load(ownProvider!, own!.ticker, htfTf, htfRange) : none,
            htfDue && s.confluence.modes.fractal !== 'off' ? load(provider, resolved.ticker, htfTf, htfRange) : none,
        ]);
        if (token === this.token) this.pending = false;
        if (token !== this.token || this.ctx !== ctx) return;
        const upTo = (list: OHLCV[]) => (ctx.live ? list : list.filter((b) => b.time <= lastTime));
        const chart = ctx.bars();
        // A failed answer keeps what an earlier one gave.
        if (bars.length || !this.comp) {
            const inverted = bars.length ? movesOpposite(chart, bars) : false;
            const read = (list: OHLCV[], flip: boolean) => upTo(flip ? list.map(flipBar) : list);
            this.comp = {
                ticker: resolved.ticker,
                bars: read(bars, inverted),
                inverted,
                bars2: bars2.length ? read(bars2, movesOpposite(chart, bars2)) : second ? this.comp?.bars2 : undefined,
                htf: htfChart.length ? { ms: htfMs, chart: upTo(htfChart), comp: read(htfComp, inverted) } : htfOn ? this.comp?.htf : undefined,
            };
        }
        if (s.faster && ctx.live && !this.stream && provider.subscribe) {
            this.stream = provider.subscribe(
                resolved.ticker,
                ctx.timeframe,
                (raw) => {
                    const list = this.comp?.bars;
                    if (!list || this.ctx !== ctx) return;
                    const bar = this.comp!.inverted ? flipBar(raw) : raw;
                    const last = list[list.length - 1];
                    if (last && bar.time === last.time) list[list.length - 1] = bar;
                    else if (!last || bar.time > last.time) list.push(bar);
                    else return;
                    this.render();
                },
                ctx.session ? { session: ctx.session } : undefined,
            );
        }
        this.render();
    }
}

export function smtDescriptor(): NativeIndicatorDescriptor {
    return {
        type: SMT_TYPE,
        title: msg('desktop.smt.title', 'SMT Divergence'),
        shortTitle: msg('desktop.smt.shortTitle', 'SMT'),
        paneHint: 'price',
        overlay: true,
        waitsForHistory: true,
        multiInstance: true,
        inputsSchema: smtInputs,
        defaultInputs: () => defaults(INPUTS),
        create: () => new SmtIndicator(),
    };
}
