import { describe, it, expect } from 'vitest';
import { DrawingInteraction } from '../src/renderers/native/drawings/DrawingInteraction';
import { Box, createDrawing, type Drawing, type DrawingIntent, type DrawingPoint, type Projector } from '../src/core/drawings';

/** Linear projector: x = time, y = 100 − price, single pane 'price'. */
function fakeProjector(): Projector {
    return {
        xOf: (t) => t,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
        paneIdAtY: () => 'price',
        width: 200,
        height: 100,
    };
}

/** A box from (10, 10) to (50, 50): its anchor corners sit at px (10, 90) and (50, 50). */
function box(): Drawing {
    return createDrawing('box', { id: 'dw-1', paneId: 'price', anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }] })!;
}

/** Press at `from`, drag to `to`, release; returns the box's anchors from the committed edit. */
function drag(d: Drawing, from: [number, number], to: [number, number]): DrawingPoint[] | undefined {
    const intents: DrawingIntent[] = [];
    const it = new DrawingInteraction({
        projector: fakeProjector,
        activeTool: () => null,
        drawings: () => [d],
        hoveredId: () => d.id,
        selectedIds: () => new Set([d.id]),
        emit: (i) => intents.push(i),
        changed: () => {},
        openSettings: () => {},
        snap: (pt) => pt,
        toolDefaults: () => undefined,
    });
    it.down(from[0], from[1]);
    it.move(to[0], to[1]);
    it.up(to[0], to[1]);
    const edit = intents.find((i) => i.kind === 'edit');
    return edit?.kind === 'edit' ? edit.doc.anchors : undefined;
}

describe('rectangle handles', () => {
    it('a rectangle shows eight handles: four corners and the middle of each side', () => {
        const pts = box().handlePoints(fakeProjector());
        expect(pts).toHaveLength(8);
        expect(pts).toEqual(
            expect.arrayContaining([
                [10, 90],
                [50, 50],
                [50, 90],
                [10, 50],
                [30, 90],
                [50, 70],
                [30, 50],
                [10, 70],
            ]),
        );
    });

    it('dragging the middle of the top side moves only the top', () => {
        expect(drag(box(), [30, 50], [42, 35])).toEqual([
            { time: 10, price: 10 },
            { time: 50, price: 65 },
        ]);
    });

    it('dragging the middle of the left side moves only the left side', () => {
        expect(drag(box(), [10, 70], [0, 62])).toEqual([
            { time: 0, price: 10 },
            { time: 50, price: 50 },
        ]);
    });

    it('dragging one of the two added corners resizes both of its sides', () => {
        // (50, 90) is the corner that takes its x from the far anchor and its y from the near one.
        expect(drag(box(), [50, 90], [65, 95])).toEqual([
            { time: 10, price: 5 },
            { time: 65, price: 50 },
        ]);
    });

    it('dragging an original corner still moves that corner freely', () => {
        expect(drag(box(), [10, 90], [4, 96])).toEqual([
            { time: 4, price: 4 },
            { time: 50, price: 50 },
        ]);
    });
});

