import { describe, it, expect } from 'vitest';
import { createDrawing, type Drawing, type MeasureBox, type Projector } from '../src/core/drawings';
import { DrawingPainter } from '../src/renderers/native/drawings/DrawingPainter';
import { MeasureOverlay } from '../src/renderers/native/drawings/MeasureOverlay';
import type { VelaTheme } from '../src/core/options';

/** A forex-like pane: y = (1.09 − price) · 10000, so one pip is one pixel. */
function fxProjector(tickSize?: number): Projector {
    return {
        xOf: (t) => t,
        yOf: (p) => (1.09 - p) * 10000,
        pxToPoint: (x, y) => ({ time: x, price: 1.09 - y / 10000 }),
        paneIdAtY: () => 'price',
        width: 500,
        height: 400,
        tickSize,
    };
}

function textCtx(): { ctx: CanvasRenderingContext2D; texts: string[] } {
    const texts: string[] = [];
    const noop = (): void => {};
    const ctx = new Proxy({ measureText: () => ({ width: 0 }), fillText: (s: string) => texts.push(s) } as Record<string, unknown>, {
        get: (t, k) => (k in t ? t[k as string] : noop),
        set: (t, k, v) => ((t[k as string] = v), true),
    });
    return { ctx: ctx as unknown as CanvasRenderingContext2D, texts };
}

const theme = { textColor: '#fff', fontFamily: 'sans-serif' } as unknown as VelaTheme;
const numberTexts = (d: Drawing, proj: Projector): string[] =>
    ((d as unknown as { entryLines(p: Projector): Array<{ numberText: string }> | null }).entryLines(proj) ?? []).map((l) => l.numberText);

describe('drawing price labels use the symbol’s tick size', () => {
    it('fib retracement levels read in the tick’s decimals', () => {
        const d = createDrawing('fibretracement', { id: 'f', paneId: 'price', anchors: [{ time: 0, price: 1.08 }, { time: 100, price: 1.085 }] })!;
        d.applyProps({ showPrices: true, showRatios: true });
        const texts = numberTexts(d, fxProjector(0.00001));
        expect(texts).toContain('0.5 (1.08250)');
        expect(new Set(texts).size).toBe(texts.length);
        expect(numberTexts(d, fxProjector())).toContain('0.5 (1.08)'); // no tick size: two decimals, as before
    });

    it('trend-based fib extension levels read in the tick’s decimals', () => {
        const d = createDrawing('fibextensiontrend', { id: 'e', paneId: 'price', anchors: [{ time: 0, price: 1.08 }, { time: 50, price: 1.085 }, { time: 100, price: 1.082 }] })!;
        expect(numberTexts(d, fxProjector(0.00001))).toContain('0.5 (1.08450)');
        expect(numberTexts(d, fxProjector())).toContain('0.5 (1.08)');
    });

    it('the date & price range reads its change in the tick’s decimals', () => {
        const d = createDrawing('datepricerange', { id: 'm', paneId: 'price', anchors: [{ time: 0, price: 1.08 }, { time: 100, price: 1.0812 }] })! as MeasureBox;
        expect(d.measureLabel(fxProjector(0.00001))[0]).toMatch(/^\+0\.00120 /);
        expect(d.measureLabel(fxProjector())[0]).toMatch(/^\+0\.00 /);
    });

    it('the info line reads its change in the tick’s decimals', () => {
        const d = createDrawing('infoline', { id: 'i', paneId: 'price', anchors: [{ time: 0, price: 1.08 }, { time: 100, price: 1.0812 }] })!;
        const { ctx, texts } = textCtx();
        new DrawingPainter().paintAll(ctx, [d], fxProjector(0.00001), theme);
        expect(texts.some((t) => t.startsWith('+0.00120 '))).toBe(true);
    });

    it('the Shift ruler reads its change in the tick’s decimals', () => {
        const m = new MeasureOverlay();
        m.down(100, 100);
        m.move(200, 88); // 12 px up = 12 pips
        m.down(200, 88);
        const { ctx, texts } = textCtx();
        m.paint(ctx, fxProjector(0.00001), theme);
        expect(texts.some((t) => t.startsWith('+0.00120 '))).toBe(true);
    });
});
