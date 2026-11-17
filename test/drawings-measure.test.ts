import { describe, it, expect } from 'vitest';
import { createDrawing, deserializeDrawing, MeasureBox, POSITION_HANDLE, PositionTool, formatDuration, type Projector } from '../src/core/drawings';

const HR = 3600000;

/** Linear projector: x = time/hour, y = 100 − price, with a 1-bar-per-hour bar count. */
function fakeProjector(): Projector {
    return {
        xOf: (t) => t / HR,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x * HR, price: 100 - y }),
        paneIdAtY: () => 'price',
        barsBetween: (t1, t2) => Math.abs(t2 - t1) / HR,
        width: 200,
        height: 100,
    };
}

describe('drawings/measurement range', () => {
    const proj = fakeProjector();

    it('shows both the price and date deltas by default; red when down; box hit-test', () => {
        const d = createDrawing('datepricerange', { paneId: 'price', anchors: [{ time: 0, price: 60 }, { time: 3 * HR, price: 54 }] })! as MeasureBox;
        const lines = d.measureLabel(proj);
        expect(lines[0]).toBe('-6.00 (-10.00%)');
        expect(lines[1]).toBe('3 bars, 3h');
        expect(d.isUp()).toBe(false);
        expect(d.priceRange()).toEqual({ min: 54, max: 60 });
        expect(d.hitTest(1.5, 43, proj, 4)).toBe(true); // inside the box (x 0..3, y 40..46)
        expect(d.hitTest(1.5, 80, proj, 4)).toBe(false);
    });

    it('the showPrice / showDate toggles drop either line', () => {
        const d = createDrawing('datepricerange', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: 5 * HR, price: 60 }] })! as MeasureBox;
        expect(d.measureLabel(proj)).toEqual(['+10.00 (+20.00%)', '5 bars, 5h']); // both on
        d.showDate = false;
        expect(d.measureLabel(proj)).toEqual(['+10.00 (+20.00%)']); // price only
        d.showDate = true;
        d.showPrice = false;
        expect(d.measureLabel(proj)).toEqual(['5 bars, 5h']); // date only
        d.showDate = false;
        expect(d.measureLabel(proj)).toEqual([]); // both off
    });

    it('round-trips the toggles + label text styling through serialize', () => {
        const d = createDrawing('datepricerange', { paneId: 'price', anchors: [{ time: 0, price: 1 }, { time: 1, price: 2 }] })! as MeasureBox;
        d.showPrice = false;
        d.applySettings({ 'text.color': '#ff0000', 'text.size': 'large' });
        const a = d.serialize();
        const round = deserializeDrawing(a)!;
        expect(round.serialize()).toEqual(a);
        expect((round as MeasureBox).showPrice).toBe(false);
        expect(round.text?.color).toBe('#ff0000');
        expect(a.type).toBe('datepricerange');
    });
});

