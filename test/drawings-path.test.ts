import { describe, it, expect } from 'vitest';
import { createDrawing, deserializeDrawing, Path, type Projector } from '../src/core/drawings';

function fakeProjector(): Projector {
    return {
        xOf: (time) => time,
        yOf: (price, paneId) => paneId === 'price' ? 100 - price : null,
        pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
        paneIdAtY: () => 'price',
        width: 200,
        height: 100,
    };
}

describe('drawings/Path', () => {
    const projector = fakeProjector();
    const make = (): Path => createDrawing('path', {
        paneId: 'price',
        anchors: [
            { time: 10, price: 10 },
            { time: 30, price: 30 },
            { time: 60, price: 20 },
        ],
    }) as Path;

    it('connects every time/price vertex and exposes each vertex as a handle', () => {
        const path = make();
        expect(path.geometry(projector)).toEqual({
            segments: [[10, 90, 30, 70], [30, 70, 60, 80]],
            fill: null,
        });
        expect(path.handlePoints(projector)).toEqual([[10, 90], [30, 70], [60, 80]]);
        expect(path.hitTest(20, 80, projector, 2)).toBe(true);
        expect(path.hitTest(20, 60, projector, 2)).toBe(false);
        expect(path.priceRange()).toEqual({ min: 10, max: 30 });
    });

    it('has a variable-click schema and editable start/end arrow settings', () => {
        const path = make();
        expect([path.anchorSchema().min, path.anchorSchema().max]).toEqual([2, 512]);
        expect(path.style).toMatchObject({ arrowLeft: false, arrowRight: true });
        expect(path.schema().fields.map((field) => field.path)).toEqual(expect.arrayContaining([
            'style.arrowLeft', 'style.arrowRight',
        ]));
        path.applySettings({ 'style.arrowLeft': true, 'style.arrowRight': false });
        const restored = deserializeDrawing(path.serialize())!;
        expect(restored.style).toMatchObject({ arrowLeft: true, arrowRight: false });
    });
});
