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
import { COLOR, fade, schema, defaults, textSize, priceText } from './shared';
import { timeframeName } from './htf-candles';

export const SMT_TYPE = 'smt-divergence';

const G = { bearish: 'Bearish', bullish: 'Bullish', label: 'Label' } as const;
const GROUPS = {
    [G.bearish]: msg('desktop.smt.group.bearish', 'Bearish (highs)'),
    [G.bullish]: msg('desktop.smt.group.bullish', 'Bullish (lows)'),
    [G.label]: msg('desktop.smt.group.label', 'Label'),
};

const INPUTS = schema(
    [
        {
            key: 'symbol',
            title: msg('desktop.smt.symbol', 'Comparison symbol'),
            type: 'symbol',
            defval: '',
            tooltip: msg('desktop.smt.symbol.tip', 'The correlated symbol to compare swings with. Empty picks the usual pair of the chart symbol: NAS100 and SP500, US30 with SP500, XAUUSD and XAGUSD, EURUSD and GBPUSD.'),
        },
        { key: 'length', title: msg('desktop.smt.length', 'Swing length'), type: 'int', defval: 2, min: 1, max: 20, tooltip: msg('desktop.smt.length.tip', 'Bars on each side of a swing high or low; a swing is confirmed once this many bars closed after it.') },
        { key: 'lookback', title: msg('desktop.smt.lookback', 'Bars back'), type: 'int', defval: 300, min: 10, max: 5000 },
        { key: 'fvg_show', title: msg('desktop.smt.fvg', 'FVG based SMTs'), type: 'bool', defval: true, tooltip: msg('desktop.smt.fvg.tip', 'Also mark SMTs where one symbol trades back into a fair value gap both left at the same time and the other does not. Labeled SMT(F).') },
        { key: 'remove_broken', title: msg('desktop.smt.removeBroken', 'Remove broken SMTs'), type: 'bool', defval: true, tooltip: msg('desktop.smt.removeBroken.tip', 'Take an SMT off the chart once the symbol that held back trades through the level it failed to reach: the two agree again.') },
        { key: 'merge', title: msg('desktop.smt.merge', 'Merge SMTs'), type: 'bool', defval: true, tooltip: msg('desktop.smt.merge.tip', 'Draw one line for SMTs that share the same extreme, the highest high or the lowest low, keeping the newest.') },
        { key: 'realtime', title: msg('desktop.smt.realtime', 'Work in realtime'), type: 'bool', defval: false, tooltip: msg('desktop.smt.realtime.tip', 'Treat the newest high or low as a swing before the bars after it confirm it. Finds SMTs sooner; some disappear when the swing does not hold.') },
        { key: 'faster', title: msg('desktop.smt.faster', 'Faster detection'), type: 'bool', defval: false, tooltip: msg('desktop.smt.faster.tip', 'Include the forming candle of both symbols and recompute on every tick. Finds SMTs sooner but costs more, and some break right away.') },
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

interface SmtSettings {
    symbol: string;
    length: number;
    lookback: number;
    fvg: boolean;
    removeBroken: boolean;
    merge: boolean;
    realtime: boolean;
    faster: boolean;
    bear: string | null;
    bull: string | null;
    label: { color: string; size: BoxTextSize } | null;
}

function smtSettings(inputs: Record<string, InputValue>): SmtSettings {
    const d = defaults(INPUTS);
    const s = (key: string) => str(inputs, key, String(d[key]));
    const b = (key: string) => bool(inputs, key, d[key] === true);
    return {
        symbol: typeof inputs.symbol === 'string' ? inputs.symbol.trim() : '',
        length: Math.max(1, Math.round(num(inputs, 'length', Number(d.length)))),
        lookback: Math.max(10, Math.round(num(inputs, 'lookback', Number(d.lookback)))),
        fvg: b('fvg_show'),
        removeBroken: b('remove_broken'),
        merge: b('merge'),
        realtime: b('realtime'),
        faster: b('faster'),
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
        const tooltip = [
            sourceText(TEXT[d.kind], { timeframe }),
            sourceText(TEXT.range, { from: `${priceText(d.from.price)} @ ${timeText(d.from.time)}`, to: `${priceText(d.to.price)} @ ${timeText(d.to.time)}` }),
            sourceText(TEXT.duration, { duration: durationText(d.to.time - d.from.time) }),
            ...(d.fvg ? [sourceText(TEXT.fvgBased)] : []),
        ].join('\n');
        labels.push({
            id: `${id}.label`, paneId: '', xloc: 'bar_index', x: (d.from.index + d.to.index) / 2, y: (d.from.price + d.to.price) / 2, yloc: 'price',
            text: sourceText(d.fvg ? TEXT.fvgLabel : TEXT.label, { symbol: name }), tooltip, style: d.kind === 'bearish' ? 'label_down' : 'label_up', noFill: true,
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
    private comp: { ticker: string; bars: OHLCV[] } | null = null;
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
        const key = `${bars.length}:${end(bars[bars.length - 1])}:${this.comp?.bars.length}:${end(this.comp?.bars[this.comp.bars.length - 1])}`;
        if (key === this.drawn) return;
        this.drawn = key;
        let list: Smt[] = [];
        if (this.comp) {
            const comp = this.comp.bars;
            const early = s.realtime;
            list = [...findSmt(bars, comp, s.length, s.lookback, early), ...(s.fvg ? findFvgSmt(bars, comp, s.length, s.lookback, early) : [])];
            if (s.removeBroken) list = withoutBroken(list, bars, comp);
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
        const token = ++this.token;
        this.pending = true;
        const range: BarRange = { limit: s.lookback + s.length * 2 + 5 };
        if (ctx.session) range.session = ctx.session;
        if (!ctx.live) range.to = lastTime;
        let bars: OHLCV[] = [];
        try {
            bars = await provider.getBars(resolved.ticker, ctx.timeframe, range);
        } catch (e) {
            console.warn(`[desktop] SMT comparison ${resolved.ticker} failed to load (${e instanceof Error ? e.message : String(e)})`);
        } finally {
            if (token === this.token) this.pending = false;
        }
        if (token !== this.token || this.ctx !== ctx) return;
        // A failed answer keeps what an earlier one gave.
        if (bars.length || !this.comp) this.comp = { ticker: resolved.ticker, bars: ctx.live ? bars : bars.filter((b) => b.time <= lastTime) };
        if (s.faster && ctx.live && !this.stream && provider.subscribe) {
            this.stream = provider.subscribe(
                resolved.ticker,
                ctx.timeframe,
                (bar) => {
                    const list = this.comp?.bars;
                    if (!list || this.ctx !== ctx) return;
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
