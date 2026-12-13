// @vitest-environment jsdom
// The kit's SVG charts and the axis math they share.
import { describe, expect, it } from 'vitest';
import { t } from '@luxalgo/vela-ui';
import { compactNumber, niceStep, valueAxis } from '@luxalgo/vela-ui/chart';
import { createBarChart } from '@luxalgo/vela-ui/bar-chart';
import { createLineChart } from '@luxalgo/vela-ui/line-chart';

/** jsdom lays nothing out: give a chart's root the size its parent would. */
function sized<T extends { el: HTMLElement }>(chart: T, w = 400, h = 200): T {
    Object.defineProperty(chart.el, 'clientWidth', { value: w });
    Object.defineProperty(chart.el, 'clientHeight', { value: h });
    return chart;
}
const all = (el: Element, slot: string) => [...el.querySelectorAll(`[data-slot="${slot}"]`)];

describe('axis math', () => {
    it('steps by 1, 2 or 5 times a power of ten', () => {
        expect(niceStep(100, 4)).toBe(50);
        expect(niceStep(7, 4)).toBe(2);
        expect(niceStep(0.9, 3)).toBeCloseTo(0.5);
    });

    it('widens a value axis to whole steps, with zero on a tick', () => {
        const axis = valueAxis(-37, 112, 4);
        expect(axis.min).toBeLessThanOrEqual(-37);
        expect(axis.max).toBeGreaterThanOrEqual(112);
        expect(axis.ticks).toContain(0);
        expect(axis.ticks[0]).toBe(axis.min);
        expect(axis.ticks[axis.ticks.length - 1]).toBe(axis.max);
    });

    it('keeps every tick inside the plot, none above the top bound', () => {
        // Between -12k and +21k the axis rounds to -20k..30k; its ticks once stepped again on
        // the rounded span and reached 40k above the plot.
        const axis = valueAxis(-12_000, 21_000, 4);
        expect([axis.min, axis.max, axis.step]).toEqual([-20_000, 30_000, 10_000]);
        expect(axis.ticks).toEqual([-20_000, -10_000, 0, 10_000, 20_000, 30_000]);
    });

    it('labels zero and steps evenly on all-negative, all-positive and flat data', () => {
        for (const [lo, hi] of [
            [-25_000, 8_000],
            [-4_400, 0],
            [0, 17.3],
            [-0.3, 0.7],
            [0, 0],
        ] as const) {
            const { min, max, step, ticks } = valueAxis(lo, hi, 4);
            expect(min).toBeLessThanOrEqual(lo);
            expect(max).toBeGreaterThanOrEqual(hi);
            expect(ticks[0]).toBe(min);
            expect(ticks[ticks.length - 1]).toBeCloseTo(max, 10);
            expect(ticks).toContain(0);
            for (let i = 1; i < ticks.length; i += 1) expect(ticks[i]! - ticks[i - 1]!).toBeCloseTo(step, 10);
        }
    });

    it('writes compact numbers', () => {
        expect(compactNumber(1234)).toBe('1.2k');
        expect(compactNumber(-3_400_000)).toBe('-3.4M');
        expect(compactNumber(0.25)).toBe('0.25');
    });
});

describe('bar-chart', () => {
    it('draws a bar per datum, toned by sign unless it names its own tone', () => {
        const chart = sized(createBarChart({ axes: true, axisTitle: 'P&L' }));
        chart.setData([{ label: 'Mon', value: 40 }, { label: 'Tue', value: -15 }, { label: 'Wed', value: 5, tone: 'muted' }], [{ at: 1, color: t.accent.var }]);
        const bars = all(chart.el, 'bar-chart-bar');
        expect(bars.map((b) => b.getAttribute('data-tone'))).toEqual(['profit', 'loss', 'muted']);
        expect(all(chart.el, 'bar-chart-grid').some((g) => g.hasAttribute('data-zero'))).toBe(true);
        expect(all(chart.el, 'bar-chart-label').some((l) => l.hasAttribute('data-title') && l.textContent === 'P&L')).toBe(true);
        expect((all(chart.el, 'bar-chart-marker')[0] as SVGElement).getAttribute('style')).toBe('stroke: var(--vela-accent)');
    });

    it('draws nothing without room or data', () => {
        const chart = createBarChart();
        chart.setData([{ label: 'Mon', value: 1 }]);
        expect(chart.el.querySelector('svg')!.children).toHaveLength(0);
    });
});

describe('line-chart', () => {
    it('takes the profit tone when it ends at or above its baseline, the loss tone below', () => {
        const chart = sized(createLineChart({ axes: true }));
        chart.setData([{ x: 0, y: 0 }, { x: 1, y: 5 }, { x: 2, y: 3 }]);
        expect(chart.el.dataset.tone).toBe('profit');
        expect(all(chart.el, 'line-chart-label').length).toBeGreaterThan(0);
        chart.setData([{ x: 0, y: 0 }, { x: 1, y: -2 }]);
        expect(chart.el.dataset.tone).toBe('loss');
        chart.setAxes(false);
        expect(all(chart.el, 'line-chart-label')).toHaveLength(0);
    });

    it('draws what is over its baseline in the profit tone and what is under it in the loss tone', () => {
        const chart = sized(createLineChart());
        chart.setData([{ x: 0, y: 0 }, { x: 1, y: 6 }, { x: 2, y: -2 }]);
        const lines = all(chart.el, 'line-chart-line');
        const areas = all(chart.el, 'line-chart-area');
        expect(lines.map((l) => l.getAttribute('data-side'))).toEqual(['up', 'down']);
        expect(areas.map((a) => a.getAttribute('data-side'))).toEqual(['up', 'down']);
        // Each half is clipped at the baseline: the profit half ends where the loss half starts.
        const rect = (side: string) => {
            const clip = lines.find((l) => l.getAttribute('data-side') === side)!.getAttribute('clip-path')!.match(/#([^)]+)/)![1]!;
            const r = chart.el.querySelector(`[id="${clip}"] rect`)!;
            return { y: Number(r.getAttribute('y')), h: Number(r.getAttribute('height')) };
        };
        // 6 over 0 over -2, padded by 8% of the 8 span, on a 200px plot: zero sits at 54/200 of the height.
        const zero = 200 - ((0 - -2.64) / (8 * 1.16)) * 200;
        expect(rect('up').y + rect('up').h).toBeCloseTo(zero, 0);
        expect(rect('down').y).toBeCloseTo(zero, 0);
    });
});

