/**
 * The JavaScript indicator language: a script runs once over whole series (arrays, oldest bar
 * first) and declares its title, inputs and plots through the functions it is handed. Pure and
 * DOM-free, so the worker and the tests run the same code. The API is documented for users in
 * `desktop/docs/indicator-scripts.md`; keep the two in step.
 */
import type { InputSchema, InputValue, LineLikeKind, LineStyle, OHLCV } from '../../../src/plugin';

export type Series = Array<number | null>;

/** Other symbols' bars a run may read, keyed by the value of the symbol input that names each. */
export type ComparisonBars = Record<string, { symbol: string; bars: readonly OHLCV[] }>;

/** Another symbol's bars lined up with the chart's: null where it has no bar at a chart bar's time. */
export interface ComparisonSeries {
    readonly symbol: string;
    readonly open: Series;
    readonly high: Series;
    readonly low: Series;
    readonly close: Series;
}

export interface ScriptPlot {
    title: string;
    values: Series;
    color?: string;
    width: number;
    kind: LineLikeKind;
    lineStyle: LineStyle;
}

/**
 * A strategy's wanted position per bar, read at the bar's close and acted on at the next
 * bar's open. `signal`: 1 long, -1 short, 0 flat, null keep the previous wish. `sl`/`tp` are
 * prices (null for none).
 */
export interface ScriptTarget {
    signal: Series;
    volume: Series;
    sl: Series;
    tp: Series;
    /** False when target() got no volume: `volume` is then the strategy's default, and a
     *  backtest sizes each position by the strategy's order size property instead. */
    sized?: boolean;
}

/** A zone between two bars (indices into the series), drawn as a filled box. */
export interface ScriptBox {
    left: number;
    right: number;
    top: number;
    bottom: number;
    color: string;
    border?: string;
    text?: string;
    textColor?: string;
}

/** A text tag at a bar and price. `style` says which way it points (`up` sits under the price). */
export interface ScriptLabel {
    bar: number;
    price: number;
    text: string;
    color?: string;
    textColor?: string;
    style: 'up' | 'down' | 'left' | 'right' | 'none';
    size: 'tiny' | 'small' | 'normal' | 'large';
}

/** Drawings past this many per script are dropped: a script in a loop must not flood the chart. */
export const MAX_DRAWINGS = 500;

export interface ScriptResult {
    title: string;
    overlay: boolean;
    precision?: number;
    inputs: InputSchema[];
    plots: ScriptPlot[];
    boxes: ScriptBox[];
    labels: ScriptLabel[];
    /** Present when the script declared `strategy()`: its default lot size. */
    strategy?: { volume: number };
    target?: ScriptTarget;
}

/** A script error, with the script's own 1-based line when the runtime reports one. */
export class ScriptError extends Error {
    constructor(
        message: string,
        readonly line?: number,
    ) {
        super(line ? `Line ${line}: ${message}` : message);
        this.name = 'ScriptError';
    }
}

const KINDS: readonly LineLikeKind[] = ['line', 'area', 'step', 'histogram', 'columns', 'circles', 'cross'];
const LINE_STYLES: readonly LineStyle[] = ['solid', 'dashed', 'dotted'];
const PARAMS = ['indicator', 'strategy', 'target', 'input', 'plot', 'box', 'label', 'ta', 'open', 'high', 'low', 'close', 'volume', 'time', 'hl2', 'hlc3', 'ohlc4', 'symbolBars'] as const;

const num = (v: number | null | undefined): number | null => (v == null || !Number.isFinite(v) ? null : v);
const at = (x: Series | number, i: number): number | null => (typeof x === 'number' ? num(x) : num(x[i]));
const lengthOf = (n: unknown): number => {
    const p = Math.floor(Number(n));
    if (!Number.isFinite(p) || p < 1) throw new Error(`length must be a whole number of 1 or more, got ${String(n)}`);
    return p;
};

