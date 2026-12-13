import { describe, expect, it } from 'vitest';
import { compileScript, createTa, prepareBars, runPreparedScript, runScript, ScriptError } from '../desktop/indicators/script/runtime';
import type { OHLCV } from '../src/plugin';

const bars = (closes: number[]): OHLCV[] => closes.map((c, i) => ({ time: i * 60_000, open: c, high: c + 1, low: c - 1, close: c, volume: 10 }));

describe('indicator script runtime', () => {
    it('reads the title, overlay and inputs, and applies input overrides', () => {
        const src = `indicator('Two MAs', { overlay: false });
const n = input('length', 3, { title: 'Length', min: 1 });
const on = input('show', true);
const mode = input('mode', 'a', { options: ['a', 'b'] });
plot(ta.sma(close, n), 'SMA');`;
        const out = runScript(src, bars([1, 2, 3, 4, 5]), { length: 2 });
        expect(out.title).toBe('Two MAs');
        expect(out.overlay).toBe(false);
        expect(out.inputs.map((i) => [i.key, i.type, i.defval])).toEqual([
            ['length', 'int', 3],
            ['show', 'bool', true],
            ['mode', 'string', 'a'],
        ]);
        expect(out.inputs[2]!.options).toEqual(['a', 'b']);
        expect(out.plots[0]!.values).toEqual([null, 1.5, 2.5, 3.5, 4.5]);
    });

    it('broadcasts a number plot and maps style options', () => {
        const out = runScript(`plot(70, 'Level', { style: 'step', lineStyle: 'dashed', width: 2 });`, bars([1, 2]));
        expect(out.plots[0]).toMatchObject({ values: [70, 70], kind: 'step', lineStyle: 'dashed', width: 2 });
    });

    it('reports syntax and runtime errors with the script line', () => {
        expect(() => runScript('const a = ;', [])).toThrow(ScriptError);
        try {
            runScript(`indicator('x');\nconst a = 1;\nnope();`, bars([1]));
            expect.unreachable();
        } catch (err) {
            expect(err).toBeInstanceOf(ScriptError);
            expect((err as ScriptError).line).toBe(3);
        }
    });

    it('returns what was declared before a runtime error when tolerant', () => {
        const out = runScript(`indicator('Late');\ninput('n', 5);\nclose[0].toFixed();`, [], {}, true);
        expect(out.title).toBe('Late');
        expect(out.inputs).toHaveLength(1);
    });

    it('computes the ta helpers', () => {
        const ta = createTa(bars([1, 2, 3, 4, 5, 4, 3]));
        expect(ta.ema([1, 2, 3, 4, 5, 4, 3], 3)).toEqual([null, null, 2, 3, 4, 4, 3.5]);
        expect(ta.highest([1, 2, 3, 4, 5, 4, 3], 2)).toEqual([null, 2, 3, 4, 5, 5, 4]);
        expect(ta.change([1, 2, 4, 4, 5, 4, 3], 2)).toEqual([null, null, 3, 2, 1, 0, -2]);
        const rsi = ta.rsi([1, 2, 3, 4, 5, 4, 3], 2);
        expect(rsi[2]).toBe(100);
        expect(rsi[6]!).toBeLessThan(50);
    });

    it('marks crosses only on the bar where they happen', () => {
        const ta = createTa(bars([0, 0, 0, 0, 0]));
        const a = [1, 2, 3, 2, 1];
        expect(ta.crossover(a, 2.5)).toEqual([false, false, true, false, false]);
        expect(ta.crossunder(a, 2.5)).toEqual([false, false, false, true, false]);
        // Touching the line and leaving again is not a cross.
        expect(createTa(bars([0, 0, 0])).crossover([1, 2, 1], 2)).toEqual([false, false, false]);
    });
    it('records boxes and labels, and validates their numbers', () => {
        const out = runScript(`box(1, 3, 1, 2, { color: 'red', text: 'Zone' }); label(2, 1.5, 'Here', { style: 'up', size: 'huge' });`, bars([1, 2, 3, 4]));
        expect(out.boxes).toEqual([{ left: 1, right: 3, top: 2, bottom: 1, color: 'red', text: 'Zone' }]);
        expect(out.labels).toEqual([{ bar: 2, price: 1.5, text: 'Here', style: 'up', size: 'small' }]);
        expect(() => runScript(`box(0, 1, null, 2);`, bars([1, 2]))).toThrow('box top must be a number');
    });

    it('keeps rolling ta helpers accurate across null gaps and skips drawings in headless mode', () => {
        const series: Array<number | null> = [1, 2, null, 4, 6, 8, 2];
        const ta = createTa(bars([1, 2, 3, 4, 6, 8, 2]));
        expect(ta.sma(series, 2)).toEqual([null, 1.5, null, null, 5, 7, 5]);
        expect(ta.highest(series, 2)).toEqual([null, 2, null, null, 6, 8, 8]);
        expect(ta.lowest(series, 2)).toEqual([null, 1, null, null, 4, 6, 2]);
        expect(ta.wma(series, 2)).toEqual([null, 5 / 3, null, null, 16 / 3, 22 / 3, 4]);
        expect(ta.stdev(series, 2)).toEqual([null, 0.5, null, null, 1, 1, 3]);

        const src = `strategy('H'); const x = input('x', 1); target(close.map(() => 1)); plot(close); box(0, 1, 2, 1); label(0, 1, 'a');`;
        const prepared = prepareBars(bars([1, 2, 3]));
        const out = runPreparedScript(compileScript(src), prepared, { x: 2 }, { headless: true });
        expect(out.target?.signal).toEqual([1, 1, 1]);
        expect(out.plots).toEqual([]);
        expect(out.boxes).toEqual([]);
        expect(out.labels).toEqual([]);
    });
});
