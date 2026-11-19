import { describe, it, expect } from 'vitest';
import { DrawingInteraction } from '../src/renderers/native/drawings/DrawingInteraction';
import { createProjector } from '../src/renderers/native/drawings/Projector';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';
import { createDrawing, type Drawing, type DrawingIntent, type Projector } from '../src/core/drawings';

const MIN = 60_000;

function projector(log: boolean): Projector {
    const coords = new CoordinateSystem();
    coords.setSize(800, 400, 1);
    coords.setBars(Array.from({ length: 100 }, (_, i) => i * MIN));
    coords.setViewport({ barSpacing: 10, rightOffset: 0 });
    const pane = { scale: log ? { min: 10, max: 100000, log: true } : { min: 0, max: 12000 }, bounds: { top: 0, height: 400 } };
    return createProjector(coords, () => pane, () => 'price');
}

function interaction(proj: Projector, drawings: Drawing[], selected: string[] = []): { ia: DrawingInteraction; intents: DrawingIntent[] } {
    const intents: DrawingIntent[] = [];
    const ia = new DrawingInteraction({
        projector: () => proj,
        activeTool: () => null,
        drawings: () => drawings,
        hoveredId: () => null,
        selectedIds: () => new Set(selected),
        emit: (i) => intents.push(i),
        changed: () => {},
        openSettings: () => {},
        snap: (p) => p,
        toolDefaults: () => undefined,
    });
    return { ia, intents };
}

const trend = (id: string, p1: number, p2: number): Drawing =>
    createDrawing('trendline', { id, paneId: 'price', anchors: [{ time: 20 * MIN, price: p1 }, { time: 60 * MIN, price: p2 }] })!;

/** Press the body 90% of the way along a two-anchor drawing and drag it `dy` px down. */
function dragAlong(ia: DrawingInteraction, proj: Projector, d: Drawing, dy: number, mod = false): void {
    const [a, b] = d.anchors.map((p) => [proj.xOf(p.time), proj.yOf(p.price, 'price')!] as const);
    const px = a![0] + 0.9 * (b![0] - a![0]);
    const py = a![1] + 0.9 * (b![1] - a![1]);
    ia.down(px, py, 'off', false, mod);
    ia.move(px, py + dy);
    ia.up(px, py + dy);
}

const ys = (proj: Projector, d: Drawing): number[] => d.anchors.map((a) => proj.yOf(a.price, 'price')!);

describe('DrawingInteraction body drag on a log price scale', () => {
    it('moves every anchor by the dragged pixels, keeping the shape', () => {
        const proj = projector(true);
        const tl = trend('a', 100, 10000);
        const { ia } = interaction(proj, [tl]);
        const before = ys(proj, tl);
        dragAlong(ia, proj, tl, 40);
        const after = ys(proj, tl);
        expect(tl.anchors.every((a) => a.price > 0)).toBe(true);
        expect(after[0]! - before[0]!).toBeCloseTo(40, 6);
        expect(after[1]! - before[1]!).toBeCloseTo(40, 6);
    });

    it('carries a rider and a Ctrl-drag copy by the same pixels', () => {
        const proj = projector(true);
        const tl = trend('a', 100, 10000);
        const rider = trend('b', 30, 50);
        const { ia } = interaction(proj, [tl, rider], ['a', 'b']);
        const riderBefore = ys(proj, rider);
        dragAlong(ia, proj, tl, 40);
        ys(proj, rider).forEach((y, i) => expect(y - riderBefore[i]!).toBeCloseTo(40, 6));

        const src = trend('c', 100, 10000);
        const copy = interaction(proj, [src]);
        const srcBefore = ys(proj, src);
        dragAlong(copy.ia, proj, src, 40, true);
        expect(ys(proj, src)).toEqual(srcBefore); // the source stays put
        const clone = copy.intents.find((i) => i.kind === 'clone');
        expect(clone).toBeDefined();
        const docs = (clone as Extract<DrawingIntent, { kind: 'clone' }>).docs;
        docs[0]!.anchors.forEach((a, i) => expect(proj.yOf(a.price, 'price')! - srcBefore[i]!).toBeCloseTo(40, 6));
    });

    it('keeps a callout tip pinned while its box follows the pixels', () => {
        const proj = projector(true);
        const c = createDrawing('callout', { id: 'c', paneId: 'price', anchors: [{ time: 20 * MIN, price: 100 }, { time: 60 * MIN, price: 10000 }] })!;
        const { ia } = interaction(proj, [c]);
        const tip = { ...c.anchors[0]! };
        const boxY = proj.yOf(c.anchors[1]!.price, 'price')!;
        const box = c.bounds(proj)!;
        ia.down(box.x + box.w / 2, box.y + box.h / 2);
        ia.move(box.x + box.w / 2, box.y + box.h / 2 + 40);
        ia.up(box.x + box.w / 2, box.y + box.h / 2 + 40);
        expect(c.anchors[0]).toEqual(tip);
        expect(proj.yOf(c.anchors[1]!.price, 'price')! - boxY).toBeCloseTo(40, 6);
    });
});

describe('DrawingInteraction body drag on a linear price scale', () => {
    it('still adds one price delta to every anchor', () => {
        const proj = projector(false);
        const tl = trend('a', 1000, 5000);
        const { ia } = interaction(proj, [tl]);
        const [a, b] = tl.anchors.map((p) => [proj.xOf(p.time), proj.yOf(p.price, 'price')!] as const);
        const px = (a![0] + b![0]) / 2;
        const py = (a![1] + b![1]) / 2;
        ia.down(px, py);
        ia.move(px, py + 40);
        ia.up(px, py + 40);
        const dp = proj.pxToPoint(px, py + 40, 'price').price - proj.pxToPoint(px, py, 'price').price;
        expect(tl.anchors.map((p) => p.price)).toEqual([1000 + dp, 5000 + dp]);
    });
});