/** The `ta` helper library. Every helper returns a series as long as its input. */
export function createTa(bars: readonly OHLCV[]) {
    const count = bars.length;
    /** Sliding extremum in O(N) using a monotonic deque; outputs null whenever any window value is null. */
    const extremum = (x: Series | number, n: unknown, max: boolean): Series => {
        const p = lengthOf(n);
        const out: Series = new Array<number | null>(count);
        const vals: Series = new Array<number | null>(count);
        const dq: number[] = [];
        let head = 0;
        let lastNull = -1;
        for (let i = 0; i < count; i += 1) {
            const v = at(x, i);
            vals[i] = v;
            if (v == null) {
                lastNull = i;
                head = dq.length;
                out[i] = null;
                continue;
            }
            const winStart = i - p + 1;
            while (head < dq.length && dq[head]! < winStart) head += 1;
            while (dq.length > head) {
                const back = vals[dq[dq.length - 1]!]!;
                if (max ? back <= v : back >= v) dq.pop();
                else break;
            }
            dq.push(i);
            if (head > 1024 && head * 2 >= dq.length) {
                dq.splice(0, head);
                head = 0;
            }
            out[i] = i < p - 1 || lastNull >= winStart ? null : vals[dq[head]!]!;
        }
        return out;
    };
    /** An exponential average with smoothing `k`, seeded by the first `p` values' mean. */
    const smoothed = (x: Series | number, p: number, k: number): Series => {
        const out: Series = new Array<number | null>(count);
        let prev: number | null = null;
        let seed = 0;
        let seen = 0;
        for (let i = 0; i < count; i += 1) {
            const v = at(x, i);
            if (v == null) {
                out[i] = prev;
                continue;
            }
            if (prev == null) {
                seed += v;
                seen += 1;
                if (seen === p) prev = seed / p;
                out[i] = prev;
                continue;
            }
            prev = v * k + prev * (1 - k);
            out[i] = prev;
        }
        return out;
    };
    const ta = {
        sma: (x: Series | number, n: number): Series => {
            const p = lengthOf(n);
            const out: Series = new Array<number | null>(count);
            let sum = 0;
            let valid = 0;
            const resyncEvery = Math.max(p * 4, 1024);
            for (let i = 0; i < count; i += 1) {
                const v = at(x, i);
                if (v != null) {
                    sum += v;
                    valid += 1;
                }
                if (i >= p) {
                    const old = at(x, i - p);
                    if (old != null) {
                        sum -= old;
                        valid -= 1;
                    }
                    // Periodic resync keeps floating-point drift bounded on long series while staying O(N).
                    if (valid === p && i % resyncEvery === 0) {
                        sum = 0;
                        for (let j = i - p + 1; j <= i; j += 1) sum += at(x, j)!;
                    }
                }
                out[i] = i >= p - 1 && valid === p ? sum / p : null;
            }
            return out;
        },
        ema: (x: Series | number, n: number) => smoothed(x, lengthOf(n), 2 / (lengthOf(n) + 1)),
        rma: (x: Series | number, n: number) => smoothed(x, lengthOf(n), 1 / lengthOf(n)),
        wma: (x: Series | number, n: number): Series => {
            const p = lengthOf(n);
            const denom = (p * (p + 1)) / 2;
            const out: Series = new Array<number | null>(count);
            for (let i = 0; i < count; i += 1) {
                if (i < p - 1) {
                    out[i] = null;
                    continue;
                }
                let sum = 0;
                let ok = true;
                for (let k = 0; k < p; k += 1) {
                    const v = at(x, i - p + 1 + k);
                    if (v == null) {
                        ok = false;
                        break;
                    }
                    sum += v * (k + 1);
                }
                out[i] = ok ? sum / denom : null;
            }
            return out;
        },
        stdev: (x: Series | number, n: number): Series => {
            const p = lengthOf(n);
            const out: Series = new Array<number | null>(count);
            for (let i = 0; i < count; i += 1) {
                if (i < p - 1) {
                    out[i] = null;
                    continue;
                }
                let sum = 0;
                let ok = true;
                for (let j = i - p + 1; j <= i; j += 1) {
                    const v = at(x, j);
                    if (v == null) {
                        ok = false;
                        break;
                    }
                    sum += v;
                }
                if (!ok) {
                    out[i] = null;
                    continue;
                }
                const m = sum / p;
                let sq = 0;
                for (let j = i - p + 1; j <= i; j += 1) {
                    const d = at(x, j)! - m;
                    sq += d * d;
                }
                out[i] = Math.sqrt(sq / p);
            }
            return out;
        },
        highest: (x: Series | number, n: number) => extremum(x, n, true),
        lowest: (x: Series | number, n: number) => extremum(x, n, false),
        change: (x: Series | number, n = 1): Series => {
            const p = lengthOf(n);
            return bars.map((_, i) => {
                const a = at(x, i);
                const b = i >= p ? at(x, i - p) : null;
                return a == null || b == null ? null : a - b;
            });
        },
        rsi: (x: Series | number, n: number): Series => {
            const p = lengthOf(n);
            const d = ta.change(x);
            const gain = ta.rma(
                d.map((v) => (v == null ? null : Math.max(v, 0))),
                p,
            );
            const loss = ta.rma(
                d.map((v) => (v == null ? null : Math.max(-v, 0))),
                p,
            );
            return gain.map((g, i) => {
                const l = loss[i];
                if (g == null || l == null) return null;
                return l === 0 ? 100 : 100 - 100 / (1 + g / l);
            });
        },
        tr: (): Series =>
            bars.map((b, i) => {
                const prev = bars[i - 1];
                if (!prev) return b.high - b.low;
                return Math.max(b.high - b.low, Math.abs(b.high - prev.close), Math.abs(b.low - prev.close));
            }),
        atr: (n: number) => ta.rma(ta.tr(), n),
        /** True on the bars where `a` rises above `b`. */
        crossover: (a: Series | number, b: Series | number): boolean[] => {
            return bars.map((_, i) => {
                const prevA = at(a, i - 1);
                const prevB = at(b, i - 1);
                const nowA = at(a, i);
                const nowB = at(b, i);
                if (prevA == null || prevB == null || nowA == null || nowB == null) return false;
                return prevA <= prevB && nowA > nowB;
            });
        },
        /** True on the bars where `a` falls below `b`. */
        crossunder: (a: Series | number, b: Series | number): boolean[] => ta.crossover(b, a),
    };
    return ta;
}

