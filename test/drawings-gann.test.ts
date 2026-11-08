import { describe, it, expect } from 'vitest';
import { createDrawing, deserializeDrawing, type Projector, type GannFan, type GannBox } from '../src/core/drawings';

const HR = 3600000;

/** Linear projector: x = time/hour, y = 100 − price, single pane 'price'. */
function fakeProjector(): Projector {
    return {
        xOf: (t) => t / HR,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x * HR, price: 100 - y }),
        paneIdAtY: () => 'price',
        width: 200,
        height: 100,
    };
}

describe('drawings/gann fan', () => {
    const proj = fakeProjector();

    it('draws a ray per enabled Gann ratio, labelled 1/8 … 8/1', () => {
        const d = createDrawing('gannfan', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: 10 * HR, price: 60 }] })! as GannFan;
        expect(d.anchorSchema().min).toBe(2);
        const lines = d.entryLines(proj)!;
        expect(lines.length).toBe(9); // all 9 default ratios enabled
        expect(lines.map((l) => l.numberText)).toEqual(['1/8', '1/4', '1/3', '1/2', '1/1', '2/1', '3/1', '4/1', '8/1']);
        expect(d.editableLevels()!.length).toBe(9);
    });

    it('a disabled level drops its ray', () => {
        const d = createDrawing('gannfan', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: 10 * HR, price: 60 }] })! as GannFan;
        d.levels[0]!.enabled = false;
        expect(d.entryLines(proj)!.length).toBe(8);
    });

    it('round-trips its levels through serialize', () => {
        const d = createDrawing('gannfan', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: 10 * HR, price: 60 }] })! as GannFan;
        d.levels[4]!.color = '#123456';
        const a = d.serialize();
        const round = deserializeDrawing(a)!;
        expect(round.serialize()).toEqual(a);
        expect((round as GannFan).levels[4]!.color).toBe('#123456');
        expect(a.type).toBe('gannfan');
    });
});

describe('drawings/gann box', () => {
    const proj = fakeProjector();

    it('matches the observed default price/time levels, labels both edges, and is grabbable inside', () => {
        const d = createDrawing('gannbox', { paneId: 'price', anchors: [{ time: 0, price: 40 }, { time: 10 * HR, price: 60 }] })! as GannBox;
        const lines = d.entryLines(proj)!;
        expect(d.levels.map(({ ratio, enabled, timeEnabled }) => [ratio, enabled, timeEnabled])).toEqual([
            [0, true, true], [0.25, true, false], [0.382, false, false], [0.5, true, false], [0.618, false, false], [0.75, true, false], [1, true, true],
        ]);
        expect(lines).toHaveLength(7); // 5 price levels + 2 time levels; angles are off by default
        expect(lines.filter((l) => l.x1 !== l.x2)).toHaveLength(5);
        expect(lines.filter((l) => l.y1 !== l.y2)).toHaveLength(2);
        expect(lines.find((l) => l.y1 === l.y2)).toMatchObject({ numberText: '0', secondaryNumberText: '0', numberAlign: 'right', secondaryNumberAlign: 'left' });
        expect(lines.find((l) => l.x1 === l.x2)).toMatchObject({ numberText: '0', secondaryNumberText: '0', numberAlign: 'center', secondaryNumberAlign: 'center' });
        expect(d.handlePoints(proj)).toEqual([[0, 60], [10, 40], [10, 60], [0, 40]]);
        expect(d.hitHandle(10, 60, proj, 0)).toBe(2);
        expect(d.style.lineWidth).toBe(2);
        expect(d.placementMode()).toBe('click'); // click-move-click, like the plain Rectangle
        expect(d.hitTest(5, 50, proj, 4)).toBe(true); // inside the box (x 0..10, y 40..60)
        expect(d.hitTest(5, 90, proj, 4)).toBe(false);
        expect(d.priceRange()).toEqual({ min: 40, max: 60 });
    });

    it('moves the axes associated with the selected corner handle', () => {
        const d = createDrawing('gannbox', { paneId: 'price', anchors: [{ time: 0, price: 40 }, { time: 10 * HR, price: 60 }] })! as GannBox;
        d.dragHandle(2, { time: 6 * HR, price: 45 });
        expect(d.anchors).toEqual([{ time: 0, price: 45 }, { time: 6 * HR, price: 60 }]);
    });

    it('enables time subdivisions and angles independently and persists them', () => {
        const d = createDrawing('gannbox', { paneId: 'price', anchors: [{ time: 0, price: 40 }, { time: 10 * HR, price: 60 }] })! as GannBox;
        d.levels[1]!.timeEnabled = true;
        d.showAngles = true;
        d.showRightLabels = false;
        const lines = d.entryLines(proj)!;
        expect(lines).toHaveLength(10); // one added time level + two angles
        expect(lines[0]!.secondaryNumberText).toBeUndefined();
        const round = deserializeDrawing(d.serialize())! as GannBox;
        expect(round.levels[1]!.timeEnabled).toBe(true);
        expect(round.showAngles).toBe(true);
        expect(round.showRightLabels).toBe(false);
    });

    it('round-trips through serialize', () => {
        const d = createDrawing('gannbox', { paneId: 'price', anchors: [{ time: 0, price: 40 }, { time: 10 * HR, price: 60 }] })! as GannBox;
        const a = d.serialize();
        expect(deserializeDrawing(a)!.serialize()).toEqual(a);
        expect(a.type).toBe('gannbox');
    });
});
