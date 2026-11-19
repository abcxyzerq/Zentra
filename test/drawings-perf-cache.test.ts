import { describe, it, expect } from 'vitest';
import {
    AnchoredVolumeProfile,
    AnchoredVwap,
    computeVwap,
    createDrawing,
    FixedRangeVolumeProfile,
    RegressionChannel,
    type FrvpBar,
    type Projector,
} from '../src/core/drawings';
import { distToSegment, pointInPolygon } from '../src/core/drawings/hittest';
import { NativeRenderer } from '../src/renderers/native/NativeRenderer';

const HR = 3_600_000;
const PX_PER_BAR = 8;

function series(n: number): FrvpBar[] {
    const out: FrvpBar[] = [];
    let p = 500;
    for (let i = 0; i < n; i += 1) {
        const o = p;
        p += Math.sin(i / 7) * 3 + Math.cos(i / 3);
        out.push({ time: i * HR, open: o, high: Math.max(o, p) + 1, low: Math.min(o, p) - 1, close: p, volume: 100 + (i % 13) * 40 });
    }
    return out;
}

/** A projector over `data` (`PX_PER_BAR` px per bar, shifted by `pan` px) that counts `barsInRange`
 *  reads and, unless `signed` is false, reports a bars signature built like the chart's. */
function projector(data: FrvpBar[], opts: { pan?: number; width?: number; signed?: boolean } = {}): Projector & { reads: number } {
    const pan = opts.pan ?? 0;
    const proj = {
        reads: 0,
        xOf: (t: number) => (t / HR) * PX_PER_BAR - pan,
        yOf: (price: number) => 1000 - price,
        pxToPoint: (x: number, y: number) => ({ time: ((x + pan) / PX_PER_BAR) * HR, price: 1000 - y }),
        paneIdAtY: () => 'price',
        barsInRange: (from: number, to: number) => {
            proj.reads += 1;
            return data.filter((b) => b.time >= from && b.time <= to);
        },
        barsSignature: opts.signed === false ? undefined : () => {
            const last = data[data.length - 1]!;
            return `${data.length}:${data[0]!.time}:${last.time}:${last.high}:${last.low}:${last.close}`;
        },
        width: opts.width ?? 800,
        height: 1000,
    };
    return proj;
}

function vwapAt(bar: number): AnchoredVwap {
    return createDrawing('anchoredvwap', { paneId: 'price', anchors: [{ time: bar * HR, price: 0 }] }) as AnchoredVwap;
}

/** Every pixel sample of the full (untrimmed) VWAP curve. */
function fullVwap(data: FrvpBar[], from: number, proj: Projector): { mid: Array<[number, number]>; upper: Array<[number, number]>; lower: Array<[number, number]> } {
    const pts = computeVwap(data.filter((b) => b.time >= from), 1)!;
    return {
        mid: pts.map((p) => [proj.xOf(p.time), proj.yOf(p.mid, 'price')!]),
        upper: pts.map((p) => [proj.xOf(p.time), proj.yOf(p.upper, 'price')!]),
        lower: pts.map((p) => [proj.xOf(p.time), proj.yOf(p.lower, 'price')!]),
    };
}

function lineHit(px: number, py: number, pts: ReadonlyArray<[number, number]>, tol: number): boolean {
    for (let i = 1; i < pts.length; i += 1) {
        if (distToSegment(px, py, pts[i - 1]![0], pts[i - 1]![1], pts[i]![0], pts[i]![1]) <= tol) return true;
    }
    return false;
}