function inputType(defval: unknown, type: unknown): InputSchema['type'] {
    if (type === 'color') return 'color';
    if (type === 'symbol' && typeof defval === 'string') return 'symbol';
    if (typeof defval === 'boolean') return 'bool';
    if (typeof defval === 'string') return 'string';
    if (typeof defval === 'number') return Number.isInteger(defval) ? 'int' : 'float';
    throw new Error(`input default must be a number, a boolean or a string, got ${typeof defval}`);
}

/** Read the script's own line from an error raised inside `new Function` code. */
function scriptLine(err: unknown): number | undefined {
    const stack = err instanceof Error ? (err.stack ?? '') : '';
    const m = /<anonymous>:(\d+):\d+/.exec(stack);
    // `new Function` puts two lines (the header and `) {`) before the body.
    return m ? Math.max(1, Number(m[1]) - 2) : undefined;
}

/**
 * Compile a script, or throw a {@link ScriptError} for a syntax error. Compiling runs nothing.
 */
export function compileScript(source: string): (...args: unknown[]) => unknown {
    try {
        // eslint-disable-next-line @typescript-eslint/no-implied-eval -- running the user's own script is the feature
        return new Function(...PARAMS, `"use strict";${source}`) as (...args: unknown[]) => unknown;
    } catch (err) {
        throw new ScriptError(err instanceof Error ? err.message : String(err), scriptLine(err));
    }
}

/** Pre-extracted bar series shared across every combination of a parameter sweep. */
export interface PreparedBars {
    readonly bars: readonly OHLCV[];
    readonly ta: ReturnType<typeof createTa>;
    readonly open: number[];
    readonly high: number[];
    readonly low: number[];
    readonly close: number[];
    readonly volume: number[];
    readonly time: number[];
    readonly hl2: number[];
    readonly hlc3: number[];
    readonly ohlc4: number[];
    readonly comparisons: ReadonlyMap<string, ComparisonSeries>;
}

/** Lines `other` up with the chart's bar times; both run oldest first. */
function alignTo(time: readonly number[], symbol: string, other: readonly OHLCV[]): ComparisonSeries {
    const n = time.length;
    const open: Series = new Array<number | null>(n).fill(null);
    const high: Series = new Array<number | null>(n).fill(null);
    const low: Series = new Array<number | null>(n).fill(null);
    const close: Series = new Array<number | null>(n).fill(null);
    let j = 0;
    for (let i = 0; i < n; i += 1) {
        while (j < other.length && other[j]!.time < time[i]!) j += 1;
        const b = other[j];
        if (!b || b.time !== time[i]) continue;
        open[i] = b.open;
        high[i] = b.high;
        low[i] = b.low;
        close[i] = b.close;
    }
    return { symbol, open, high, low, close };
}