describe('drawings/position tools', () => {
    const proj = { ...fakeProjector(), tickSize: 0.5 };
    // Long: entry 50, stop 40 (risk 10), target 70 (reward 20) → R:R 2.0. Short mirrors it.
    const long = (extra: Record<string, unknown> = {}) =>
        createDrawing('position', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: 5 * HR, price: 40 }, { time: 5 * HR, price: 70 }], props: { tick: 0.5, ...extra } })! as PositionTool;
    const short = () =>
        createDrawing('shortposition', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: 5 * HR, price: 60 }, { time: 5 * HR, price: 30 }], props: { tick: 0.5 } })! as PositionTool;

    it('Long and Short are two tools, each fixed to its side', () => {
        expect(long().type).toBe('position');
        expect(long().side).toBe('long');
        expect(short().type).toBe('shortposition');
        expect(short().side).toBe('short');
        expect(long().anchorSchema().max).toBe(1); // one click places it
    });

    it('offsets are unsigned distances and R:R is target ÷ stop', () => {
        const d = long();
        expect(d.targetOffset()).toBe(20);
        expect(d.stopOffset()).toBe(10);
        expect(d.rr()).toBeCloseTo(2, 6);
        expect(short().targetOffset()).toBe(20);
        expect(short().rr()).toBeCloseTo(2, 6);
        const odd = createDrawing('position', { paneId: 'price', anchors: [{ time: 0, price: 100 }, { time: HR, price: 88.44 }, { time: HR, price: 123.94 }], props: { tick: 0.01 } })! as PositionTool;
        expect(odd.targetLabel()).toBe('23.94');
        expect(odd.stopLabel()).toBe('11.56');
        expect(odd.ratioLabel()).toBe('2.07');
    });

    it('the label unit switches between price, ticks and percent', () => {
        const d = long();
        expect(d.targetLabel()).toBe('20.0');
        d.applySettings({ offsetUnit: 'ticks' });
        expect(d.targetLabel()).toBe('40');
        d.applySettings({ offsetUnit: 'percent' });
        expect(d.targetLabel()).toBe('40.00%');
    });

    it("placing builds the default box on the tool's own side and adopts the symbol tick", () => {
        const l = createDrawing('position', { paneId: 'price', anchors: [{ time: 0, price: 50 }] })! as PositionTool;
        l.onPlaced(proj);
        expect(l.tick).toBe(0.5);
        expect(l.anchors[2]!.price).toBeGreaterThan(l.anchors[0]!.price); // profit above
        expect(l.anchors[1]!.price).toBeLessThan(l.anchors[0]!.price);
        const s = createDrawing('shortposition', { paneId: 'price', anchors: [{ time: 0, price: 50 }] })! as PositionTool;
        s.onPlaced(proj);
        expect(s.anchors[2]!.price).toBeLessThan(s.anchors[0]!.price); // profit below
        expect(s.anchors[1]!.price).toBeGreaterThan(s.anchors[0]!.price);
        expect(deserializeDrawing(s.serialize())?.type).toBe('shortposition');
    });

    it('dragging TP or SL never crosses the entry: it stops one tick away', () => {
        const d = long();
        d.dragHandle(POSITION_HANDLE.stop, { time: 0, price: 80 }); // SL dragged far above the entry
        expect(d.anchors[1]!.price).toBe(49.5);
        expect(d.anchors[2]!.price).toBe(70); // TP untouched, still above: no flip
        d.dragHandle(POSITION_HANDLE.target, { time: 0, price: 10 });
        expect(d.anchors[2]!.price).toBe(50.5);
        const s = short();
        s.dragHandle(POSITION_HANDLE.target, { time: 0, price: 90 });
        expect(s.anchors[2]!.price).toBe(49.5);
        s.dragHandle(POSITION_HANDLE.stop, { time: 0, price: 1 });
        expect(s.anchors[1]!.price).toBe(50.5);
    });

    it('TP and SL snap to the tick; the side handles never change time', () => {
        const d = long();
        d.dragHandle(POSITION_HANDLE.target, { time: 99 * HR, price: 70.37 });
        expect(d.anchors[2]).toEqual({ time: 5 * HR, price: 70.5 });
    });

    it('the move handle shifts the entry price alone and the whole position in time; the width handle keeps x2 right of x1', () => {
        const d = long();
        d.dragHandle(POSITION_HANDLE.move, { time: 2 * HR, price: 55 });
        expect(d.anchors.map((a) => a.price)).toEqual([55, 40, 70]);
        expect(d.anchors[0]!.time).toBe(2 * HR);
        expect(d.anchors[1]!.time).toBe(7 * HR);
        d.dragHandle(POSITION_HANDLE.width, { time: 9 * HR, price: 0 });
        expect(d.anchors[1]!.time).toBe(9 * HR);
        expect(d.anchors[2]!.time).toBe(9 * HR);
        d.dragHandle(POSITION_HANDLE.width, { time: HR, price: 0 }); // left of x1 (2h): refused
        expect(d.anchors[1]!.time).toBe(9 * HR);
    });

    it('a body drag translates the whole position by a tick-snapped step', () => {
        const d = long();
        const moved = d.translateBody(HR, 3.3, d.anchors.map((a) => ({ ...a })));
        expect(moved.map((a) => a.price)).toEqual([53.5, 43.5, 73.5]);
    });

    it('handles sit on the left edge (move, stop, target) and the right edge (width)', () => {
        expect(long().handlePoints(proj)).toEqual([[0, 50], [0, 60], [0, 30], [5, 50]]);
        expect(long().handleCursor(POSITION_HANDLE.stop)).toBe('ns-resize');
        expect(long().handleCursor(POSITION_HANDLE.move)).toBe('move');
        expect(long().handleCursor(POSITION_HANDLE.width)).toBe('ew-resize');
    });

    it('box hit-test and price range cover both zones', () => {
        const d = long();
        expect(d.priceRange()).toEqual({ min: 40, max: 70 });
        expect(d.hitTest(2, 45, proj, 2)).toBe(true);
        expect(d.hitTest(150, 45, proj, 2)).toBe(false);
    });

    it('settings paths edit the levels through the same clamp', () => {
        const d = long();
        d.applySettings({ targetPrice: 82 });
        expect(d.anchors[2]!.price).toBe(82);
        d.applySettings({ stopPrice: 60 }); // above the entry → pulled to one tick below
        expect(d.anchors[1]!.price).toBe(49.5);
        d.applySettings({ entryPrice: 55 }); // the stop and target keep their prices
        expect(d.anchors.map((a) => a.price)).toEqual([55, 49.5, 82]);
        d.applySettings({ entryPrice: 85 }); // past the target → the target is pushed one tick above
        expect(d.anchors.map((a) => a.price)).toEqual([85, 49.5, 85.5]);
    });

    it('a position saved with its zones on the wrong side is mirrored once on load', () => {
        const d = createDrawing('position', { paneId: 'price', anchors: [{ time: 0, price: 50 }, { time: HR, price: 60 }, { time: HR, price: 30 }] })! as PositionTool;
        expect(d.anchors[2]!.price).toBe(60);
        expect(d.anchors[1]!.price).toBe(30);
    });

    it('round-trips fills, label settings and text styling; legacy opaque fills gain their old wash once', () => {
        const d = long();
        d.applySettings({ profitColor: '#00ff0080', lossColor: '#ff000040', showText: false, offsetUnit: 'ticks', 'text.color': '#ffcc00', 'text.size': 'large' });
        const a = d.serialize();
        const round = deserializeDrawing(a)! as PositionTool;
        expect(round.serialize()).toEqual(a);
        expect([round.profitColor, round.lossColor, round.showText, round.offsetUnit]).toEqual(['#00ff0080', '#ff000040', false, 'ticks']);
        expect(round.text?.size).toBe('large');
        const old = createDrawing('position', { paneId: 'price', anchors: a.anchors, props: { profitColor: '#00ff00', lossColor: '#ff0000' } })! as PositionTool;
        expect([old.profitColor, old.lossColor]).toEqual(['#00ff0033', '#ff000033']);
    });

    it('the settings schema exposes levels, label options, both fills and text styling — no line fields', () => {
        const paths = long().schema().fields.map((f) => f.path);
        expect(paths).toEqual(expect.arrayContaining(['entryPrice', 'targetPrice', 'stopPrice', 'offsetUnit', 'showText', 'profitColor', 'lossColor', 'text.color', 'text.size']));
        expect(paths).not.toContain('style.lineColor');
        expect(paths).not.toContain('direction');
    });
});

describe('formatDuration', () => {
    it('formats spans compactly', () => {
        expect(formatDuration(2 * 86400000 + 4 * HR)).toBe('2d 4h');
        expect(formatDuration(3 * HR + 15 * 60000)).toBe('3h 15m');
        expect(formatDuration(45 * 60000)).toBe('45m');
    });
});
