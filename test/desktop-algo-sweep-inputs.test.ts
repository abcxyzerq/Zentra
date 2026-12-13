import { describe, expect, it } from 'vitest';
import {
    axisLength,
    axisValueAt,
    choiceOptions,
    combinationAt,
    combinations,
    createTopKCollector,
    isChoiceSweepable,
    isNumericSweepable,
    rangeValues,
    rankRuns,
    retainTopRuns,
    runCount,
    sweepable,
    sweepCount,
    type RunFigures,
    type SweepAxis,
} from '../desktop/algo/sweep';

describe('input sweep', () => {
    it('lists the values of a range, both ends included', () => {
        expect(rangeValues({ from: 5, to: 20, step: 5 }, 'int')).toEqual([5, 10, 15, 20]);
        expect(rangeValues({ from: 20, to: 5, step: 5 }, 'int')).toEqual([5, 10, 15, 20]);
        expect(rangeValues({ from: 0.1, to: 0.3, step: 0.1 }, 'float')).toEqual([0.1, 0.2, 0.3]);
        // An int input never repeats a value when the step is under one.
        expect(rangeValues({ from: 1, to: 2, step: 0.4 }, 'int')).toEqual([1, 2]);
        expect(rangeValues({ from: 1, to: 1.6, step: 0.4 }, 'int')).toEqual([1]);
        expect(rangeValues({ from: 1, to: 2, step: 0 }, 'int')).toEqual([]);
        expect(rangeValues({ from: Number.NaN, to: 2, step: 1 }, 'int')).toEqual([]);
    });

    it('makes every combination over the base inputs', () => {
        const swept = [
            { key: 'fast', values: [5, 10] },
            { key: 'slow', values: [20, 30, 40] },
        ];
        const combos = combinations({ fast: 9, slow: 21, src: 'close' }, swept);
        expect(runCount(swept)).toBe(6);
        expect(combos).toHaveLength(6);
        expect(combos[0]).toEqual({ fast: 5, slow: 20, src: 'close' });
        expect(combos[5]).toEqual({ fast: 10, slow: 40, src: 'close' });
        expect(combinations({ a: 1 }, [])).toEqual([{ a: 1 }]);
    });

    it('counts and decodes large sweeps lazily in O(1) without allocating all combinations', () => {
        const axes: SweepAxis[] = [
            { kind: 'range', key: 'a', from: 1, to: 100, step: 1, type: 'int' },
            { kind: 'range', key: 'b', from: 1, to: 100, step: 1, type: 'int' },
            { kind: 'choices', key: 'stop', values: ['Sweep extreme', 'FVG edge'] },
        ];
        expect(axisLength(axes[0]!)).toBe(100);
        expect(axisValueAt(axes[0]!, 99)).toBe(100);
        expect(sweepCount(axes)).toBe(20_000);
        // First axis changes slowest, last axis changes fastest.
        expect(combinationAt({ fixed: 7 }, axes, 0)).toEqual({ fixed: 7, a: 1, b: 1, stop: 'Sweep extreme' });
        expect(combinationAt({ fixed: 7 }, axes, 1)).toEqual({ fixed: 7, a: 1, b: 1, stop: 'FVG edge' });
        expect(combinationAt({ fixed: 7 }, axes, 2)).toEqual({ fixed: 7, a: 1, b: 2, stop: 'Sweep extreme' });
        expect(combinationAt({ fixed: 7 }, axes, 19_999)).toEqual({ fixed: 7, a: 100, b: 100, stop: 'FVG edge' });
    });

    it('ranks runs by the figure asked for, ties by net P&L', () => {
        const runs: Array<RunFigures & { id: string }> = [
            { id: 'a', net: 100, profitFactor: 1.5, winRate: 0.5, maxDrawdown: 80, trades: 10 },
            { id: 'b', net: 300, profitFactor: 1.2, winRate: 0.4, maxDrawdown: 200, trades: 30 },
            { id: 'c', net: 50, profitFactor: null, winRate: 1, maxDrawdown: 10, trades: 2 },
            { id: 'd', net: 0, profitFactor: null, winRate: null, maxDrawdown: 0, trades: 0 },
        ];
        const ids = (by: Parameters<typeof rankRuns>[2]) => rankRuns(runs, (r) => r, by).map((r) => r.id);
        expect(ids('net')).toEqual(['b', 'a', 'c', 'd']);
        // A run without a losing trade has an endless profit factor; one without trades the worst.
        expect(ids('profitFactor')).toEqual(['c', 'a', 'b', 'd']);
        expect(ids('winRate')).toEqual(['c', 'a', 'b', 'd']);
        expect(ids('drawdown')).toEqual(['d', 'c', 'a', 'b']);
    });

    it('treats option lists and booleans as sweepable choices and mixes them with numeric ranges', () => {
        const stopInput = { key: 'stop', title: 'Stop loss at', type: 'string' as const, defval: 'Sweep extreme', options: ['Sweep extreme', 'FVG edge'] };
        const flagInput = { key: 'filter', title: 'Filter', type: 'bool' as const, defval: true };
        const freeText = { key: 'note', title: 'Note', type: 'string' as const, defval: 'abc' };
        const numInput = { key: 'pivot', title: 'Pivot', type: 'int' as const, defval: 5 };

        expect(sweepable(stopInput)).toBe(true);
        expect(isChoiceSweepable(stopInput)).toBe(true);
        expect(isNumericSweepable(stopInput)).toBe(false);
        expect(choiceOptions(stopInput)).toEqual(['Sweep extreme', 'FVG edge']);

        expect(sweepable(flagInput)).toBe(true);
        expect(choiceOptions(flagInput)).toEqual([true, false]);
        expect(sweepable(freeText)).toBe(false);
        expect(isNumericSweepable(numInput)).toBe(true);

        const combos = combinations({ pivot: 5, stop: 'Sweep extreme', filter: true }, [
            { key: 'pivot', values: [5, 7] },
            { key: 'stop', values: ['Sweep extreme', 'FVG edge'] },
            { key: 'filter', values: [true, false] },
        ]);
        expect(combos).toHaveLength(8);
        expect(combos[0]).toEqual({ pivot: 5, stop: 'Sweep extreme', filter: true });
        expect(combos[7]).toEqual({ pivot: 7, stop: 'FVG edge', filter: false });
    });

    it('retains the exact Top K for every ranking metric in bounded memory', () => {
        const all: Array<{ id: number; f: RunFigures }> = Array.from({ length: 500 }, (_, i) => ({
            id: i,
            f: {
                net: (i * 37) % 500,
                profitFactor: 0.5 + ((i * 73) % 500) / 100,
                winRate: ((i * 19) % 100) / 100,
                maxDrawdown: (i * 97) % 500,
                trades: 10,
            },
        }));
        const collector = createTopKCollector<(typeof all)[number]>((x) => x.f, 5);
        for (const item of all) collector.add(item);
        const kept = collector.results();
        expect(kept.length).toBeLessThanOrEqual(20);
        // Every metric's Top 5 must match ranking the full 500-run array identically.
        for (const by of ['net', 'profitFactor', 'winRate', 'drawdown'] as const) {
            const expectedTop5 = rankRuns(all, (x) => x.f, by)
                .slice(0, 5)
                .map((x) => x.id);
            const actualTop5 = rankRuns(kept, (x) => x.f, by)
                .slice(0, 5)
                .map((x) => x.id);
            expect(actualTop5).toEqual(expectedTop5);
        }
        expect(retainTopRuns(all, (x) => x.f, 5).map((x) => x.id)).toEqual(kept.map((x) => x.id));
    });
});
