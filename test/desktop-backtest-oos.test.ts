// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from 'vitest';
import { runBacktestFigures, runBacktestSweepRun } from '../desktop/algo/backtest';
import { colorSlots, curveDrawdown, exitMix, MAX_COMPARED, splitTrades, sumCurves } from '../desktop/algo/compare';
import { checkCombo, checkRun, cutOf, DEFAULT_RULES, keepRatio, neighborMedian, splitTime, summarizeSplit } from '../desktop/algo/oos';
import { rankRuns, type RunFigures, type SweepAxis } from '../desktop/algo/sweep';
import { deletePreset, listPresets, savePreset } from '../desktop/shell/backtest-presets';
import type { ScriptTarget } from '../desktop/indicators/script/runtime';
import type { PaperSpec } from '../desktop/replay/paper';
import type { OHLCV } from '../src/plugin';

const spec: PaperSpec = { symbol: 'EURUSD', digits: 5, tickSize: 0.00001, tickValueProfit: 1, tickValueLoss: 1, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, currencyProfit: 'USD', spread: 0 };
const H = 3_600_000;
const bar = (i: number, price: number): OHLCV => ({ time: i * H, open: price, high: price, low: price, close: price, volume: 1 });

const fig = (net: number, trades = 50, profitFactor: number | null = 1.5): RunFigures => ({ net, profitFactor, winRate: 0.5, maxDrawdown: 10, trades });
const split = (isNet: number, oosNet: number, isTrades = 50, oosPF: number | null = 1.5) => ({ is: fig(isNet, isTrades), oos: fig(oosNet, 20, oosPF) });

describe('out-of-sample split in the simulator', () => {
    // Long on bar 0 (filled at bar 1, 1.00), flat at bar 2 (closed at bar 3, 1.01); long again at bar 4 (bar 5, 1.01), flat at bar 6 (bar 7, 1.00).
    const prices = [1, 1, 1.005, 1.01, 1.01, 1.01, 1.005, 1];
    const bars = prices.map((p, i) => bar(i, p));
    const target: ScriptTarget = {
        signal: [1, null, 0, null, 1, null, 0, null],
        volume: prices.map(() => 0.1),
        sl: prices.map(() => 0),
        tp: prices.map(() => 0),
    };

    it('scores the trades opened before and after the split apart', () => {
        const f = runBacktestFigures(bars, target, { spec, split: 4 * H });
        expect(f.trades).toBe(2);
        expect(f.split!.is.trades).toBe(1);
        expect(f.split!.oos.trades).toBe(1);
        expect(f.split!.is.net).toBeGreaterThan(0);
        expect(f.split!.oos.net).toBeLessThan(0);
        expect(f.split!.is.net + f.split!.oos.net).toBeCloseTo(f.net, 6);
        // The out-of-sample drawdown starts at the split, so it misses nothing from before it.
        expect(f.split!.oos.maxDrawdown).toBeGreaterThan(0);
        expect(f.split!.is.maxDrawdown).toBe(0);
    });

    it('leaves the figures alone without a split', () => {
        expect(runBacktestFigures(bars, target, { spec }).split).toBeUndefined();
        expect(runBacktestSweepRun(bars, target, { spec, split: 4 * H }, 8).figures.split?.is.trades).toBe(1);
    });
});

describe('ranking with a split', () => {
    it('ranks on the in-sample figures only', () => {
        const a = { ...fig(100), split: split(10, 90) };
        const b = { ...fig(60), split: split(50, 10) };
        expect(rankRuns([a, b], (r) => r, 'net')).toEqual([b, a]);
        expect(rankRuns([fig(100), fig(60)], (r) => r, 'net')[0]!.net).toBe(100);
    });
});

