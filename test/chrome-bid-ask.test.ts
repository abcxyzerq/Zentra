// Bid and ask lines: the latest close is the bid, the ask sits the symbol's spread above it.
import { describe, it, expect } from 'vitest';
import { ChromeRenderer } from '../src/renderers/native/chrome/ChromeRenderer';
import { SceneGraph } from '../src/renderers/native/core/SceneGraph';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';
import { DARK_THEME } from '../src/core/theme';
import { BEARISH, INFO } from '../src/core/palette';

const W = 300;
const H = 400;
const HOUR = 3_600_000;
const T0 = 1_700_000_000_000;

function paint(scene: (s: SceneGraph) => void) {
    const times = Array.from({ length: 20 }, (_, i) => T0 + i * HOUR);
    const coords = new CoordinateSystem();
    coords.setSize(W, H, 1);
    coords.setBars(times);
    coords.setViewport({ barSpacing: 10, rightOffset: 0 });
    const s = new SceneGraph();
    const price = s.ensurePane('price', 'price', 0, 3);
    price.bounds = { top: 0, height: H };
    price.scale = { min: 100, max: 200 };
    s.bars = times.map((time) => ({ time, open: 150, high: 160, low: 140, close: 150, volume: 1 }));
    s.showPriceLine = false;
    s.showPriceLabel = false;
    s.showCountdown = false;
    scene(s);
    const lines: Array<{ y: number; color: string }> = [];
    const chips: Array<{ y: number; color: string }> = [];
    let y0 = 0;
    const noop = (): void => {};
    const ctx = {
        font: '', textBaseline: '', textAlign: '', strokeStyle: '', fillStyle: '', lineWidth: 1, globalAlpha: 1,
        setTransform: noop, clearRect: noop, setLineDash: noop, translate: noop, lineTo: noop, fill: noop, closePath: noop,
        quadraticCurveTo: noop, fillText: noop, drawImage: noop, save: noop, restore: noop, beginPath: noop, rect: noop, clip: noop, arc: noop,
        measureText: (t: string) => ({ width: t.length * 6 }),
        moveTo(_x: number, y: number) { y0 = y; },
        stroke() { lines.push({ y: y0, color: String(ctx.strokeStyle) }); },
        fillRect(x: number, y: number, _w: number, h: number) { if (x > W) chips.push({ y: y + h / 2, color: String(ctx.fillStyle) }); },
    };
    const canvas = { width: W + 64, height: H + 22, getContext: () => ctx } as unknown as HTMLCanvasElement;
    const chrome = new ChromeRenderer();
    chrome.mount(canvas);
    chrome.render(s, coords, DARK_THEME);
    return { lines, chips, yOf: (p: number) => coords.priceToY(p, price.scale, price.bounds) };
}

describe('bid and ask lines', () => {
    it('draw the bid at the last close and the ask the spread above, each with its chip', () => {
        const { lines, chips, yOf } = paint((s) => {
            s.showBidAsk = true;
            s.priceSpread = 10;
        });
        expect(lines).toContainEqual({ y: Math.round(yOf(150)) + 0.5, color: INFO });
        expect(lines).toContainEqual({ y: Math.round(yOf(160)) + 0.5, color: BEARISH });
        expect(chips.map((c) => c.color)).toEqual([INFO, BEARISH]);
    });

    it('show at a zero spread, the ask on the bid', () => {
        const { lines } = paint((s) => {
            s.showBidAsk = true;
            s.priceSpread = 0;
        });
        expect(lines.map((l) => l.color)).toEqual(expect.arrayContaining([INFO, BEARISH]));
    });

    it('stay off without a spread, or when switched off', () => {
        const colors = (r: ReturnType<typeof paint>) => r.lines.map((l) => l.color);
        expect(colors(paint((s) => (s.showBidAsk = true)))).not.toContain(BEARISH);
        expect(colors(paint((s) => (s.priceSpread = 10)))).not.toContain(BEARISH);
    });
});
