import { describe, it, expect } from 'vitest';
import { computePaneScale } from '../src/renderers/native/core/autoscale';
import type { IndicatorModel } from '../src/core/model/indicator';
import type { OHLCV } from '../src/core/model/ohlcv';

/**
 * Script drawings (lines, boxes, labels) paint where they fall: they set a pane's window only
 * when nothing else on it has a value in view, so a far level never squeezes the bars.
 */

const bars: OHLCV[] = [
    { time: 0, open: 28_200, high: 28_500, low: 28_100, close: 28_400, volume: 1 },
    { time: 1, open: 28_400, high: 28_450, low: 28_300, close: 28_350, volume: 1 },
];
const farLevels = { min: 26_900, max: 28_500 };

function plotModel(values: number[]): IndicatorModel {
    return {
        id: 'ema', title: 'EMA', overlay: true, paneHint: 'price', paneId: 'price',
        series: [{ id: 'ema:0', title: 'EMA', paneId: 'price', kind: 'line', points: values.map((value, i) => ({ time: i, value })), style: { color: '#fff', width: 1, lineStyle: 'solid' } }],
        fills: [], backgrounds: [], priceLines: [], inputs: [], inputValues: {},
    };
}

describe('autoscale — script drawings', () => {
    it('leaves the bars window alone when a drawing lies far below them', () => {
        expect(computePaneScale([], bars, true, 0, 1, farLevels)).toEqual(computePaneScale([], bars, true, 0, 1));
    });

    it('still fits the plots next to the bars, but not the drawings', () => {
        const s = computePaneScale([plotModel([27_800, 27_900])], bars, true, 0, 1, farLevels);
        expect(s.min).toBeLessThan(27_800);
        expect(s.min).toBeGreaterThan(26_900);
    });

    it('fits the series painted from another pane like its own', () => {
        expect(computePaneScale([], bars, true, 0, 1, null, false, () => 0, undefined, { min: 27_000, max: 27_100 }).min).toBeLessThan(27_000);
    });

    it('fits the drawings of a pane that has nothing else to measure', () => {
        const s = computePaneScale([], bars, false, 0, 1, farLevels);
        expect(s.min).toBeLessThan(26_900);
        expect(s.max).toBeGreaterThan(28_500);
    });
});
