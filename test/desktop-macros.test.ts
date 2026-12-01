// Macros: each window spans its full clock time, in New York time, and goes to the layer that paints
// it a set distance over its high and under its low; the live window follows the forming bar.
import { describe, it, expect } from 'vitest';
import type { NativeIndicatorContext, OHLCV } from '../src/plugin';
import { MacrosIndicator, macroSettings, freshState, stepMacros, type MacroLayerData } from '../desktop/indicators/macros';

const MIN = 60_000;
/** A Wednesday in January: New York is UTC-5. */
const ny = (h: number, m: number) => Date.UTC(2026, 0, 14, h + 5, m);
const bar = (time: number, high = 100, low = 90): OHLCV => ({ time, open: low, high, low, close: high, volume: 1 });

function run(bars: OHLCV[], inputs: Record<string, unknown> = {}, tf = '5') {
    const pushed: Array<MacroLayerData | null> = [];
    let emitted = 0;
    const ctx = {
        timeframe: tf,
        symbol: 'NAS100',
        live: false,
        bars: () => bars,
        emit: () => emitted++,
        pushData: (d: MacroLayerData | null) => pushed.push(d),
    } as unknown as NativeIndicatorContext;
    const ind = new MacrosIndicator();
    ind.start(ctx, inputs as never);
    return { ind, pushed, emitted, last: () => pushed[pushed.length - 1] };
}

describe('macros', () => {
    it('hands the layer each window across its full time, its high and low, and the gap', () => {
        const bars: OHLCV[] = [];
        for (let t = ny(9, 30); t <= ny(11, 0); t += 5 * MIN) bars.push(bar(t));
        bars[5] = bar(ny(9, 55), 120, 95); // in the 09:50 window
        bars[7] = bar(ny(10, 5), 105, 80); // in it
        bars[9] = bar(ny(10, 15), 200, 10); // after it
        bars[16] = bar(ny(10, 50), 130, 70); // the forming bar opens 10:50
        const { last, emitted } = run(bars, { gap: 30, label_text: 'Macro', lead_bars: 0 });
        expect(emitted).toBe(1);
        expect(last()).toMatchObject({ gap: 30, label: 'Macro', style: 'solid', width: 1 });
        // Newest first: 10:50 opens with the forming bar, 09:50 from history.
        expect(last()!.windows).toEqual([
            [ny(10, 50), ny(11, 10), 130, 70],
            [ny(9, 50), ny(10, 10), 120, 80],
        ]);
    });

    it('spans the whole window when the first bar opens inside it', () => {
        const s = macroSettings({}, '5');
        const st = freshState(s);
        // 02:33-03:00: the 02:35 bar is the first one in it.
        stepMacros(st, bar(ny(2, 30)), s);
        stepMacros(st, bar(ny(2, 35)), s);
        expect(st.windows[0]).toEqual({ start: ny(2, 33), end: ny(3, 0), high: 100, low: 90 });
    });

    it('stays off above the timeframe limit and for a window turned off', () => {
        const bars = [bar(ny(9, 50)), bar(ny(9, 55))];
        expect(run(bars, {}, '60').last()!.windows).toEqual([]);
        expect(run(bars, { use_m4: false }).last()!.windows).toEqual([]);
    });

    it('shows the next window the set number of bars before it opens, around the forming bar', () => {
        const bars = [bar(ny(9, 20)), bar(ny(9, 45), 110, 95)];
        // 09:50 is one 5-minute bar away.
        expect(run(bars, { lead_bars: 1 }).last()!.windows).toEqual([[ny(9, 50), ny(10, 10), 110, 95]]);
        expect(run([bar(ny(9, 20)), bar(ny(9, 40))], { lead_bars: 1 }).last()!.windows).toEqual([]);
        expect(run(bars, { lead_bars: 0 }).last()!.windows).toEqual([]);
    });

    it('clears the layer when hidden or removed', () => {
        const { ind, last } = run([bar(ny(9, 50)), bar(ny(9, 55))]);
        ind.suspend();
        expect(last()).toBeNull();
        ind.resume();
        expect(last()!.windows.length).toBe(1);
        ind.stop();
        expect(last()).toBeNull();
    });
});