describe('drawing hover cursors', () => {
    function interaction(d: Drawing, proj: () => Projector = fakeProjector, selected = false): DrawingInteraction {
        return new DrawingInteraction({
            projector: proj,
            activeTool: () => null,
            drawings: () => [d],
            hoveredId: () => d.id,
            selectedIds: () => new Set(selected ? [d.id] : []),
            emit: () => {},
            changed: () => {},
            openSettings: () => {},
            snap: (pt) => pt,
            toolDefaults: () => undefined,
        });
    }

    it('a rectangle shows a resize arrow on each handle and a move cursor on its border only', () => {
        const d = box();
        d.style = { ...d.style, fillColor: '#2962ff33' };
        const ia = interaction(d);
        // Screen y grows downward: (10, 90) is the bottom-left corner, (50, 50) the top-right.
        expect(ia.cursorAt(10, 90)).toBe('nesw-resize');
        expect(ia.cursorAt(50, 50)).toBe('nesw-resize');
        expect(ia.cursorAt(10, 50)).toBe('nwse-resize');
        expect(ia.cursorAt(50, 90)).toBe('nwse-resize');
        expect(ia.cursorAt(30, 50)).toBe('ns-resize');
        expect(ia.cursorAt(30, 90)).toBe('ns-resize');
        expect(ia.cursorAt(10, 70)).toBe('ew-resize');
        expect(ia.cursorAt(50, 70)).toBe('ew-resize');
        expect(ia.cursorAt(20, 50)).toBe('pointer'); // on the top side, between two handles
        expect(ia.cursorAt(25, 65)).toBeNull(); // inside a filled box that is not selected
        expect(interaction(d, fakeProjector, true).cursorAt(25, 65)).toBe('pointer'); // selected: the fill grabs
        expect(ia.cursorAt(150, 20)).toBeNull();
    });

    it('grabs an outline within 3 px and a handle within 8 px of its center', () => {
        // Corners at px (10, 90) and (90, 10); the right side runs down x = 90, its handle at (90, 50).
        const d = createDrawing('box', { id: 'dw-5', paneId: 'price', anchors: [{ time: 10, price: 10 }, { time: 90, price: 90 }] })!;
        d.style = { ...d.style, fillColor: '#2962ff00' };
        const ia = interaction(d);
        expect(ia.cursorAt(93, 30)).toBe('pointer');
        expect(ia.cursorAt(94, 30)).toBeNull();
        expect(ia.cursorAt(87, 30)).toBe('pointer');
        expect(ia.cursorAt(86, 30)).toBeNull();
        expect(ia.cursorAt(98, 50)).toBe('ew-resize');
        expect(ia.cursorAt(99, 50)).toBeNull();
        expect(ia.cursorAt(90, 58)).toBe('ew-resize');
        expect(ia.cursorAt(90, 59)).toBe('pointer'); // past the handle, still on the side
    });

    it('a trend line keeps the plain arrow on its ends and the hand on its body', () => {
        const d = createDrawing('trendline', { id: 'dw-3', paneId: 'price', anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }] })!;
        const ia = interaction(d);
        expect(ia.cursorAt(10, 90)).toBe('default');
        expect(ia.cursorAt(50, 50)).toBe('default');
        expect(ia.cursorAt(30, 70)).toBe('pointer');
    });

    it('an unfilled box grabs only near its border', () => {
        const d = createDrawing('box', { id: 'dw-4', paneId: 'price', anchors: [{ time: 10, price: 50 }, { time: 50, price: 10 }] })!;
        d.style = { ...d.style, fillColor: '#2962ff00' };
        const ia = interaction(d);
        expect(ia.cursorAt(25, 65)).toBeNull();
        expect(ia.cursorAt(20, 50)).toBe('pointer');
    });

    it('a locked drawing keeps the plain pointer', () => {
        const d = box();
        d.locked = true;
        expect(interaction(d).cursorAt(10, 90)).toBe('pointer');
    });

    it('a horizontal line resizes vertically', () => {
        const d = createDrawing('hline', { id: 'dw-2', paneId: 'price', anchors: [{ time: 30, price: 40 }] })!;
        const [hx, hy] = d.handlePoints(fakeProjector())[0]!;
        expect(interaction(d).cursorAt(hx, hy)).toBe('ns-resize');
    });

    it('a dragged handle lands on the bar slot the crosshair snaps to', () => {
        // Bars every 10 px: the crosshair line stands at x = 40 for any pointer from 35 to 45.
        const proj = (): Projector => ({ ...fakeProjector(), barX: (x) => Math.round(x / 10) * 10 });
        const d = box();
        const intents: DrawingIntent[] = [];
        const ia = new DrawingInteraction({
            projector: proj, activeTool: () => null, drawings: () => [d], hoveredId: () => d.id, selectedIds: () => new Set([d.id]),
            emit: (i) => intents.push(i), changed: () => {}, openSettings: () => {}, snap: (pt) => pt, toolDefaults: () => undefined,
        });
        ia.down(50, 70);
        ia.move(43, 70);
        ia.up(43, 70);
        const edit = intents.find((i) => i.kind === 'edit');
        expect(edit?.kind === 'edit' ? edit.doc.anchors[1]!.time : null).toBe(40);
    });
});

describe('rectangle settings', () => {
    it('defaults to a visible middle line and round-trips extensions through props', () => {
        const fresh = createDrawing('box', { paneId: 'price' }) as Box;
        expect(fresh.midline).toBe(true);
        expect(fresh.style.lineWidth).toBe(2);
        expect(fresh.style.extendLeft).toBeFalsy();
        expect(fresh.style.extendRight).toBeFalsy();

        const saved = createDrawing('box', {
            paneId: 'price',
            anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }],
            props: { midline: false },
        })!;
        saved.style = { ...saved.style, extendLeft: true, extendRight: true };
        const restored = createDrawing('box', saved.serialize()) as Box;
        expect([restored.midline, restored.style.extendLeft, restored.style.extendRight]).toEqual([false, true, true]);
    });

    it('extends the visible bounds without moving the anchor handles', () => {
        const d = createDrawing('box', {
            paneId: 'price',
            anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }],
        }) as Box;
        d.style = { ...d.style, extendLeft: true, extendRight: false };
        expect(d.bounds(fakeProjector())).toEqual({ x: 0, y: 50, w: 50, h: 40 });
        expect(d.handlePoints(fakeProjector())[0]).toEqual([10, 90]);
        expect(d.timeExtent()).toBeNull();
        expect(d.hitTest(5, 50, fakeProjector(), 2)).toBe(true); // the top side, run on to the left edge
    });
});