describe('overfit rules', () => {
    it('places the split before the held-back share', () => {
        expect(splitTime(0, 1200, 1 / 3)).toBe(800);
    });

    it('compares the out-of-sample pace with the in-sample pace', () => {
        // 8 months in sample, 4 out: half the in-sample net out of sample keeps the same pace.
        expect(keepRatio(split(40, 20), 8, 4)).toBeCloseTo(1);
        expect(keepRatio(split(40, 5), 8, 4)).toBeCloseTo(0.25);
        expect(keepRatio(split(-5, 20), 8, 4)).toBeNull();
    });

    it('cuts with the first rule a combination fails', () => {
        const r = DEFAULT_RULES;
        expect(cutOf(split(40, 20), 1, r)).toBeNull();
        expect(cutOf(split(40, 20, 12), 1, r)).toBe('few');
        expect(cutOf(split(-5, 20), null, r)).toBe('isLoss');
        expect(cutOf(split(40, -3, 50, 0.8), 1, r)).toBe('oosLoss');
        expect(cutOf(split(40, 2), 0.2, r)).toBe('fades');
        // Too few trades says more than any figure computed from them.
        expect(cutOf(split(-5, -3, 12, 0.5), null, r)).toBe('few');
        // A loss out of sample is reported before the fading pace it also causes.
        expect(cutOf(split(40, -3, 50, 0.8), -0.1, r)).toBe('oosLoss');
        // No losing trade out of sample: an endless profit factor passes.
        expect(cutOf(split(40, 20, 50, null), 1, r)).toBeNull();
    });

    it('flags a lone peak and cuts it only when asked', () => {
        const s = split(40, 20);
        expect(checkRun(s, { is: 8, oos: 4 }, 10, DEFAULT_RULES)).toEqual({ cut: null, keep: 1, peak: true });
        expect(checkRun(s, { is: 8, oos: 4 }, 30, DEFAULT_RULES).peak).toBe(false);
        expect(checkRun(s, { is: 8, oos: 4 }, null, DEFAULT_RULES).peak).toBe(false);
        expect(checkRun(s, { is: 8, oos: 4 }, 10, { ...DEFAULT_RULES, cutPeaks: true }).cut).toBe('peak');
    });

    it('finds the neighbors one step away on each axis', () => {
        // 3 × 4 grid, last axis fastest: index = a * 4 + b.
        const axes: SweepAxis[] = [
            { kind: 'choices', key: 'a', values: [1, 2, 3] },
            { kind: 'range', key: 'b', from: 1, to: 4, step: 1, type: 'int' },
        ];
        const nets = Float64Array.from({ length: 12 }, (_, i) => i);
        // Index 5 (a=1, b=1): neighbors 4, 6 (b ± 1) and 1, 9 (a ± 1).
        expect(neighborMedian(nets, axes, 5)).toBe(5);
        // Index 0: neighbors 1 and 4 only.
        expect(neighborMedian(nets, axes, 0)).toBe(2.5);
        nets[1] = NaN;
        expect(neighborMedian(nets, axes, 0)).toBe(4);
        expect(neighborMedian(Float64Array.of(3), [], 0)).toBeNull();
    });
});

describe('color slots', () => {
    it('keeps a strategy on its color when another is removed', () => {
        const first = colorSlots(['a', 'b', 'c'], {});
        expect(first).toEqual({ a: 0, b: 1, c: 2 });
        const next = colorSlots(['a', 'c', 'd'], first);
        expect(next).toEqual({ a: 0, c: 2, d: 1 });
    });

    it('gives each strategy its own color, up to the cap', () => {
        const ids = Array.from({ length: MAX_COMPARED + 2 }, (_, i) => `s${i}`);
        const slots = colorSlots(ids, { s0: 3, s1: 3 });
        expect(Object.keys(slots)).toHaveLength(MAX_COMPARED);
        expect(new Set(Object.values(slots)).size).toBe(MAX_COMPARED);
        expect(slots.s0).toBe(3);
    });
});

