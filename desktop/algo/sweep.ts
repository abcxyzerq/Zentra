/**
 * Testing a strategy over several inputs at once: numeric inputs take a range, option/boolean
 * inputs take selected choices. Combinations are indexed lazily in O(1) so large parameter grids
 * never allocate all combinations up front, and Top-K retention preserves the true top runs for
 * every ranking metric in bounded memory.
 */
import type { InputSchema, InputValue } from '../../src/plugin';

/** Top runs retained per ranking metric (union across all 4 metrics = at most 4 × K unique runs). */
export const TOP_K_PER_METRIC = 100;
/** Soft warning threshold in the UI (never blocks running; user can cancel anytime with Stop). */
export const WARN_RUNS = 1000;

export interface SweepRange {
    from: number;
    to: number;
    step: number;
}

export type SweepAxis =
    | { kind: 'range'; key: string; from: number; to: number; step: number; type: 'int' | 'float' }
    | { kind: 'choices'; key: string; values: readonly InputValue[] };

export type RankBy = 'net' | 'profitFactor' | 'winRate' | 'drawdown';

export const RANKINGS: ReadonlyArray<{ value: RankBy; label: string }> = [
    { value: 'net', label: 'Net P&L' },
    { value: 'profitFactor', label: 'Profit factor' },
    { value: 'winRate', label: 'Win rate' },
    { value: 'drawdown', label: 'Max drawdown' },
];

/** The figures a run is ranked by. `profitFactor` and `winRate` are null without closed trades. */
export interface RunFigures {
    net: number;
    profitFactor: number | null;
    winRate: number | null;
    maxDrawdown: number;
    trades: number;
    /** The same figures for the trades opened before and after the out-of-sample split, when the run has one. */
    split?: { is: RunFigures; oos: RunFigures };
}

/** The figures a run is ranked by: in-sample only when the run holds trades back for the out-of-sample check. */
export const rankedFigures = (f: RunFigures): RunFigures => f.split?.is ?? f;

/** Number inputs that take a from / to / step range. */
export const isNumericSweepable = (s: InputSchema): boolean => s.type === 'int' || s.type === 'float';

/** Choice inputs (dropdown options or booleans) that take a set of discrete values. */
export const isChoiceSweepable = (s: InputSchema): boolean => s.type === 'bool' || (s.type === 'string' && Array.isArray(s.options) && s.options.length > 1);

/** All inputs a sweep can vary: numeric ranges, option lists, and booleans. */
export const sweepable = (s: InputSchema): boolean => isNumericSweepable(s) || isChoiceSweepable(s);

/** The discrete values a choice input can take. */
export function choiceOptions(s: InputSchema): InputValue[] {
    if (s.type === 'bool') return [true, false];
    if (s.type === 'string' && Array.isArray(s.options)) return [...s.options];
    return [];
}

/** Normalised bounds and step count for a numeric range in O(1), without allocating an array. */
function rangeSpec(r: SweepRange, type: InputSchema['type']): { lo: number; step: number; count: number; denseInt: boolean; firstInt: number } {
    if (![r.from, r.to, r.step].every(Number.isFinite) || !(r.step > 0)) {
        return { lo: 0, step: 1, count: 0, denseInt: false, firstInt: 0 };
    }
    const [lo, hi] = r.from <= r.to ? [r.from, r.to] : [r.to, r.from];
    // The small epsilon keeps `to` in when float steps add up a hair past it.
    const last = Math.floor((hi - lo + r.step * 1e-9) / r.step);
    if (last < 0 || !Number.isFinite(last)) return { lo, step: r.step, count: 0, denseInt: false, firstInt: 0 };
    if (type === 'int' && r.step < 1) {
        // Steps under 1 visit every integer from round(lo) to round(lo + last * step) without gaps.
        const firstInt = Math.round(lo);
        const lastInt = Math.round(lo + last * r.step);
        return { lo, step: r.step, count: Math.max(0, lastInt - firstInt + 1), denseInt: true, firstInt };
    }
    return { lo, step: r.step, count: last + 1, denseInt: false, firstInt: 0 };
}

/** Number of distinct values on one sweep axis, computed in O(1). */
export function axisLength(axis: SweepAxis): number {
    if (axis.kind === 'choices') return axis.values.length;
    return rangeSpec(axis, axis.type).count;
}

/** The `index`-th value (0-based) on one sweep axis, computed in O(1). */
export function axisValueAt(axis: SweepAxis, index: number): InputValue {
    if (axis.kind === 'choices') return axis.values[index]!;
    const spec = rangeSpec(axis, axis.type);
    if (spec.denseInt) return spec.firstInt + index;
    const v = spec.lo + index * spec.step;
    return axis.type === 'int' ? Math.round(v) : Number(v.toPrecision(12));
}

/** Total combinations across `axes` in O(axes.length) (1 when no axis is active). */
export function sweepCount(axes: readonly SweepAxis[]): number {
    let total = 1;
    for (const a of axes) {
        const len = axisLength(a);
        if (len > 0) total *= len;
    }
    return total;
}

/**
 * Decode the `index`-th combination over `base` lazily in O(axes.length), without building an
 * array of all combinations. Matches {@link combinations}'s order (first axis changes slowest).
 */
