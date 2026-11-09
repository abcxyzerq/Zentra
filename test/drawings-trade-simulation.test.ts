import { describe, it, expect } from 'vitest';
import { simulateTrade, createDrawing, type PositionTool, type Projector } from '../src/core/drawings';
import { DrawingPainter } from '../src/renderers/native/drawings/DrawingPainter';
import type { VelaTheme } from '../src/core/options';

const bar = (time: number, low: number, high: number, close = (low + high) / 2) => ({ time, open: close, low, high, close });

describe('simulateTrade', () => {
    it('Long: fills on the first bar holding the entry (not always the first bar) and exits on the TP bar at TP', () => {
        const bars = [bar(0, 60, 70), bar(1, 48, 55), bar(2, 50, 60), bar(3, 55, 72)];
        expect(simulateTrade('long', 50, 70, 40, bars)).toEqual({ entryTime: 1, exitTime: 3, exitPrice: 70, reason: 'TP', win: true });
    });

    it('never checks TP / SL on the fill bar itself', () => {
        const bars = [bar(0, 40, 75, 60), bar(1, 55, 60)];
        // bar 0 holds the entry and also spans TP and SL, but the exit search starts at bar 1
        expect(simulateTrade('long', 50, 70, 40, bars)).toMatchObject({ entryTime: 0, exitTime: 1, reason: 'OPEN', exitPrice: 57.5 });
    });

    it('a bar that touches both levels counts as the stop loss', () => {
        const bars = [bar(0, 49, 51), bar(1, 39, 71)];
        expect(simulateTrade('long', 50, 70, 40, bars)).toEqual({ entryTime: 0, exitTime: 1, exitPrice: 40, reason: 'SL', win: false });
    });

    it('still open: the exit is the last close in the range', () => {
        const bars = [bar(0, 49, 51), bar(1, 50, 55, 54), bar(2, 52, 58, 56)];
        expect(simulateTrade('long', 50, 70, 40, bars)).toEqual({ entryTime: 0, exitTime: 2, exitPrice: 56, reason: 'OPEN', win: true });
        expect(simulateTrade('short', 50, 30, 60, bars)).toMatchObject({ reason: 'OPEN', exitPrice: 56, win: false });
    });

    it('Short mirrors the conditions: TP below the entry, SL above', () => {
        const bars = [bar(0, 49, 51), bar(1, 28, 52), bar(2, 40, 61)];
        expect(simulateTrade('short', 50, 30, 60, bars)).toEqual({ entryTime: 0, exitTime: 1, exitPrice: 30, reason: 'TP', win: true });
        expect(simulateTrade('short', 50, 30, 60, [bar(0, 49, 51), bar(1, 55, 61)])).toMatchObject({ reason: 'SL', exitPrice: 60 });
    });

    it('nothing fills: no result', () => {
        expect(simulateTrade('long', 50, 70, 40, [bar(0, 60, 70), bar(1, 62, 75)])).toBeNull();
        expect(simulateTrade('long', 50, 70, 40, [])).toBeNull();
    });
});

describe('PositionTool.simulate', () => {
    const bars = [bar(10, 59, 61), bar(20, 55, 62), bar(30, 49, 56), bar(40, 40, 51), bar(50, 38, 48)];
    let reads = 0;
    let signature = 'a';
    const proj = (): Projector => ({
        xOf: (t) => t,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
        paneIdAtY: () => 'price',
        barsInRange: (from, to) => {
            reads += 1;
            return bars.filter((b) => b.time >= from && b.time <= to);
        },
        barsSignature: () => signature,
        width: 200,
        height: 100,
    });
    const long = () => createDrawing('position', { paneId: 'price', anchors: [{ time: 10, price: 50 }, { time: 50, price: 40 }, { time: 50, price: 70 }] })! as PositionTool;

    it('fills on the first bar that holds the entry and leaves at the stop; recomputes only when something it reads changes', () => {
        const d = long();
        // entry 50: bar@30 (49-56) fills; bar@40 (40-51) low 40 reaches SL 40.
        expect(d.simulate(proj())).toEqual({ entryTime: 30, exitTime: 40, exitPrice: 40, reason: 'SL', win: false });
        const first = reads;
        d.simulate(proj());
        expect(reads).toBe(first); // cached
        signature = 'b'; // a new bar arrived
        d.simulate(proj());
        expect(reads).toBe(first + 1);
        d.applySettings({ targetPrice: 60 }); // a level moved
        d.simulate(proj());
        expect(reads).toBe(first + 2);
        d.dragHandle(3, { time: 40, price: 0 }); // the right edge moved
        expect(d.simulate(proj())?.reason).toBe('SL');
        expect(reads).toBe(first + 3);
    });

    it('is not part of the saved document', () => {
        const d = long();
        d.simulate(proj());
        expect(JSON.stringify(d.serialize())).not.toContain('exitTime');
    });
});

