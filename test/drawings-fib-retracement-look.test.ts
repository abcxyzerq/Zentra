// A Fibonacci retracement's text sits just outside its levels and is grabbable, and a dashed
// trend line joins its anchors on new drawings but not on ones saved before it existed.
import { describe, expect, it } from 'vitest';
import { createDrawing, FibRetracement, type Projector } from '../src/core/drawings';

const proj: Projector = {
    xOf: (t) => t,
    yOf: (price) => 300 - price,
    pxToPoint: (x, y) => ({ time: x, price: 300 - y }),
    paneIdAtY: () => 'price',
    width: 400,
    height: 300,
};

function fib(props?: Record<string, unknown>): FibRetracement {
    return createDrawing('fibretracement', { id: 'f', paneId: 'price', anchors: [{ time: 100, price: 100 }, { time: 200, price: 200 }], props }) as FibRetracement;
}

describe('fib retracement look', () => {
    it('sets its text outside the levels, centred on each, and inside when they run to the edge', () => {
        const left = fib().entryLines(proj)![0]!;
        expect([left.numberX, left.numberY, left.numberAlign]).toEqual([94, left.y1, 'right']);
        const right = fib({ labelSide: 'right' }).entryLines(proj)![0]!;
        expect([right.numberX, right.numberAlign]).toEqual([206, 'left']);
        const extended = fib();
        extended.style = { ...extended.style, extendLeft: true };
        const inside = extended.entryLines(proj)![0]!;
        expect([inside.numberX, inside.numberY, inside.numberAlign]).toEqual([4, inside.y1 - 7, 'left']);
    });

    it('grabs a level by its line or its text, but not the empty space beside the text', () => {
        const d = fib();
        const zero = d.entryLines(proj)![0]!;
        expect(d.hitTest(150, zero.y1 + 3, proj, 3)).toBe(true);
        expect(d.hitTest(80, zero.y1, proj, 3)).toBe(true);
        expect(d.hitTest(20, zero.y1, proj, 3)).toBe(false);
        expect(d.hitTest(150, zero.y1 + 8, proj, 3)).toBe(false);
    });

    it('draws the trend line on a new retracement and keeps older ones without it', () => {
        expect(fib().trendLine).toBe(true);
        expect(fib({ levels: fib().levels }).trendLine).toBe(false);
        const off = fib();
        off.trendLine = false;
        expect((createDrawing('fibretracement', off.serialize()) as FibRetracement).trendLine).toBe(false);
        expect((createDrawing('fibretracement', fib().serialize()) as FibRetracement).trendLine).toBe(true);
        expect(fib().schema().fields.some((f) => f.path === 'trendLine')).toBe(true);
    });
});