export function prepareBars(bars: readonly OHLCV[], comparisons: ComparisonBars = {}): PreparedBars {
    const n = bars.length;
    const open = new Array<number>(n);
    const high = new Array<number>(n);
    const low = new Array<number>(n);
    const close = new Array<number>(n);
    const volume = new Array<number>(n);
    const time = new Array<number>(n);
    const hl2 = new Array<number>(n);
    const hlc3 = new Array<number>(n);
    const ohlc4 = new Array<number>(n);
    for (let i = 0; i < n; i += 1) {
        const b = bars[i]!;
        open[i] = b.open;
        high[i] = b.high;
        low[i] = b.low;
        close[i] = b.close;
        volume[i] = b.volume ?? 0;
        time[i] = b.time;
        hl2[i] = (b.high + b.low) / 2;
        hlc3[i] = (b.high + b.low + b.close) / 3;
        ohlc4[i] = (b.open + b.high + b.low + b.close) / 4;
    }
    const aligned = new Map(Object.entries(comparisons).map(([key, c]) => [key, alignTo(time, c.symbol, c.bars)]));
    return { bars, ta: createTa(bars), open, high, low, close, volume, time, hl2, hlc3, ohlc4, comparisons: aligned };
}

export interface RunScriptOptions {
    tolerant?: boolean;
    /** Skip recording plots, boxes and labels: headless backtests only need inputs, strategy and target. */
    headless?: boolean;
}

