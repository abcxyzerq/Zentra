import { describe, expect, it } from 'vitest';
import {
    AnchoredVolumeProfile,
    buildToolbar,
    createDrawing,
    deserializeDrawing,
    type FrvpBar,
    type Projector,
} from '../src/core/drawings';
import { createTranslator, type MessageLike } from '../src/plugin';

const HOUR = 3_600_000;
const english = createTranslator({ locale: 'en' });
const en = (m: MessageLike | null | undefined): string | null | undefined => (m == null ? m : english.t(m));

function projector(data: FrvpBar[], calls: Array<[number, number]>): Projector {
    return {
        xOf: (time) => (time / HOUR) * 100,
        yOf: (price) => 1_000 - price,
        pxToPoint: (x, y) => ({ time: (x / 100) * HOUR, price: 1_000 - y }),
        paneIdAtY: () => 'price',
        barsInRange: (from, to) => {
            calls.push([from, to]);
            return data.filter((bar) => bar.time >= from && bar.time <= to);
        },
        width: 500,
        height: 1_000,
    };
}

describe('drawings/AnchoredVolumeProfile', () => {
    it('registers as a single-click volume drawing with its observed defaults', () => {
        const drawing = createDrawing('anchoredvolumeprofile', { paneId: 'price' })! as AnchoredVolumeProfile;
        expect(drawing.anchorSchema()).toMatchObject({ min: 1, max: 1, slots: [{ role: 'anchor', free: 'x' }] });
        expect(drawing.frvp).toMatchObject({ rows: 400, valueAreaPct: 70, widthPct: 30, anchor: 'right', volumeMode: 'updown', showProfile: true, showValues: false });

        const volume = buildToolbar(true).definition.groups
            .find((group) => group.id === 'measurements')?.sections
            ?.find((section) => en(section.label) === 'Volume')?.tools.map((tool) => tool.type);
        expect(volume).toEqual(['anchoredvwap', 'anchoredvolumeprofile', 'fixedrangevp']);
    });

    it('profiles from the anchor through the newest bar and exposes one time handle', () => {
        const calls: Array<[number, number]> = [];
        const data: FrvpBar[] = [
            { time: 0, open: 100, high: 100, low: 100, close: 100, volume: 900 },
            { time: HOUR, open: 101, high: 101, low: 101, close: 101, volume: 100 },
            { time: 2 * HOUR, open: 102, high: 102, low: 102, close: 102, volume: 500 },
            { time: 3 * HOUR, open: 103, high: 103, low: 103, close: 103, volume: 300 },
        ];
        const proj = projector(data, calls);
        const drawing = createDrawing('anchoredvolumeprofile', {
            paneId: 'price',
            anchors: [{ time: HOUR, price: 999 }],
        })! as AnchoredVolumeProfile;

        const layout = drawing.layout(proj)!;
        expect(calls[calls.length - 1]).toEqual([HOUR, Number.POSITIVE_INFINITY]);
        expect(layout.x0).toBe(100);
        expect(layout.x1).toBe(300);
        expect(layout.anchorX).toBe(300);
        expect(layout.grow).toBe(-1);
        expect(layout.maxW).toBe(60);
        expect(drawing.timeExtent()).toEqual({ min: HOUR, max: Number.POSITIVE_INFINITY });
        expect(drawing.handlePoints(proj)).toHaveLength(1);
        expect(drawing.handlePoints(proj)[0]![0]).toBe(100);
    });

    it('round-trips the selected volume layout without changing the one-anchor model', () => {
        const drawing = createDrawing('anchoredvolumeprofile', {
            paneId: 'price',
            anchors: [{ time: HOUR, price: 100 }],
        })! as AnchoredVolumeProfile;
        drawing.applySettings({ 'frvp.volumeMode': 'delta', 'frvp.showValues': true });
        const restored = deserializeDrawing(drawing.serialize())! as AnchoredVolumeProfile;
        expect(restored).toBeInstanceOf(AnchoredVolumeProfile);
        expect(restored.anchors).toEqual([{ time: HOUR, price: 100 }]);
        expect(restored.frvp.volumeMode).toBe('delta');
        expect(restored.frvp.showValues).toBe(true);
    });

    it('keeps its shown levels on the price scale in their own colors', () => {
        const data: FrvpBar[] = [
            { time: 0, open: 100, high: 100, low: 100, close: 100, volume: 100 },
            { time: HOUR, open: 110, high: 110, low: 110, close: 110, volume: 900 },
            { time: 2 * HOUR, open: 120, high: 120, low: 120, close: 120, volume: 100 },
        ];
        const proj = projector(data, []);
        const drawing = createDrawing('anchoredvolumeprofile', { paneId: 'price', anchors: [{ time: 0, price: 0 }], props: { rows: 3 } })! as AnchoredVolumeProfile;
        expect(drawing.frvp.priceLabels).toBe(true);
        expect(drawing.axisPrices()).toEqual([]);
        drawing.layout(proj);
        const [vah, val, poc] = drawing.axisPrices();
        expect(vah).toBeGreaterThan(poc!);
        expect(val).toBeLessThan(poc!);
        expect(poc).toBeCloseTo(110, 0);
        expect(drawing.axisPriceColor(0, '#fff')).toBe(drawing.frvp.vahColor);
        expect(drawing.axisPriceColor(2, '#fff')).toBe('#fff');
        drawing.frvp.showVal = false;
        expect(drawing.axisPrices()).toHaveLength(2);
        drawing.frvp.priceLabels = false;
        expect(drawing.axisPrices()).toEqual([]);
        const fixed = createDrawing('fixedrangevp', { paneId: 'price' })!;
        expect(fixed.axisPrices()).toEqual([]);
    });
});
