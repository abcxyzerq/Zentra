/**
 * The JavaScript indicator language: a script runs once over whole series (arrays, oldest bar
 * first) and declares its title, inputs and plots through the functions it is handed. Pure and
 * DOM-free, so the worker and the tests run the same code. The API is documented for users in
 * `desktop/docs/indicator-scripts.md`; keep the two in step.
 */
import type { InputSchema, InputValue, LineLikeKind, LineStyle, OHLCV } from '../../../src/plugin';

export type Series = Array<number | null>;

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
const PARAMS = ['indicator', 'strategy', 'target', 'input', 'plot', 'box', 'label', 'ta', 'open', 'high', 'low', 'close', 'volume', 'time', 'hl2', 'hlc3', 'ohlc4'] as const;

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
    const rolling = (x: Series | number, n: unknown, fn: (w: number[]) => number): Series => {
        const p = lengthOf(n);
        const out: Series = [];
        for (let i = 0; i < count; i += 1) {
            if (i < p - 1) {
                out.push(null);
                continue;
            }
            const w: number[] = [];
            for (let j = i - p + 1; j <= i; j += 1) {
                const v = at(x, j);
                if (v != null) w.push(v);
            }
            out.push(w.length === p ? fn(w) : null);
        }
        return out;
    };
    /** An exponential average with smoothing `k`, seeded by the first `p` values' mean. */
    const smoothed = (x: Series | number, p: number, k: number): Series => {
        const out: Series = [];
        let prev: number | null = null;
        let seed = 0;
        let seen = 0;
        for (let i = 0; i < count; i += 1) {
            const v = at(x, i);
            if (v == null) {
                out.push(prev);
                continue;
            }
            if (prev == null) {
                seed += v;
                seen += 1;
                if (seen === p) prev = seed / p;
                out.push(prev);
                continue;
            }
            prev = v * k + prev * (1 - k);
            out.push(prev);
        }
        return out;
    };
    const ta = {
        sma: (x: Series | number, n: number) => rolling(x, n, (w) => w.reduce((s, v) => s + v, 0) / w.length),
        ema: (x: Series | number, n: number) => smoothed(x, lengthOf(n), 2 / (lengthOf(n) + 1)),
        rma: (x: Series | number, n: number) => smoothed(x, lengthOf(n), 1 / lengthOf(n)),
        wma: (x: Series | number, n: number) =>
            rolling(x, n, (w) => {
                const sum = w.reduce((s, v, i) => s + v * (i + 1), 0);
                return sum / ((w.length * (w.length + 1)) / 2);
            }),
        stdev: (x: Series | number, n: number) =>
            rolling(x, n, (w) => {
                const m = w.reduce((s, v) => s + v, 0) / w.length;
                return Math.sqrt(w.reduce((s, v) => s + (v - m) ** 2, 0) / w.length);
            }),
        highest: (x: Series | number, n: number) => rolling(x, n, (w) => Math.max(...w)),
        lowest: (x: Series | number, n: number) => rolling(x, n, (w) => Math.min(...w)),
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

/**
 * Run a script over `bars` with `overrides` for its inputs. A thrown error becomes a
 * {@link ScriptError}; with `tolerant`, a runtime error returns what the script declared up to
 * that point instead (how `prepare` reads a script's inputs on empty series).
 */
export function runScript(source: string, bars: readonly OHLCV[], overrides: Record<string, InputValue> = {}, tolerant = false): ScriptResult {
    const fn = compileScript(source);
    const result: ScriptResult = { title: 'Script', overlay: true, inputs: [], plots: [], boxes: [], labels: [] };
    const indicator = (title: unknown, opts: { overlay?: unknown; precision?: unknown } = {}): void => {
        if (typeof title === 'string' && title.trim()) result.title = title.trim();
        if (opts.overlay !== undefined) result.overlay = Boolean(opts.overlay);
        if (typeof opts.precision === 'number') result.precision = opts.precision;
    };
    const strategy = (title: unknown, opts: { overlay?: unknown; precision?: unknown; volume?: unknown } = {}): void => {
        indicator(title, opts);
        result.strategy = { volume: typeof opts.volume === 'number' && opts.volume > 0 ? opts.volume : 0.1 };
    };
    const perBar = (x: unknown, name: string): Series => {
        if (x == null) return bars.map(() => null);
        if (typeof x === 'number') return bars.map(() => num(x));
        if (Array.isArray(x)) return bars.map((_, i) => num(typeof x[i] === 'number' ? (x[i] as number) : null));
        throw new Error(`${name} must be a number or an array`);
    };
    const target = (signal: unknown, opts: { volume?: unknown; sl?: unknown; tp?: unknown } = {}): void => {
        if (!result.strategy) throw new Error('call strategy() before target()');
        if (result.target) throw new Error('target() can be called once');
        if (!Array.isArray(signal)) throw new Error('target needs an array: 1 long, -1 short, 0 flat, null keep');
        result.target = {
            signal: bars.map((_, i) => {
                const v: unknown = signal[i];
                return typeof v === 'number' && Number.isFinite(v) ? Math.sign(v) : null;
            }),
            volume: opts.volume == null ? bars.map(() => result.strategy!.volume) : perBar(opts.volume, 'volume'),
            sl: perBar(opts.sl, 'sl'),
            tp: perBar(opts.tp, 'tp'),
            sized: opts.volume != null,
        };
    };
    const input = (key: unknown, defval: InputValue, opts: Record<string, unknown> = {}): InputValue => {
        if (typeof key !== 'string' || !key) throw new Error('input needs a key, such as input("length", 14)');
        if (result.inputs.some((i) => i.key === key)) throw new Error(`input "${key}" is declared twice`);
        const schema: InputSchema = { key, title: typeof opts.title === 'string' ? opts.title : key, type: inputType(defval, opts.type), defval };
        if (typeof opts.min === 'number') schema.min = opts.min;
        if (typeof opts.max === 'number') schema.max = opts.max;
        if (typeof opts.step === 'number') schema.step = opts.step;
        if (Array.isArray(opts.options)) schema.options = opts.options.map(String);
        if (typeof opts.group === 'string') schema.group = opts.group;
        if (typeof opts.tooltip === 'string') schema.tooltip = opts.tooltip;
        result.inputs.push(schema);
        return key in overrides ? overrides[key]! : defval;
    };
    const plot = (values: unknown, title?: unknown, opts: Record<string, unknown> = {}): void => {
        const series: Series =
            typeof values === 'number'
                ? bars.map(() => num(values))
                : Array.isArray(values)
                  ? bars.map((_, i) => {
                        const v: unknown = values[i];
                        return typeof v === 'boolean' ? (v ? 1 : 0) : num(typeof v === 'number' ? v : null);
                    })
                  : (() => {
                        throw new Error('plot needs an array or a number');
                    })();
        const kind = KINDS.includes(opts.style as LineLikeKind) ? (opts.style as LineLikeKind) : 'line';
        const lineStyle = LINE_STYLES.includes(opts.lineStyle as LineStyle) ? (opts.lineStyle as LineStyle) : 'solid';
        result.plots.push({
            title: typeof title === 'string' && title ? title : `Plot ${result.plots.length + 1}`,
            values: series,
            color: typeof opts.color === 'string' ? opts.color : undefined,
            width: typeof opts.width === 'number' ? opts.width : 1,
            kind,
            lineStyle,
        });
    };
    const finite = (v: unknown, name: string): number => {
        if (typeof v !== 'number' || !Number.isFinite(v)) throw new Error(`${name} must be a number`);
        return v;
    };
    const str = (v: unknown): string | undefined => (typeof v === 'string' ? v : undefined);
    const box = (left: unknown, right: unknown, top: unknown, bottom: unknown, opts: Record<string, unknown> = {}): void => {
        if (result.boxes.length >= MAX_DRAWINGS) return;
        const t = finite(top, 'box top');
        const b = finite(bottom, 'box bottom');
        result.boxes.push({
            left: Math.round(finite(left, 'box left')),
            right: Math.round(finite(right, 'box right')),
            top: Math.max(t, b),
            bottom: Math.min(t, b),
            color: str(opts.color) ?? 'rgba(41, 98, 255, 0.2)',
            ...(str(opts.border) ? { border: str(opts.border) } : {}),
            ...(str(opts.text) ? { text: str(opts.text) } : {}),
            ...(str(opts.textColor) ? { textColor: str(opts.textColor) } : {}),
        });
    };
    const LABEL_STYLES = ['up', 'down', 'left', 'right', 'none'] as const;
    const LABEL_SIZES = ['tiny', 'small', 'normal', 'large'] as const;
    const label = (bar: unknown, price: unknown, text: unknown, opts: Record<string, unknown> = {}): void => {
        if (result.labels.length >= MAX_DRAWINGS) return;
        result.labels.push({
            bar: Math.round(finite(bar, 'label bar')),
            price: finite(price, 'label price'),
            text: String(text ?? ''),
            ...(str(opts.color) ? { color: str(opts.color) } : {}),
            ...(str(opts.textColor) ? { textColor: str(opts.textColor) } : {}),
            style: LABEL_STYLES.find((v) => v === opts.style) ?? 'none',
            size: LABEL_SIZES.find((v) => v === opts.size) ?? 'small',
        });
    };
    const pick = (f: (b: OHLCV) => number) => bars.map(f);
    try {
        fn(
            indicator,
            strategy,
            target,
            input,
            plot,
            box,
            label,
            createTa(bars),
            pick((b) => b.open),
            pick((b) => b.high),
            pick((b) => b.low),
            pick((b) => b.close),
            pick((b) => b.volume ?? 0),
            pick((b) => b.time),
            pick((b) => (b.high + b.low) / 2),
            pick((b) => (b.high + b.low + b.close) / 3),
            pick((b) => (b.open + b.high + b.low + b.close) / 4),
        );
    } catch (err) {
        if (tolerant) return result;
        throw new ScriptError(err instanceof Error ? err.message : String(err), scriptLine(err));
    }
    return result;
}