/** Run an already-compiled script over pre-extracted bars. Reuses compilation and OHLCV arrays across sweeps. */
export function runPreparedScript(
    fn: (...args: unknown[]) => unknown,
    prepared: PreparedBars,
    overrides: Record<string, InputValue> = {},
    opts: RunScriptOptions = {},
): ScriptResult {
    const { bars } = prepared;
    const tolerant = opts.tolerant === true;
    const headless = opts.headless === true;
    const result: ScriptResult = { title: 'Script', overlay: true, inputs: [], plots: [], boxes: [], labels: [] };
    const indicator = (title: unknown, o: { overlay?: unknown; precision?: unknown } = {}): void => {
        if (typeof title === 'string' && title.trim()) result.title = title.trim();
        if (o.overlay !== undefined) result.overlay = Boolean(o.overlay);
        if (typeof o.precision === 'number') result.precision = o.precision;
    };
    const strategy = (title: unknown, o: { overlay?: unknown; precision?: unknown; volume?: unknown } = {}): void => {
        indicator(title, o);
        result.strategy = { volume: typeof o.volume === 'number' && o.volume > 0 ? o.volume : 0.1 };
    };
    const perBar = (x: unknown, name: string): Series => {
        if (x == null) return bars.map(() => null);
        if (typeof x === 'number') return bars.map(() => num(x));
        if (Array.isArray(x)) return bars.map((_, i) => num(typeof x[i] === 'number' ? (x[i] as number) : null));
        throw new Error(`${name} must be a number or an array`);
    };
    const target = (signal: unknown, o: { volume?: unknown; sl?: unknown; tp?: unknown } = {}): void => {
        if (!result.strategy) throw new Error('call strategy() before target()');
        if (result.target) throw new Error('target() can be called once');
        if (!Array.isArray(signal)) throw new Error('target needs an array: 1 long, -1 short, 0 flat, null keep');
        result.target = {
            signal: bars.map((_, i) => {
                const v: unknown = signal[i];
                return typeof v === 'number' && Number.isFinite(v) ? Math.sign(v) : null;
            }),
            volume: o.volume == null ? bars.map(() => result.strategy!.volume) : perBar(o.volume, 'volume'),
            sl: perBar(o.sl, 'sl'),
            tp: perBar(o.tp, 'tp'),
            sized: o.volume != null,
        };
    };
    const input = (key: unknown, defval: InputValue, o: Record<string, unknown> = {}): InputValue => {
        if (typeof key !== 'string' || !key) throw new Error('input needs a key, such as input("length", 14)');
        if (result.inputs.some((i) => i.key === key)) throw new Error(`input "${key}" is declared twice`);
        const schema: InputSchema = { key, title: typeof o.title === 'string' ? o.title : key, type: inputType(defval, o.type), defval };
        if (typeof o.min === 'number') schema.min = o.min;
        if (typeof o.max === 'number') schema.max = o.max;
        if (typeof o.step === 'number') schema.step = o.step;
        if (Array.isArray(o.options)) schema.options = o.options.map(String);
        if (typeof o.group === 'string') schema.group = o.group;
        if (typeof o.tooltip === 'string') schema.tooltip = o.tooltip;
        result.inputs.push(schema);
        return key in overrides ? overrides[key]! : defval;
    };
    const plot = (values: unknown, title?: unknown, o: Record<string, unknown> = {}): void => {
        if (typeof values !== 'number' && !Array.isArray(values)) throw new Error('plot needs an array or a number');
        if (headless) return;
        const series: Series =
            typeof values === 'number'
                ? bars.map(() => num(values))
                : bars.map((_, i) => {
                      const v: unknown = values[i];
                      return typeof v === 'boolean' ? (v ? 1 : 0) : num(typeof v === 'number' ? v : null);
                  });
        const kind = KINDS.includes(o.style as LineLikeKind) ? (o.style as LineLikeKind) : 'line';
        const lineStyle = LINE_STYLES.includes(o.lineStyle as LineStyle) ? (o.lineStyle as LineStyle) : 'solid';
        result.plots.push({
            title: typeof title === 'string' && title ? title : `Plot ${result.plots.length + 1}`,
            values: series,
            color: typeof o.color === 'string' ? o.color : undefined,
            width: typeof o.width === 'number' ? o.width : 1,
            kind,
            lineStyle,
        });
    };
    const finite = (v: unknown, name: string): number => {
        if (typeof v !== 'number' || !Number.isFinite(v)) throw new Error(`${name} must be a number`);
        return v;
    };
    const str = (v: unknown): string | undefined => (typeof v === 'string' ? v : undefined);
    const box = (left: unknown, right: unknown, top: unknown, bottom: unknown, o: Record<string, unknown> = {}): void => {
        if (headless || result.boxes.length >= MAX_DRAWINGS) return;
        const t = finite(top, 'box top');
        const b = finite(bottom, 'box bottom');
        result.boxes.push({
            left: Math.round(finite(left, 'box left')),
            right: Math.round(finite(right, 'box right')),
            top: Math.max(t, b),
            bottom: Math.min(t, b),
            color: str(o.color) ?? 'rgba(41, 98, 255, 0.2)',
            ...(str(o.border) ? { border: str(o.border) } : {}),
            ...(str(o.text) ? { text: str(o.text) } : {}),
            ...(str(o.textColor) ? { textColor: str(o.textColor) } : {}),
        });
    };
    const LABEL_STYLES = ['up', 'down', 'left', 'right', 'none'] as const;
    const LABEL_SIZES = ['tiny', 'small', 'normal', 'large'] as const;
    const label = (bar: unknown, price: unknown, text: unknown, o: Record<string, unknown> = {}): void => {
        if (headless || result.labels.length >= MAX_DRAWINGS) return;
        result.labels.push({
            bar: Math.round(finite(bar, 'label bar')),
            price: finite(price, 'label price'),
            text: String(text ?? ''),
            ...(str(o.color) ? { color: str(o.color) } : {}),
            ...(str(o.textColor) ? { textColor: str(o.textColor) } : {}),
            style: LABEL_STYLES.find((v) => v === o.style) ?? 'none',
            size: LABEL_SIZES.find((v) => v === o.size) ?? 'small',
        });
    };
    const symbolBars = (key: unknown): ComparisonSeries => {
        const k = typeof key === 'string' ? key : '';
        const found = prepared.comparisons.get(k);
        if (found) return found;
        // Reading the inputs runs over no bars and loads no symbol.
        if (!bars.length) return { symbol: k, open: [], high: [], low: [], close: [] };
        if (!k) throw new Error('symbolBars(): no comparison symbol. Set the symbol input: this chart symbol has no usual pair.');
        throw new Error(`symbolBars("${k}"): no bars loaded. Pass the value of a symbol input, input(key, '', { type: 'symbol' }); live trading does not load other symbols yet.`);
    };
    try {
        fn(
            indicator,
            strategy,
            target,
            input,
            plot,
            box,
            label,
            prepared.ta,
            prepared.open,
            prepared.high,
            prepared.low,
            prepared.close,
            prepared.volume,
            prepared.time,
            prepared.hl2,
            prepared.hlc3,
            prepared.ohlc4,
            symbolBars,
        );
    } catch (err) {
        if (tolerant) return result;
        throw new ScriptError(err instanceof Error ? err.message : String(err), scriptLine(err));
    }
    return result;
}

/**
 * Run a script over `bars` with `overrides` for its inputs. A thrown error becomes a
 * {@link ScriptError}; with `tolerant`, a runtime error returns what the script declared up to
 * that point instead (how `prepare` reads a script's inputs on empty series).
 */
export function runScript(source: string, bars: readonly OHLCV[], overrides: Record<string, InputValue> = {}, tolerant = false, comparisons: ComparisonBars = {}): ScriptResult {
    return runPreparedScript(compileScript(source), prepareBars(bars, comparisons), overrides, { tolerant });
}
