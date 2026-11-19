// @vitest-environment jsdom
// User drawings under the price paint onto interleave slices; a frame that changes nothing they
// were painted against reuses the slice (no repaint, same object, so the backend skips the upload).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDrawing, type Drawing, type Projector } from '../src/core/drawings';
import { DARK_THEME } from '../src/core/theme';
import { UserDrawingController, type UserDrawingDeps } from '../src/renderers/native/drawings/UserDrawingController';

/** A 2D context that accepts every call and property, enough for the painters to run headless. */
function stubContext(): CanvasRenderingContext2D {
    const fn = (): unknown => stub;
    const stub: unknown = new Proxy(fn, {
        get: (_t, k) => (k === Symbol.toPrimitive ? () => 0 : k === Symbol.iterator ? [][Symbol.iterator] : k === 'width' || k === 'length' ? 0 : stub),
        apply: () => stub,
        set: () => true,
    });
    return stub as CanvasRenderingContext2D;
}

interface View { offset: number; priceTop: number; bars: Array<{ time: number; open: number; high: number; low: number; close: number; volume: number }> }

function harness() {
    const view: View = {
        offset: 0,
        priceTop: 100,
        bars: Array.from({ length: 50 }, (_, i) => ({ time: i, open: 10, high: 12, low: 8, close: 11, volume: 100 })),
    };
    const projector = (): Projector => ({
        xOf: (time: number) => time * 10 + view.offset,
        yOf: (price: number) => view.priceTop - price,
        pxToPoint: () => ({ time: 0, price: 0 }),
        paneIdAtY: () => 'price',
        paneRect: () => ({ top: 0, height: 400 }),
        barsInRange: (from: number, to: number) => view.bars.filter((b) => b.time >= from && b.time <= to),
        barsSignature: () => `${view.bars.length}:${view.bars[view.bars.length - 1]!.close}`,
        width: 500,
        height: 400,
    });
    const deps: UserDrawingDeps = {
        projector,
        dpr: () => 1,
        theme: () => DARK_THEME,
        requestScaleUpdate: () => {},
        seriesBoundaries: () => [10],
        priceZ: () => 10,
        requestDataPaint: () => {},
        seriesLook: () => ({ style: 'candles', upColor: '#0f0', downColor: '#f00', lineColor: '#fff' }),
        chartBarMs: () => 60_000,
        snap: (point) => point,
        setSnapMode: () => {},
        setToolbarGutter: () => {},
    };
    const canvas = document.createElement('canvas');
    canvas.width = 500;
    canvas.height = 400;
    const controller = new UserDrawingController(document.createElement('div'), document.createElement('div'), canvas, deps);
    const painter = (controller as unknown as { painter: { paintAll: (...a: unknown[]) => void } }).painter;
    const spy = vi.spyOn(painter, 'paintAll');
    // The top layer paints with interaction targets; a slice paints with none.
    const paints = {
        count: (): number => spy.mock.calls.filter((c) => !('selected' in (c[4] as object))).length,
        clear: (): void => void spy.mockClear(),
    };
    const sliceOf = (): unknown => controller.prepareSlices(['price']).get('price')?.[0];
    const sync = (...ds: Drawing[]): void => controller.syncDrawings(ds.map((d) => d.serialize()));
    return { view, controller, paints, sliceOf, sync };
}

const trend = (price = 20): Drawing => createDrawing('trendline', { id: 't', paneId: 'price', zIndex: 0, anchors: [{ time: 5, price }, { time: 15, price: 30 }] })!;

beforeEach(() => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(() => stubContext() as never);
});

afterEach(() => {
    vi.restoreAllMocks();
    document.body.replaceChildren();
});

describe('user-drawing interleave slices · reuse', () => {
    it('a frame that changes nothing reuses the slice without repainting it', () => {
        const { controller, paints, sliceOf, sync } = harness();
        sync(trend());
        const first = sliceOf();
        expect(first).toBeDefined();
        expect(paints.count()).toBe(1);
        paints.clear();
        expect(sliceOf()).toBe(first); // same object: the backend keeps its texture
        expect(sliceOf()).toBe(first);
        expect(paints.count()).toBe(0);
        controller.destroy();
    });

    it('a new bar or a live tick alone does not repaint a drawing that ignores the bars', () => {
        const { view, controller, paints, sliceOf, sync } = harness();
        sync(trend());
        const first = sliceOf();
        paints.clear();
        view.bars = [...view.bars, { time: 50, open: 11, high: 13, low: 10, close: 12, volume: 5 }];
        expect(sliceOf()).toBe(first);
        expect(paints.count()).toBe(0);
        controller.destroy();
    });

    it('repaints when the viewport pans or the price scale moves', () => {
        const { view, controller, paints, sliceOf, sync } = harness();
        sync(trend());
        const first = sliceOf();
        paints.clear();
        view.offset = 7;
        const panned = sliceOf();
        expect(panned).not.toBe(first);
        expect(paints.count()).toBe(1);
        view.priceTop = 150;
        expect(sliceOf()).not.toBe(panned);
        expect(paints.count()).toBe(2);
        controller.destroy();
    });

    it('repaints when a drawing changes', () => {
        const { controller, paints, sliceOf, sync } = harness();
        sync(trend());
        const first = sliceOf();
        paints.clear();
        sync(trend(25));
        expect(sliceOf()).not.toBe(first);
        expect(paints.count()).toBe(1);
        controller.destroy();
    });

    it('a drawing computed from the bars repaints every frame', () => {
        const { view, controller, paints, sliceOf, sync } = harness();
        const vwap = createDrawing('anchoredvwap', { id: 'v', paneId: 'price', zIndex: 0, anchors: [{ time: 3, price: 11 }] })!;
        sync(vwap);
        const first = sliceOf();
        expect(paints.count()).toBe(1);
        view.bars = view.bars.map((b, i) => (i === view.bars.length - 1 ? { ...b, close: 30 } : b));
        expect(sliceOf()).not.toBe(first);
        expect(paints.count()).toBe(2);
        controller.destroy();
    });
});
