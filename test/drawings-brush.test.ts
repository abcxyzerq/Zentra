// A brush stroke's ends keep the plain cursor, and its optional arrowheads aim along the stroke
// from a sample far enough back that pixel-close neighbours cannot swing them.
import { describe, expect, it } from 'vitest';
import { createDrawing, Freehand, type Projector } from '../src/core/drawings';

const proj: Projector = {
    xOf: (t) => t,
    yOf: (price) => 100 - price,
    pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
    paneIdAtY: () => 'price',
    width: 200,
    height: 100,
};

function stroke(anchors: Array<[number, number]>): Freehand {
    return createDrawing('freehand', { id: 'b', paneId: 'price', anchors: anchors.map(([time, price]) => ({ time, price })) }) as Freehand;
}

describe('brush', () => {
    it('keeps the plain cursor on its end handles', () => {
        expect(stroke([[0, 0], [20, 0]]).handleCursor()).toBe('default');
    });

    it('aims each arrowhead from a sample at least eight pixels back', () => {
        // The last sample sits one pixel past its neighbour, off the stroke's course.
        const d = stroke([[0, 50], [10, 50], [20, 50], [21, 49]]);
        expect(d.arrowAim('end', proj)).toEqual([[10, 50], [21, 51]]);
        expect(d.arrowAim('start', proj)).toEqual([[10, 50], [0, 50]]);
        expect(stroke([[0, 50], [3, 50]]).arrowAim('end', proj)).toEqual([[0, 50], [3, 50]]);
    });

    it('offers both heads in its settings, off on a new stroke', () => {
        const d = stroke([[0, 0], [20, 0]]);
        const paths = d.schema().fields.map((f) => f.path);
        expect(paths).toEqual(expect.arrayContaining(['style.arrowLeft', 'style.arrowRight']));
        expect(Boolean(d.style.arrowLeft) || Boolean(d.style.arrowRight)).toBe(false);
    });
});
