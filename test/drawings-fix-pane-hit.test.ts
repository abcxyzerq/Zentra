import { describe, it, expect } from 'vitest';
import { createDrawing, type Drawing, type Projector } from '../src/core/drawings';
import { topDrawingAt } from '../src/renderers/native/drawings/DrawingHitTester';
import { DrawingInteraction } from '../src/renderers/native/drawings/DrawingInteraction';
import { createProjector } from '../src/renderers/native/drawings/Projector';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';

/** A price pane over a study pane; price 80 sits below the price window, at y = 360 (inside the study pane). */
function twoPanes(): Projector {
    const coords = new CoordinateSystem();
    coords.setSize(800, 400, 1);
    coords.setBars(Array.from({ length: 100 }, (_, i) => i * 60_000));
    coords.setViewport({ barSpacing: 8, rightOffset: 0 });
    const panes: Record<string, { scale: { min: number; max: number }; bounds: { top: number; height: number } }> = {
        price: { scale: { min: 100, max: 200 }, bounds: { top: 0, height: 300 } },
        rsi: { scale: { min: 0, max: 100 }, bounds: { top: 300, height: 100 } },
    };
    return createProjector(coords, (id) => panes[id] ?? null, (y) => (y < 300 ? 'price' : 'rsi'));
}

const hline = (price: number): Drawing => createDrawing('hline', { id: 'h', paneId: 'price', anchors: [{ time: 0, price }] })!;

describe('drawing hit-testing stays inside the drawing’s own pane', () => {
    it('a line priced out of its pane is not hit where it would land on another pane', () => {
        const proj = twoPanes();
        expect(proj.yOf(80, 'price')).toBe(360);
        expect(topDrawingAt([hline(80)], 400, 360, proj)).toBeNull();
        expect(topDrawingAt([hline(150)], 400, proj.yOf(150, 'price')!, proj)?.id).toBe('h');
    });

    it('a selected drawing’s handle outside its pane is not grabbable', () => {
        const proj = twoPanes();
        const h = hline(80);
        const [hx, hy] = h.handlePoints(proj)[0]!;
        expect(hy).toBe(360);
        const pressed: string[] = [];
        const ia = new DrawingInteraction({
            projector: () => proj,
            activeTool: () => null,
            drawings: () => [h],
            hoveredId: () => null,
            selectedIds: () => new Set(['h']),
            emit: () => {},
            changed: () => {},
            openSettings: (id) => pressed.push(id),
            snap: (p) => p,
            toolDefaults: () => undefined,
        });
        expect(ia.claim(hx, hy)).toBe(false);
        ia.down(hx, hy);
        ia.up(hx, hy);
        expect(pressed).toEqual([]);
    });
});