describe('drawings/data-driven caching', () => {
    it('computes an anchored VWAP once across repeated paints and hit-tests', () => {
        const data = series(2000);
        const proj = projector(data);
        const d = vwapAt(100);
        for (let i = 0; i < 5; i += 1) {
            d.layout(proj);
            d.hitTest(400, 500, proj, 6);
            d.hitHandle(400, 500, proj, 6);
            d.bounds(proj);
        }
        expect(proj.reads).toBe(1);
    });

    it('recomputes the VWAP when the last bar ticks, a bar arrives, the anchor moves or the multiplier changes', () => {
        const data = series(500);
        const proj = projector(data);
        const d = vwapAt(10);
        const before = d.series(proj)!;
        d.series(proj);
        expect(proj.reads).toBe(1);

        data[data.length - 1] = { ...data[data.length - 1]!, close: data[data.length - 1]!.close + 50, high: data[data.length - 1]!.high + 50 };
        const ticked = d.series(proj)!;
        expect(proj.reads).toBe(2);
        expect(ticked[ticked.length - 1]!.mid).not.toBe(before[before.length - 1]!.mid);

        data.push({ time: data.length * HR, open: 1, high: 2, low: 1, close: 2, volume: 10 });
        expect(d.series(proj)!).toHaveLength(ticked.length + 1);
        expect(proj.reads).toBe(3);

        d.anchors[0]!.time = 20 * HR;
        expect(d.series(proj)![0]!.time).toBe(20 * HR);
        expect(proj.reads).toBe(4);

        d.vwap.multiplier = 3;
        const wide = d.series(proj)!;
        expect(proj.reads).toBe(5);
        expect(wide).toEqual(computeVwap(data.filter((b) => b.time >= 20 * HR), 3));
    });

    it('never caches without a bars signature', () => {
        const data = series(200);
        const proj = projector(data, { signed: false });
        const d = vwapAt(0);
        d.layout(proj);
        d.layout(proj);
        expect(proj.reads).toBe(2);
    });

    it('trims the VWAP to the plot without changing what shows or what hits', () => {
        const data = series(3000);
        const proj = projector(data, { pan: 1500 * PX_PER_BAR }); // bars ~1500..1600 on screen
        const d = vwapAt(1300);
        const L = d.layout(proj)!;
        const full = fullVwap(data, 1300 * HR, proj);
        expect(L.mid.length).toBeLessThan(200);
        // A contiguous run of the full curve that reaches past both plot edges.
        const start = full.mid.findIndex((p) => p[0] === L.mid[0]![0]);
        expect(full.mid.slice(start, start + L.mid.length)).toEqual(L.mid);
        expect(full.upper.slice(start, start + L.upper.length)).toEqual(L.upper);
        expect(full.lower.slice(start, start + L.lower.length)).toEqual(L.lower);
        expect(L.mid[0]![0]).toBeLessThan(0);
        expect(L.mid[L.mid.length - 1]![0]).toBeGreaterThan(proj.width);

        const band = [...full.upper, ...[...full.lower].reverse()];
        // A coarse grid: the full-curve reference is slow, and the suite runs files in parallel.
        for (let x = 0; x <= proj.width; x += 13) {
            for (let y = 0; y <= 1000; y += 17) {
                const want = pointInPolygon(x, y, band) || lineHit(x, y, full.mid, 6) || lineHit(x, y, full.upper, 6) || lineHit(x, y, full.lower, 6);
                expect(d.hitTest(x, y, proj, 6)).toBe(want);
            }
        }
    });

    it('keeps the off-screen head of a dashed VWAP so its dashes do not shift', () => {
        const data = series(3000);
        const proj = projector(data, { pan: 1500 * PX_PER_BAR });
        const d = vwapAt(200);
        d.vwap.midStyle = 'dashed';
        const L = d.layout(proj)!;
        expect(L.mid[0]).toEqual(fullVwap(data, 200 * HR, proj).mid[0]);
        expect(L.mid[L.mid.length - 1]![0]).toBeLessThan(proj.width + 50);
    });

    it('keeps the VWAP handle on the anchor when the anchor is off screen', () => {
        const data = series(3000);
        const proj = projector(data, { pan: 1500 * PX_PER_BAR });
        const d = vwapAt(200);
        expect(d.handlePoints(proj)).toEqual([fullVwap(data, 200 * HR, proj).mid[0]]);
    });

    it('bounds a 200k-bar VWAP over its whole curve', () => {
        const data = series(200_000);
        const proj = projector(data);
        const d = vwapAt(0);
        const b = d.bounds(proj)!;
        const full = fullVwap(data, 0, proj);
        let yMin = Infinity;
        let yMax = -Infinity;
        for (const [, y] of [...full.upper, ...full.lower]) {
            yMin = Math.min(yMin, y);
            yMax = Math.max(yMax, y);
        }
        expect(b).toEqual({ x: 0, y: yMin, w: (200_000 - 1) * PX_PER_BAR, h: yMax - yMin });
    });

    it('computes a volume profile once across repeated paints and hit-tests', () => {
        const data = series(2000);
        for (const d of [
            createDrawing('anchoredvolumeprofile', { paneId: 'price', anchors: [{ time: 0, price: 0 }] }) as AnchoredVolumeProfile,
            createDrawing('fixedrangevp', { paneId: 'price', anchors: [{ time: 100 * HR, price: 0 }, { time: 900 * HR, price: 0 }] }) as FixedRangeVolumeProfile,
        ]) {
            const proj = projector(data);
            for (let i = 0; i < 5; i += 1) {
                d.layout(proj);
                d.hitTest(400, 500, proj, 6);
                d.hitHandle(400, 500, proj, 6);
                d.bounds(proj);
            }
            expect(proj.reads).toBe(1);
        }
    });

    it('recomputes a volume profile when the last bar ticks or its settings change', () => {
        const data = series(400);
        const proj = projector(data);
        const d = createDrawing('anchoredvolumeprofile', { paneId: 'price', anchors: [{ time: 0, price: 0 }] }) as AnchoredVolumeProfile;
        const first = d.compute(proj)!;
        d.compute(proj);
        expect(proj.reads).toBe(1);

        const last = data[data.length - 1]!;
        data[data.length - 1] = { ...last, high: last.high + 100, close: last.close + 100 };
        const ticked = d.compute(proj)!;
        expect(proj.reads).toBe(2);
        expect(ticked.profile.min + ticked.profile.rowH * ticked.profile.rows.length).toBeGreaterThan(first.profile.min + first.profile.rowH * first.profile.rows.length);

        d.frvp.rows = 10;
        expect(d.compute(proj)!.profile.rows).toHaveLength(10);
        d.frvp.showDevelopingPoc = true;
        expect(d.compute(proj)!.developingPoc.length).toBeGreaterThan(0);
        expect(proj.reads).toBe(4);
    });

    it('trims developing levels to the plot only when their lines are solid', () => {
        const data = series(3000);
        const proj = projector(data, { pan: 1500 * PX_PER_BAR });
        const d = createDrawing('anchoredvolumeprofile', { paneId: 'price', anchors: [{ time: 200 * HR, price: 0 }] }) as AnchoredVolumeProfile;
        d.frvp.showDevelopingPoc = true;
        const dotted = d.layout(proj)!.developingPoc;
        expect(dotted[0]![0]).toBe(200 * PX_PER_BAR - 1500 * PX_PER_BAR);
        expect(dotted[dotted.length - 1]![0]).toBeLessThan(proj.width + 50);
        d.frvp.developingPocStyle = 'solid';
        d.frvp.developingVaStyle = 'solid';
        const solid = d.layout(proj)!.developingPoc;
        expect(solid.length).toBeLessThan(200);
        expect(dotted.slice(dotted.length - solid.length)).toEqual(solid);
    });

    it('fits a regression channel once across repeated paints and hit-tests, and refits on a tick', () => {
        const data = series(2000);
        const proj = projector(data);
        const d = createDrawing('regressionchannel', { paneId: 'price', anchors: [{ time: 0, price: 0 }, { time: 1999 * HR, price: 0 }] }) as RegressionChannel;
        for (let i = 0; i < 5; i += 1) {
            d.layout(proj);
            d.hitTest(400, 500, proj, 6);
            d.hitHandle(400, 500, proj, 6);
            d.bounds(proj);
        }
        expect(proj.reads).toBe(1);
        const before = d.fit(proj)!;
        data[data.length - 1] = { ...data[data.length - 1]!, close: data[data.length - 1]!.close + 500 };
        expect(d.fit(proj)!.mid1).toBeGreaterThan(before.mid1);
        expect(proj.reads).toBe(2);
    });
});

