// @vitest-environment jsdom
// A trend line's middle point, price labels and stats: the middle handle moves the whole line,
// price labels keep both ends on the price scale whether or not the line is selected, and the
// stats list the chosen readouts in a fixed order.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createDrawing, TrendLine, type Projector } from '../src/core/drawings';
import { DARK_THEME } from '../src/core/theme';
import { UserDrawingController, type UserDrawingDeps } from '../src/renderers/native/drawings/UserDrawingController';

const proj: Projector = {
    xOf: (t) => t,
    yOf: (price) => 100 - price,
    pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
    paneIdAtY: () => 'price',
    width: 200,
    height: 100,
};

function line(props?: Record<string, unknown>): TrendLine {
    return createDrawing('trendline', { id: 't', paneId: 'price', anchors: [{ time: 10, price: 10 }, { time: 50, price: 30 }], props }) as TrendLine;
}

afterEach(() => {
    vi.restoreAllMocks();
    document.body.replaceChildren();
});

describe('trend line options', () => {
    it('adds a middle handle that carries the whole line', () => {
        expect(line().handlePoints(proj)).toHaveLength(2);
        const d = line({ middlePoint: true });
        expect(d.handlePoints(proj)[2]).toEqual([30, 80]);
        expect(d.hitHandle(30, 80, proj, 5)).toBe(2);
        d.dragHandle(2, { time: 40, price: 25 });
        expect(d.anchors).toEqual([{ time: 20, price: 15 }, { time: 60, price: 35 }]);
    });

    it('keeps its options through a save and reload', () => {
        const d = line({ middlePoint: true, priceLabels: true, statPrice: true, statAngle: true, statsPosition: 'left', alwaysShowStats: true });
        const again = createDrawing('trendline', d.serialize()) as TrendLine;
        expect(again.middlePoint).toBe(true);
        expect(again.priceLabels).toBe(true);
        expect(again.stats()).toEqual(['price', 'angle']);
        expect(again.statsPosition).toBe('left');
        expect(again.alwaysShowStats).toBe(true);
    });

    it('lists the stats in a fixed order and offers its end prices only with price labels on', () => {
        expect(line({ statAngle: true, statBars: true, statPercent: true }).stats()).toEqual(['percent', 'bars', 'angle']);
        expect(line().axisPrices()).toEqual([]);
        expect(line({ priceLabels: true }).axisPrices()).toEqual([10, 30]);
    });

    it('marks price labels on the scale without a band, and the selected line with one', () => {
        vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
        const hosts = [document.createElement('div'), document.createElement('div'), document.createElement('canvas')] as const;
        document.body.append(...hosts);
        const deps: UserDrawingDeps = {
            projector: () => proj,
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
        const labelled = line({ priceLabels: true });
        labelled.style = { ...labelled.style, lineColor: '#2962ffcc' };
        const plain = createDrawing('trendline', { id: 'p', paneId: 'price', anchors: [{ time: 60, price: 40 }, { time: 90, price: 50 }] })!;
        controller.syncDrawings([labelled.serialize(), plain.serialize()]);
        expect(controller.axisMarks()).toEqual([{ paneId: 'price', times: [], prices: [10, 30], color: '#2962ff', band: false }]);
        controller.setSelection(['p']);
        expect(controller.axisMarks()).toEqual([
            { paneId: 'price', times: [60, 90], prices: [40, 50], color: expect.any(String), band: true },
            { paneId: 'price', times: [], prices: [10, 30], color: '#2962ff', band: false },
        ]);
        controller.destroy();
    });
});
