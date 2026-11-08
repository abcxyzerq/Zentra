// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createDrawing, type DrawingIntent, type Projector } from '../src/core/drawings';
import { DARK_THEME } from '../src/core/theme';
import { UserDrawingController, type UserDrawingDeps } from '../src/renderers/native/drawings/UserDrawingController';

afterEach(() => {
    vi.restoreAllMocks();
    document.body.replaceChildren();
});

describe('inline Text editing', () => {
    it('keeps the typed content and drawing when Escape ends a new Text edit', () => {
        vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
        const toolbarHost = document.createElement('div');
        const overlayHost = document.createElement('div');
        const canvas = document.createElement('canvas');
        document.body.append(toolbarHost, overlayHost, canvas);
        const projector = {
            xOf: (time: number) => time,
            yOf: (price: number) => 100 - price,
            pxToPoint: () => ({ time: 0, price: 0 }),
            paneIdAtY: () => 'price',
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
            chartBarMs: () => 3_600_000,
            timeZone: () => 'UTC',
            priceDecimals: () => 2,
            snap: (point) => point,
            setSnapMode: () => {},
            setToolbarGutter: () => {},
        };
        const controller = new UserDrawingController(toolbarHost, overlayHost, canvas, deps);
        const intents: DrawingIntent[] = [];
        controller.onDrawingIntent((intent) => intents.push(intent));
        const text = createDrawing('text', { id: 'text', paneId: 'price', anchors: [{ time: 10, price: 20 }] })!;
        controller.syncDrawings([text.serialize()]);

        expect(controller.dblClick(11, 81)).toBe(true);
        const editor = overlayHost.querySelector('textarea')!;
        editor.value = 'Vela test';
        editor.dispatchEvent(new Event('input'));
        editor.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));

        expect(overlayHost.querySelector('textarea')).toBeNull();
        expect(intents).toContainEqual(expect.objectContaining({
            kind: 'edit',
            doc: expect.objectContaining({ text: expect.objectContaining({ value: 'Vela test' }) }),
        }));
        expect(intents.some((intent) => intent.kind === 'delete')).toBe(false);
        controller.destroy();
    });
});
