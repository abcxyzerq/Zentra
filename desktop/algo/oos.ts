/**
 * The out-of-sample check. A sweep ranks its combinations on the earlier part of the range only and
 * scores them on the held-back rest; these rules mark the combinations whose in-sample result did
 * not carry over, so a result that fits the past by chance is not picked.
 */
import { axisLength, type RunFigures, type SweepAxis } from './sweep';

export interface OverfitRules {
    /** Fewest in-sample trades for a result to count. */
    minTrades: number;
    /** Lowest out-of-sample profit factor. */
    minOosPF: number;
    /** Lowest share of its in-sample monthly pace a combination keeps out of sample (0.5: half). */
    minKeep: number;
    /** A lone peak: the median in-sample net of its neighbors is under this share of its own. */
    minNeighbor: number;
    /** Cut lone peaks instead of only flagging them. */
    cutPeaks: boolean;
}

/** Numbers per combination in a sweep's split figures. */
export const SPLIT_STRIDE = 4;
/** Offsets in one combination's split figures. */
export const SplitStat = { isNet: 0, isTrades: 1, oosNet: 2, oosPF: 3 } as const;

export const DEFAULT_RULES: OverfitRules = { minTrades: 40, minOosPF: 1, minKeep: 0.5, minNeighbor: 0.5, cutPeaks: false };

/** Why a combination is cut. */
export type Cut = 'few' | 'isLoss' | 'oosLoss' | 'fades' | 'peak';

export interface SplitCheck {
    /** The first rule the combination fails, or null when it holds up. */
    cut: Cut | null;
    /** Its out-of-sample pace over its in-sample pace; null when the in-sample part did not make money. */
    keep: number | null;
    /** Its in-sample result stands alone: its neighbors did far worse. A warning unless the rules cut peaks. */
    peak: boolean;
}

/** The time that holds back the last `oosShare` (0..1) of `[from, to]` for the out-of-sample check. */
export const splitTime = (from: number, to: number, oosShare: number): number => Math.round(to - (to - from) * oosShare);

/** A profit factor with no losing trade: endless when the trades made money, 0 without trades. */
export const profitFactorOf = (f: RunFigures): number => f.profitFactor ?? (f.net > 0 ? Infinity : 0);

/** Out-of-sample net per unit of time over in-sample net per unit of time; null when the in-sample net is not positive. */
export function keepRatio(split: NonNullable<RunFigures['split']>, isSpan: number, oosSpan: number): number | null {
    if (!(split.is.net > 0) || !(isSpan > 0) || !(oosSpan > 0)) return null;
    return split.oos.net / oosSpan / (split.is.net / isSpan);
}

/**
 * The first rule a combination fails, or null when it holds up. `keep` is {@link keepRatio}'s
 * result for it. Lone peaks are left to {@link checkRun}.
 */
export function cutOf(split: NonNullable<RunFigures['split']>, keep: number | null, rules: OverfitRules): Exclude<Cut, 'peak'> | null {
    if (split.is.trades < rules.minTrades) return 'few';
    // A loss in sample is the plainer reason: no ranking would pick it, whatever happened after.
    if (!(split.is.net > 0)) return 'isLoss';
    if (profitFactorOf(split.oos) < rules.minOosPF) return 'oosLoss';
    if (keep !== null && keep < rules.minKeep) return 'fades';
    return null;
}

/**
 * The median in-sample net of the combinations one step away from `index` on one axis (the
 * neighbors), or null when none ran. `isNets[j * stride]` is combination `j`'s in-sample net, in
 * the sweep's combination order: the last axis changes fastest.
 */
export function neighborMedian(isNets: ArrayLike<number>, axes: readonly SweepAxis[], index: number, stride = 1): number | null {
    const values: number[] = [];
    let step = 1;
    for (let k = axes.length - 1; k >= 0; k -= 1) {
        const len = axisLength(axes[k]!);
        if (len <= 0) continue;
        const pos = Math.floor(index / step) % len;
        if (pos > 0) values.push(isNets[(index - step) * stride]!);
        if (pos < len - 1) values.push(isNets[(index + step) * stride]!);
        step *= len;
    }
    const finite = values.filter(Number.isFinite).sort((a, b) => a - b);
    if (!finite.length) return null;
    const mid = finite.length >> 1;
    return finite.length % 2 ? finite[mid]! : (finite[mid - 1]! + finite[mid]!) / 2;
}

/** Check one run against the rules. `neighbors` is {@link neighborMedian}'s result, null when unknown. */
export function checkRun(split: NonNullable<RunFigures['split']>, spans: { is: number; oos: number }, neighbors: number | null, rules: OverfitRules): SplitCheck {
    const keep = keepRatio(split, spans.is, spans.oos);
    const peak = split.is.net > 0 && neighbors !== null && neighbors < split.is.net * rules.minNeighbor;
    const cut = cutOf(split, keep, rules) ?? (peak && rules.cutPeaks ? 'peak' : null);
    return { cut, keep, peak };
}

/** Check the combination at `index` of a sweep's split figures (see {@link SplitStat}); null when it did not run. */
export function checkCombo(stats: ArrayLike<number>, axes: readonly SweepAxis[], index: number, spans: { is: number; oos: number }, rules: OverfitRules): SplitCheck | null {
    const o = index * SPLIT_STRIDE;
    const isNet = stats[o + SplitStat.isNet]!;
    if (!Number.isFinite(isNet)) return null;
    const seg = (net: number, trades: number, profitFactor: number | null): RunFigures => ({ net, trades, profitFactor, winRate: null, maxDrawdown: 0 });
    const split = { is: seg(isNet, stats[o + SplitStat.isTrades]!, null), oos: seg(stats[o + SplitStat.oosNet]!, 0, stats[o + SplitStat.oosPF]!) };
    return checkRun(split, spans, neighborMedian(stats, axes, index, SPLIT_STRIDE), rules);
}

export interface SplitSummary {
    /** Combinations that ran. */
    combos: number;
    holds: number;
    /** Combinations with an out-of-sample profit. */
    profitableOos: number;
    medianOos: number | null;
    cuts: Record<Cut, number>;
    /** Lone peaks that were only flagged, not cut. */
    flagged: number;
}

/** Count every combination of a sweep's split figures by the rules. */
export function summarizeSplit(stats: ArrayLike<number>, axes: readonly SweepAxis[], spans: { is: number; oos: number }, rules: OverfitRules): SplitSummary {
    const out: SplitSummary = { combos: 0, holds: 0, profitableOos: 0, medianOos: null, cuts: { few: 0, isLoss: 0, oosLoss: 0, fades: 0, peak: 0 }, flagged: 0 };
    const oos: number[] = [];
    const n = Math.floor(stats.length / SPLIT_STRIDE);
    for (let i = 0; i < n; i += 1) {
        const c = checkCombo(stats, axes, i, spans, rules);
        if (!c) continue;
        out.combos += 1;
        const net = stats[i * SPLIT_STRIDE + SplitStat.oosNet]!;
        oos.push(net);
        if (net > 0) out.profitableOos += 1;
        if (c.cut) out.cuts[c.cut] += 1;
        else {
            out.holds += 1;
            if (c.peak) out.flagged += 1;
        }
    }
    if (oos.length) {
        oos.sort((a, b) => a - b);
        const mid = oos.length >> 1;
        out.medianOos = oos.length % 2 ? oos[mid]! : (oos[mid - 1]! + oos[mid]!) / 2;
    }
    return out;
}
