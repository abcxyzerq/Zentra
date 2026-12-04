// @vitest-environment jsdom
// Arrow keys move the selection by data steps: one bar sideways (onto the next bar, gaps
// included) and one price tick up or down; Shift moves ten.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createDrawing, type DrawingIntent, type Projector } from '../src/core/drawings';
import { DARK_THEME } from '../src/core/theme';
import { UserDrawingController, type UserDrawingDeps } from '../src/renderers/native/drawings/UserDrawingController';

afterEach(() => {
    vi.restoreAllMocks();
    document.body.replaceChildren();
});

/** Bars every 10 px at times 0, 10, 20…; y = 1000 − price × 10. */
function setup(tickSize: number | undefined): { controller: UserDrawingController; intents: DrawingIntent[] } {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    const hosts = [document.createElement('div'), document.createElement('div'), document.createElement('canvas')] as const;
    document.body.append(...hosts);
    const projector = {
        xOf: (time: number) => time,
        yOf: (price: number) => 1000 - price * 10,
        pxToPoint: (x: number, y: number) => ({ time: x, price: (1000 - y) / 10 }),
        paneIdAtY: () => 'price',
        barX: (x: number) => Math.round(x / 10) * 10,
        barIntervalMs: 10,
        tickSize,
        width: 500,
        height: 400,
    } as Projector;
    const deps: UserDrawingDeps = {
        projector: () => projector,
        dpr: () => 1,
        theme: () => DARK_THEME,
        requestScaleUpdate: () => {},
        seriesBoundaries: () => [],
        priceZ: () => null,
        requestDataPaint: () => {},
        seriesLook: () => ({ style: 'candles', upColor: '#0f0', downColor: '#f00', lineColor: '#fff' }),
        chartBarMs: () => 10,
        timeZone: () => 'UTC',
        priceDecimals: () => 2,
        snap: (point) => point,
        setSnapMode: () => {},
        setToolbarGutter: () => {},
    };
    const controller = new UserDrawingController(hosts[0], hosts[1], hosts[2], deps);
    const intents: DrawingIntent[] = [];
    controller.onDrawingIntent((intent) => intents.push(intent));
    const box = createDrawing('box', { id: 'b', paneId: 'price', anchors: [{ time: 20, price: 50 }, { time: 60, price: 40 }] })!;
    controller.syncDrawings([box.serialize()]);
    controller.setSelection(['b']);
    return { controller, intents };
}

function press(controller: UserDrawingController, key: string, shiftKey = false): void {
    controller.handleKey(new KeyboardEvent('keydown', { key, shiftKey }));
}

function lastAnchors(intents: DrawingIntent[]): unknown {
    const edits = intents.filter((i) => i.kind === 'edit');
    const edit = edits[edits.length - 1];
    return edit?.kind === 'edit' ? edit.doc.anchors : undefined;
}

describe('arrow-key nudge', () => {
    it('moves one bar sideways and one tick up', () => {
        const { controller, intents } = setup(0.25);
        press(controller, 'ArrowRight');
        expect(lastAnchors(intents)).toEqual([{ time: 30, price: 50 }, { time: 70, price: 40 }]);
        press(controller, 'ArrowUp');
        expect(lastAnchors(intents)).toEqual([{ time: 20, price: 50.25 }, { time: 60, price: 40.25 }]);
        controller.destroy();
    });

    it('moves ten bars with Shift, and one pixel of price without a known tick', () => {
        const { controller, intents } = setup(undefined);
        press(controller, 'ArrowLeft', true);
        expect(lastAnchors(intents)).toEqual([{ time: -80, price: 50 }, { time: -40, price: 40 }]);
        press(controller, 'ArrowDown');
        expect(lastAnchors(intents)).toEqual([{ time: 20, price: 49.9 }, { time: 60, price: 39.9 }]);
        controller.destroy();
    });
});