describe('presets', () => {
    beforeEach(() => localStorage.clear());

    it('saves, lists newest first, replaces by name and deletes', () => {
        savePreset('s1', { name: 'Wide stops', inputs: { pivot: 5 } }, 1);
        const b = savePreset('s1', { name: 'Fast', inputs: { pivot: 3 }, props: { capital: 10_000 } }, 2);
        expect(listPresets('s1').map((p) => p.name)).toEqual(['Fast', 'Wide stops']);
        savePreset('s1', { name: ' Wide stops ', inputs: { pivot: 8 } }, 3);
        expect(listPresets('s1').map((p) => [p.name, p.inputs.pivot])).toEqual([
            ['Wide stops', 8],
            ['Fast', 3],
        ]);
        deletePreset('s1', b.id);
        expect(listPresets('s1')).toHaveLength(1);
        expect(listPresets('other')).toEqual([]);
    });

    it('drops what it cannot read', () => {
        localStorage.setItem('zentra.backtest.presets', JSON.stringify({ s1: [{ id: 'x', name: '', inputs: {} }, { id: 'y', name: 'Ok', inputs: { a: 1, b: { bad: 1 } } }], s2: 'nope' }));
        expect(listPresets('s1')).toEqual([{ id: 'y', name: 'Ok', inputs: { a: 1 }, savedAt: 0 }]);
    });
});

describe('every combination by the rules', () => {
    // Three combinations on one axis: [isNet, isTrades, oosNet, oosPF].
    const axes: SweepAxis[] = [{ kind: 'choices', key: 'a', values: [1, 2, 3] }];
    const stats = Float64Array.of(40, 50, 20, 1.5, /**/ 40, 10, 20, 1.5, /**/ 40, 50, -5, 0.6);

    it('checks one combination from the flat figures', () => {
        expect(checkCombo(stats, axes, 0, { is: 8, oos: 4 }, DEFAULT_RULES)).toMatchObject({ cut: null, keep: 1 });
        expect(checkCombo(stats, axes, 1, { is: 8, oos: 4 }, DEFAULT_RULES)!.cut).toBe('few');
        expect(checkCombo(Float64Array.of(NaN, NaN, NaN, NaN), [], 0, { is: 8, oos: 4 }, DEFAULT_RULES)).toBeNull();
    });

    it('counts them all', () => {
        expect(summarizeSplit(stats, axes, { is: 8, oos: 4 }, DEFAULT_RULES)).toEqual({
            combos: 3,
            holds: 1,
            profitableOos: 2,
            medianOos: 20,
            cuts: { few: 1, isLoss: 0, oosLoss: 1, fades: 0, peak: 0 },
            flagged: 0,
        });
    });
});

describe('compare helpers', () => {
    it('sums market curves on a shared time grid, holding each value between points', () => {
        const a = [
            { x: 0, y: 0 },
            { x: 10, y: 100 },
        ];
        const b = [
            { x: 5, y: -20 },
            { x: 10, y: 40 },
        ];
        expect(sumCurves([a, b], 3)).toEqual([
            { x: 0, y: 0 },
            { x: 5, y: -20 },
            { x: 10, y: 140 },
        ]);
        expect(sumCurves([], 3)).toEqual([]);
    });

    it('measures drawdown from the running high over the account', () => {
        expect(curveDrawdown([{ y: 0 }, { y: 100 }, { y: 50 }, { y: 120 }], 1000)).toBeCloseTo(50 / 1100);
    });

    it('splits trades by their open time', () => {
        const out = splitTrades(
            [
                { openedAt: 1, net: 10 },
                { openedAt: 2, net: -4 },
                { openedAt: 5, net: 7 },
            ],
            5,
        );
        expect(out.is).toEqual({ net: 6, trades: 2, grossWin: 10, grossLoss: 4 });
        expect(out.oos).toEqual({ net: 7, trades: 1, grossWin: 7, grossLoss: 0 });
    });

    it('folds rare exit reasons into Other', () => {
        expect(exitMix(['tp', 'sl', 'tp', 'close', 'x', 'y'], 3)).toEqual([
            { reason: 'tp', count: 2 },
            { reason: 'close', count: 1 },
            { reason: 'Other', count: 3 },
        ]);
    });
});