describe('NativeRenderer bars for drawings', () => {
    it('serves every bar inside an inclusive time range, in either order, as a copy', () => {
        const r = new NativeRenderer();
        const anyR = r as any;
        anyR.coords.setSize(800, 200, 1);
        if (!anyR.scheduler) anyR.scheduler = { invalidate: () => {} };
        if (!anyR.animator) anyR.animator = { active: false, start: () => {}, stop: () => {} };
        anyR.introPlayed = true;
        const data = series(50);
        r.setBars(data);
        const range = (from: number, to: number): FrvpBar[] => anyR.barsInTimeRange(from, to);
        const want = (from: number, to: number): number[] => data.filter((b) => b.time >= Math.min(from, to) && b.time <= Math.max(from, to)).map((b) => b.time);
        const cases: Array<[number, number]> = [
            [0, 49 * HR], [10 * HR, 20 * HR], [20 * HR, 10 * HR], [10.5 * HR, 11.5 * HR], [10.2 * HR, 10.7 * HR],
            [-5 * HR, 3 * HR], [47 * HR, Number.POSITIVE_INFINITY], [Number.NEGATIVE_INFINITY, Number.POSITIVE_INFINITY],
            [60 * HR, 70 * HR], [-9 * HR, -1 * HR], [49 * HR, 49 * HR],
        ];
        for (const [from, to] of cases) expect(range(from, to).map((b) => b.time)).toEqual(want(from, to));
        expect(range(Number.NEGATIVE_INFINITY, Number.POSITIVE_INFINITY)).not.toBe(anyR.bars);
    });
});