describe('DrawingPainter: simulated trade', () => {
    const theme = { textColor: '#fff', fontFamily: 'sans-serif' } as unknown as VelaTheme;
    function recorder() {
        const rects: Array<[number, number, number, number, string]> = [];
        const segs: Array<[number, number, number, number]> = [];
        const dashes: number[][] = [];
        let from: [number, number] | null = null;
        let fillStyle = '';
        const ctx = {
            globalAlpha: 1,
            set fillStyle(v: string) { fillStyle = v; },
            get fillStyle() { return fillStyle; },
            beginPath() {}, closePath() {}, stroke() {}, fill() {}, arc() {}, arcTo() {}, save() {}, restore() {},
            moveTo(x: number, y: number) { from = [x, y]; },
            lineTo(x: number, y: number) { if (from) segs.push([from[0], from[1], x, y]); },
            setLineDash(d: number[]) { dashes.push(d); },
            fillRect(x: number, y: number, w: number, h: number) { rects.push([x, y, w, h, fillStyle]); },
            strokeRect() {}, fillText() {}, measureText: () => ({ width: 0 }),
        };
        return { ctx: ctx as unknown as CanvasRenderingContext2D, rects, segs, dashes };
    }
    const bars = [bar(10, 49, 51), bar(20, 50, 66), bar(30, 55, 72), bar(40, 60, 64)];
    const proj = (data: typeof bars): Projector => ({
        xOf: (t) => t,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
        paneIdAtY: () => 'price',
        barsInRange: (from, to) => data.filter((b) => b.time >= from && b.time <= to),
        width: 200,
        height: 100,
    });
    const long = () => createDrawing('position', { id: 'p', paneId: 'price', anchors: [{ time: 10, price: 50 }, { time: 40, price: 40 }, { time: 40, price: 70 }] })!;

    it('a TP hit: the solid zone runs from the fill bar to the TP bar and tops out at the TP; the dashed line joins the two corners', () => {
        const { ctx, rects, segs, dashes } = recorder();
        new DrawingPainter().paintAll(ctx, [long()], proj(bars), theme);
        // fill bar @10 (x 10, entry 50 → y 50); exit bar @30 (x 30, TP 70 → y 30)
        const solid = rects.find((r) => r[0] === 10 && r[2] === 20);
        expect(solid?.slice(0, 4)).toEqual([10, 30, 20, 20]);
        expect(segs).toContainEqual([10, 50, 30, 30]);
        expect(dashes).toContainEqual([4, 3]);
    });

    it('no bar holds the entry: neither the solid zone nor the dashed line', () => {
        const { ctx, rects, dashes } = recorder();
        new DrawingPainter().paintAll(ctx, [long()], proj([bar(10, 60, 66), bar(20, 61, 66)]), theme);
        expect(rects).toHaveLength(2); // only the two faint zones
        expect(dashes).not.toContainEqual([4, 3]);
    });

    it('the winning and the losing zone take their own fills, and a restyle changes only the fill', () => {
        const win = recorder();
        const d = long();
        new DrawingPainter().paintAll(win.ctx, [d], proj(bars), theme);
        const winFill = win.rects.find((r) => r[2] === 20)![4];
        d.applySettings({ 'style.activeProfitFill': '#112233', 'style.activeProfitOpacity': 1 });
        const styled = recorder();
        new DrawingPainter().paintAll(styled.ctx, [d], proj(bars), theme);
        const styledRect = styled.rects.find((r) => r[2] === 20)!;
        expect(styledRect[4]).not.toBe(winFill);
        expect(styledRect.slice(0, 4)).toEqual([10, 30, 20, 20]); // geometry untouched
        const loss = recorder();
        new DrawingPainter().paintAll(loss.ctx, [long()], proj([bar(10, 49, 51), bar(20, 38, 52)]), theme);
        expect(loss.rects.find((r) => r[2] === 10)?.[4]).not.toBe(winFill); // exit at SL: the losing fill
    });
});