export function combinationAt(base: Readonly<Record<string, InputValue>>, axes: readonly SweepAxis[], index: number): Record<string, InputValue> {
    const out: Record<string, InputValue> = { ...base };
    let rem = index;
    for (let i = axes.length - 1; i >= 0; i -= 1) {
        const axis = axes[i]!;
        const len = axisLength(axis);
        if (len <= 0) continue;
        const pos = rem % len;
        rem = Math.floor(rem / len);
        out[axis.key] = axisValueAt(axis, pos);
    }
    return out;
}

/** The values of a range, `from` and `to` included, whole numbers for an `int` input; [] when invalid. */
export function rangeValues(r: SweepRange, type: InputSchema['type']): number[] {
    const axis: SweepAxis = { kind: 'range', key: '', from: r.from, to: r.to, step: r.step, type: type === 'int' ? 'int' : 'float' };
    const len = axisLength(axis);
    const out = new Array<number>(len);
    for (let i = 0; i < len; i += 1) out[i] = axisValueAt(axis, i) as number;
    return out;
}

/** Every combination of the swept values over `base`, the first swept input changing slowest. */
export function combinations(base: Readonly<Record<string, InputValue>>, swept: ReadonlyArray<{ key: string; values: readonly InputValue[] }>): Array<Record<string, InputValue>> {
    let out: Array<Record<string, InputValue>> = [{ ...base }];
    for (const { key, values } of swept) {
        if (!values.length) continue;
        out = out.flatMap((combo) => values.map((v) => ({ ...combo, [key]: v })));
    }
    return out;
}

/** How many runs the ranges make: the product of their sizes (1 with none). */
export const runCount = (swept: ReadonlyArray<{ values: readonly unknown[] }>): number => swept.reduce((n, s) => n * Math.max(1, s.values.length), 1);

/** A run's score by `by`: higher is better. Ties fall to the net P&L in {@link rankRuns}. */
function score(f: RunFigures, by: RankBy): number {
    if (by === 'net') return f.net;
    if (by === 'drawdown') return -f.maxDrawdown;
    if (by === 'winRate') return f.winRate ?? -Infinity;
    // No losing trade leaves the profit factor unset: endless when it made money, worst without trades.
    return f.profitFactor ?? (f.net > 0 ? Infinity : -Infinity);
}

function compareEntries(a: { f: RunFigures; i: number }, b: { f: RunFigures; i: number }, by: RankBy): number {
    const fa = rankedFigures(a.f);
    const fb = rankedFigures(b.f);
    return score(fb, by) - score(fa, by) || fb.net - fa.net || a.i - b.i;
}

/** The runs, best first by `by`; equal scores fall to the higher net P&L, then the earlier run. */
export function rankRuns<T>(runs: readonly T[], figures: (run: T) => RunFigures, by: RankBy): T[] {
    return runs
        .map((run, i) => ({ run, i, f: figures(run) }))
        .sort((a, b) => compareEntries(a, b, by))
        .map((x) => x.run);
}

/**
 * Streaming Top-K collector across all four ranking metrics simultaneously.
 * Retains at most `4 × k` unique runs regardless of how many combinations are tested, so switching
 * `Rank by` after a large sweep still returns the exact Top K for every metric.
 */
export function createTopKCollector<T>(figures: (run: T) => RunFigures, k = TOP_K_PER_METRIC) {
    type Entry = { run: T; f: RunFigures; i: number };
    const buckets: Record<RankBy, Entry[]> = { net: [], profitFactor: [], winRate: [], drawdown: [] };
    let seq = 0;

    const insert = (list: Entry[], entry: Entry, by: RankBy): void => {
        if (list.length >= k && compareEntries(entry, list[k - 1]!, by) >= 0) return;
        let lo = 0;
        let hi = list.length;
        while (lo < hi) {
            const mid = (lo + hi) >>> 1;
            if (compareEntries(entry, list[mid]!, by) < 0) hi = mid;
            else lo = mid + 1;
        }
        list.splice(lo, 0, entry);
        if (list.length > k) list.pop();
    };

    return {
        add(run: T): void {
            const entry: Entry = { run, f: figures(run), i: seq++ };
            insert(buckets.net, entry, 'net');
            insert(buckets.profitFactor, entry, 'profitFactor');
            insert(buckets.winRate, entry, 'winRate');
            insert(buckets.drawdown, entry, 'drawdown');
        },
        /** Deduplicated union of the Top K runs across all four metrics, in original insertion order. */
        results(): T[] {
            const seen = new Map<number, T>();
            for (const by of ['net', 'profitFactor', 'winRate', 'drawdown'] as const) {
                for (const e of buckets[by]) seen.set(e.i, e.run);
            }
            return [...seen.entries()].sort((a, b) => a[0] - b[0]).map((x) => x[1]);
        },
    };
}

/** Keep the deduplicated union of the Top K runs across all four ranking metrics. */
export function retainTopRuns<T>(runs: readonly T[], figures: (run: T) => RunFigures, k = TOP_K_PER_METRIC): T[] {
    if (runs.length <= k) return [...runs];
    const collector = createTopKCollector(figures, k);
    for (const r of runs) collector.add(r);
    return collector.results();
}
