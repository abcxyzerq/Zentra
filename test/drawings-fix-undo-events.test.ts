import { describe, it, expect } from 'vitest';
import { TypedEventBus } from '../src/core/events/EventBus';
import type { VelaEventMap } from '../src/core/events/types';
import { DrawingController } from '../src/core/drawings/DrawingController';
import type { IChartRenderer } from '../src/core/ports/IChartRenderer';

function setup() {
    const port = { setToolbar() {}, showToolbar() {}, syncDrawings() {}, setActiveTool() {}, setSelection() {}, onDrawingIntent: () => () => {} };
    const events = new TypedEventBus<VelaEventMap>();
    const seen: Array<[string, string]> = [];
    for (const ev of ['drawing:created', 'drawing:edited', 'drawing:removed'] as const) events.on(ev, ({ id }) => seen.push([ev, id]));
    const ctrl = new DrawingController({ capabilities: { userDrawings: true }, userDrawingsPort: port } as unknown as IChartRenderer, events, undefined);
    return { ctrl, seen };
}

describe('DrawingController undo/redo announce what they change', () => {
    it('undoing a delete re-creates the drawing; redoing it removes it again', () => {
        const { ctrl, seen } = setup();
        const d = ctrl.add('hline', { anchors: [{ time: 1, price: 10 }] })!;
        ctrl.add('hline', { anchors: [{ time: 1, price: 20 }] });
        ctrl.remove(d.id);
        seen.length = 0;
        ctrl.undo();
        expect(seen).toEqual([['drawing:created', d.id]]);
        seen.length = 0;
        ctrl.redo();
        expect(seen).toEqual([['drawing:removed', d.id]]);
    });

    it('undoing a create removes it; undoing an edit reports the edit', () => {
        const { ctrl, seen } = setup();
        const d = ctrl.add('hline', { anchors: [{ time: 1, price: 10 }] })!;
        ctrl.update(d.id, { anchors: [{ time: 1, price: 15 }] });
        seen.length = 0;
        ctrl.undo();
        expect(seen).toEqual([['drawing:edited', d.id]]);
        seen.length = 0;
        ctrl.undo();
        expect(seen).toEqual([['drawing:removed', d.id]]);
        seen.length = 0;
        ctrl.redo();
        expect(seen).toEqual([['drawing:created', d.id]]);
    });
});
