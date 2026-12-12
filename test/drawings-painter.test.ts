import { describe, it, expect } from 'vitest';
import { DrawingPainter } from '../src/renderers/native/drawings/DrawingPainter';
import { sliceKeyFor } from '../src/renderers/native/drawings/UserDrawingController';
import { createDrawing, type Box, type DrawingStyle, type Projector } from '../src/core/drawings';
import type { VelaTheme } from '../src/core/options';

/** Linear projector: x = time, y = 100 − price, single pane 'price'. */
function fakeProjector(): Projector {
    return {
        xOf: (t) => t,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
        paneIdAtY: () => 'price',
        width: 200,
        height: 100,
    };
}

/** A canvas context that counts `arc()` calls (each selection handle is one arc) and `lineTo()`
 *  ones (a painted line body — handles are arcs only). */
function recordingCtx() {
    let arcs = 0;
    let lines = 0;
    let strokes = 0;
    let start: [number, number] | null = null;
    const segments: Array<[number, number, number, number]> = [];
    const rects: Array<[number, number, number, number]> = [];
    const texts: Array<[string, number, number]> = [];
    const ctx = {
        globalAlpha: 1,
        setTransform() {},
        clearRect() {},
        beginPath() {},
        closePath() {},
        moveTo(x: number, y: number) { start = [x, y]; },
        lineTo(x: number, y: number) {
            lines += 1;
            if (start) segments.push([start[0], start[1], x, y]);
            start = null;
        },
        arcTo() {},
        stroke() { strokes += 1; },
        fill() {},
        setLineDash() {},
        arc() {
            arcs += 1;
        },
        fillRect(x: number, y: number, w: number, h: number) { rects.push([x, y, w, h]); },
        strokeRect(x: number, y: number, w: number, h: number) { rects.push([x, y, w, h]); },
        save() {},
        restore() {},
        translate() {},
        rotate() {},
        fillText(text: string, x: number, y: number) { texts.push([text, x, y]); },
        strokeText() {},
        measureText: () => ({ width: 0 }),
        lineCap: 'butt',
        lineJoin: 'miter',
    };
    return { ctx: ctx as unknown as CanvasRenderingContext2D, arcs: () => arcs, lines: () => lines, strokes: () => strokes, segments: () => segments, rects: () => rects, texts: () => texts };
}

const theme = { textColor: '#fff', fontFamily: 'sans-serif' } as unknown as VelaTheme;
const hline = (id: string, price: number) => createDrawing('hline', { id, paneId: 'price', anchors: [{ time: 10, price }] })!;

describe('DrawingPainter horizontal-line price label', () => {
    it('paints the price tag by default and hides it when disabled', () => {
        const d = hline('h', 30);
        const visible = recordingCtx();
        new DrawingPainter().paintAll(visible.ctx, [d], fakeProjector(), theme);
        expect(visible.texts()).toHaveLength(1);
        expect(visible.rects().some(([, top, , height]) => top === 61 && height === 18)).toBe(true);

        d.applySettings({ showPriceLabel: false });
        const hidden = recordingCtx();
        new DrawingPainter().paintAll(hidden.ctx, [d], fakeProjector(), theme);
        expect(hidden.texts()).toHaveLength(0);
    });
});

describe('DrawingPainter vertical-line time label', () => {
    it('paints the anchor time by default and hides it when disabled', () => {
        const d = createDrawing('vline', { id: 'v', paneId: 'price', anchors: [{ time: Date.UTC(2026, 10, 8, 21, 20), price: 30 }] })!;
        const proj = { ...fakeProjector(), xOf: () => 50, timeZone: 'UTC', barIntervalMs: 300_000 };
        const visible = recordingCtx();
        new DrawingPainter().paintAll(visible.ctx, [d], proj, theme);
        expect(visible.texts()).toEqual([["Sun 8 Nov '26 21:20", 50, 91]]);
        expect(visible.rects().some(([, top, , height]) => top === 82 && height === 18)).toBe(true);

        d.applySettings({ showTimeLabel: false });
        const hidden = recordingCtx();
        new DrawingPainter().paintAll(hidden.ctx, [d], proj, theme);
        expect(hidden.texts()).toHaveLength(0);
    });
});

describe('DrawingPainter Gann Box labels', () => {
    it('paints the default price/time labels on both configured edges', () => {
        const d = createDrawing('gannbox', { id: 'g', paneId: 'price', anchors: [{ time: 10, price: 40 }, { time: 30, price: 60 }] })!;
        const { ctx, texts } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        expect(texts().map(([text]) => text)).toHaveLength(14); // 5 price + 2 time levels, each labelled twice
        expect(texts().map(([text]) => text)).toContain('0.25');
    });
});

describe('DrawingPainter.paintAll handle highlighting', () => {
    it('paints handles for every selected id', () => {
        const drawings = [hline('a', 30), hline('b', 50)];
        const { ctx, arcs } = recordingCtx();
        new DrawingPainter().paintAll(ctx, drawings, fakeProjector(), theme, { selected: new Set(['a', 'b']) });
        expect(arcs()).toBe(2); // one handle per selected hline
    });

    it('paints handles for the hovered and dragged drawings too', () => {
        const drawings = [hline('a', 30), hline('b', 50)];
        const { ctx, arcs } = recordingCtx();
        new DrawingPainter().paintAll(ctx, drawings, fakeProjector(), theme, { hovered: 'a', dragged: 'b' });
        expect(arcs()).toBe(2);
    });

    it('paints no handles when nothing is targeted', () => {
        const drawings = [hline('a', 30), hline('b', 50)];
        const { ctx, arcs } = recordingCtx();
        new DrawingPainter().paintAll(ctx, drawings, fakeProjector(), theme);
        expect(arcs()).toBe(0);
    });

    // Drawings interleaved into the series stack paint their bodies on the backend-composited
    // layers, but their handles have to come back to the top canvas — buried under the candles
    // they'd be unusable.
    it('paintHighlights draws handles alone, for the highlighted ones only', () => {
        const drawings = [hline('a', 30), hline('b', 50)];
        const { ctx, arcs, lines } = recordingCtx();
        new DrawingPainter().paintHighlights(ctx, drawings, fakeProjector(), theme, new Set(['b']));
        expect(arcs()).toBe(1); // b's handle …
        expect(lines()).toBe(0); // … and neither body
    });
});

describe('DrawingPainter rectangles', () => {
    it('paints a dashed midpoint line across the rectangle by default', () => {
        const d = createDrawing('box', {
            id: 'box', paneId: 'price',
            anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }],
        })!;
        const { ctx, segments } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        expect(segments()).toContainEqual([10, 70, 50, 70]);
    });

    it('extends the painted box only to the enabled chart edges', () => {
        const d = createDrawing('box', {
            id: 'box', paneId: 'price',
            anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }],
            props: { midline: false },
        })!;
        d.style = { ...d.style, extendLeft: true };
        const { ctx, segments, rects } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        expect(segments()).toHaveLength(0);
        expect(rects()).toContainEqual([0, 50, 50, 40]);
        expect(d.bounds(fakeProjector())?.x).toBe(0);
    });
});

describe('DrawingPainter rectangle middle line and handles', () => {
    const box = (props: Record<string, unknown> = {}) =>
        createDrawing('box', { id: 'box', paneId: 'price', anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }], props })!;

    it('strokes the middle line in its own color and dash, even with the border hidden', () => {
        const d = box({ midColor: '#ff0000', midStyle: 'dotted' });
        d.style = { ...d.style, lineColor: 'rgba(0,0,0,0)' };
        const strokes: Array<{ color: unknown; dash: number[] }> = [];
        const { ctx } = recordingCtx();
        let dash: number[] = [];
        Object.assign(ctx, {
            setLineDash: (v: number[]) => (dash = v),
            stroke() {
                strokes.push({ color: (ctx as { strokeStyle?: unknown }).strokeStyle, dash });
            },
        });
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        const mid = strokes.find((st) => st.color === '#ff0000');
        expect(mid).toBeDefined();
        expect(mid!.dash.length).toBeGreaterThan(0);
    });

    it('strokes the middle line at its own width, a hairline under a thick border', () => {
        const widths = (d: Box) => {
            const out: Array<{ color: unknown; width: unknown }> = [];
            const { ctx } = recordingCtx();
            Object.assign(ctx, { stroke: () => out.push({ color: (ctx as { strokeStyle?: unknown }).strokeStyle, width: (ctx as { lineWidth?: unknown }).lineWidth }) });
            new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
            return out.find((s) => s.color === '#ff0000')?.width;
        };
        const d = box({ midColor: '#ff0000' }) as Box;
        d.style = { ...d.style, lineWidth: 3 };
        expect(d.midWidth).toBe(1);
        expect(widths(d)).toBe(1);
        const thick = createDrawing('box', { ...d.serialize(), props: { ...d.serialize().props, midWidth: 3 } }) as Box;
        expect(thick.midWidth).toBe(3);
        expect(widths(thick)).toBe(3);
    });

    describe('a centered label', () => {
        const labelled = (top: number, bottom: number, right = 50) =>
            createDrawing('box', { id: 'box', paneId: 'price', anchors: [{ time: 10, price: top }, { time: right, price: bottom }], text: { value: 'Zentra test', size: 'normal' } })!;
        const paint = (d: Box) => {
            const rec = recordingCtx();
            // 7 px a letter, letters 10 px tall.
            Object.assign(rec.ctx, { measureText: (s: string) => ({ width: 7 * s.length, actualBoundingBoxAscent: 10 }), rect() {}, clip() {} });
            new DrawingPainter().paintAll(rec.ctx, [d], fakeProjector(), theme);
            return rec;
        };

        it('wraps to the box, breaks a word too wide for it, and keeps only the lines that fit', () => {
            // 40 px wide (30 inside the padding), 40 px tall: room for two 20 px lines.
            const { texts } = paint(labelled(50, 10) as Box);
            expect(texts().map((t) => t[0])).toEqual(['Zent', 'ra']);
        });

        it('centers the letters, not the font box, on the middle line', () => {
            const { texts } = paint(labelled(50, 10, 200) as Box);
            expect(texts()).toEqual([['Zentra test', 105, 75]]); // middle 70, half the 10 px letters below
        });

        it('hides the label in a box lower than a line, and the middle line runs unbroken', () => {
            const { texts, segments } = paint(labelled(20, 10) as Box);
            expect(texts()).toHaveLength(0);
            expect(segments()).toContainEqual([10, 85, 50, 85]);
        });

        it('keeps the text as written in a box narrower than one letter', () => {
            const { texts } = paint(labelled(50, 10, 20) as Box);
            expect(texts().map((t) => t[0])).toEqual(['Zentra test']);
        });
    });

    it('keeps the border color for a box saved before the middle line had its own', () => {
        const d = createDrawing('box', { paneId: 'price', style: { lineColor: '#123456', lineWidth: 2, lineStyle: 'solid' }, props: { midline: true } }) as Box;
        expect(d.midColor).toBe('#123456');
        expect(d.midStyle).toBe('dashed');
        const back = createDrawing('box', d.serialize()) as Box;
        expect([back.midColor, back.midStyle]).toEqual(['#123456', 'dashed']);
    });

    it('draws round corner handles and rounded-square edge handles', () => {
        const { ctx, arcs } = recordingCtx();
        new DrawingPainter().paintHighlights(ctx, [box()], fakeProjector(), theme, new Set(['box']));
        expect(arcs()).toBe(4); // the four corners; the four edge midpoints are squares
    });
});

describe('DrawingPainter path endpoints', () => {
    const make = (style: Partial<DrawingStyle> = {}) => {
        const path = createDrawing('path', {
            paneId: 'price',
            anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }, { time: 80, price: 20 }],
        })!;
        path.style = { ...path.style, ...style };
        return path;
    };

    it('paints the default end arrow and honors each endpoint setting', () => {
        const painter = new DrawingPainter();
        const defaultPath = recordingCtx();
        painter.paintAll(defaultPath.ctx, [make()], fakeProjector(), theme);
        expect(defaultPath.lines()).toBe(4); // two path segments + the end arrowhead

        const startOnly = recordingCtx();
        painter.paintAll(startOnly.ctx, [make({ arrowLeft: true, arrowRight: false })], fakeProjector(), theme);
        expect(startOnly.lines()).toBe(4); // two path segments + the start arrowhead

        const noArrows = recordingCtx();
        painter.paintAll(noArrows.ctx, [make({ arrowLeft: false, arrowRight: false })], fakeProjector(), theme);
        expect(noArrows.lines()).toBe(2);
    });
});

describe('DrawingPainter Brush', () => {
    it('paints sampled points as one rounded stroke and shows endpoint handles', () => {
        const d = createDrawing('freehand', {
            id: 'brush', paneId: 'price',
            anchors: [{ time: 10, price: 10 }, { time: 50, price: 50 }, { time: 80, price: 20 }],
        })!;
        const plain = recordingCtx();
        new DrawingPainter().paintAll(plain.ctx, [d], fakeProjector(), theme);
        expect(plain.lines()).toBe(2);
        expect(plain.strokes()).toBe(1);
        expect((plain.ctx as unknown as { lineCap: string }).lineCap).toBe('round');
        expect((plain.ctx as unknown as { lineJoin: string }).lineJoin).toBe('round');

        const selected = recordingCtx();
        new DrawingPainter().paintAll(selected.ctx, [d], fakeProjector(), theme, { selected: new Set(['brush']) });
        expect(selected.arcs()).toBe(2);
    });
});

describe('DrawingPainter Price Label', () => {
    it('renders numeric TradingView text sizes through the shared painter', () => {
        const d = createDrawing('pricelabel', {
            paneId: 'price',
            anchors: [{ time: 10, price: 50 }],
            text: { value: '', size: '18', hAlign: 'left', vAlign: 'center' },
        })!;
        const { ctx } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        expect((ctx as unknown as { font: string }).font).toContain('18px');
    });
});

describe('DrawingPainter text alignment', () => {
    type Align = { hAlign: 'left' | 'center' | 'right'; vAlign: 'top' | 'center' | 'bottom' };
    /** Paint one drawing; returns its label's (x, top), the text alignment and the even-odd clips. */
    function paintLabel(type: 'trendline' | 'box', anchors: Array<{ time: number; price: number }>, align: Align, extra: Record<string, unknown> = {}) {
        const d = createDrawing(type, { id: 'd', paneId: 'price', anchors, text: { value: 'label', size: 'normal', ...align } })!;
        d.applySettings(extra);
        const rec = recordingCtx();
        let clips = 0;
        const ctx = rec.ctx as unknown as Record<string, unknown>;
        ctx.rect = () => {};
        ctx.clip = (rule?: string) => { if (rule === 'evenodd') clips += 1; };
        ctx.measureText = () => ({ width: 30 });
        new DrawingPainter().paintAll(rec.ctx, [d], fakeProjector(), theme);
        const [, x, top] = rec.texts().find(([t]) => t === 'label')!;
        return { x, top, align: (rec.ctx as unknown as { textAlign: string }).textAlign, clips };
    }
    // A flat trend line from x 20 to x 120 at y 50: the label frame is centered on x 70.
    const flat = [{ time: 20, price: 50 }, { time: 120, price: 50 }];

    it('starts a trend line label at its left end and finishes it at its right end', () => {
        expect(paintLabel('trendline', flat, { hAlign: 'left', vAlign: 'top' })).toMatchObject({ x: -45, align: 'left' });
        expect(paintLabel('trendline', flat, { hAlign: 'right', vAlign: 'top' })).toMatchObject({ x: 45, align: 'right' });
        expect(paintLabel('trendline', flat, { hAlign: 'center', vAlign: 'top' })).toMatchObject({ x: 0, align: 'center' });
    });

    it('breaks a trend line only around a label set into it', () => {
        const over = paintLabel('trendline', flat, { hAlign: 'center', vAlign: 'top' });
        const into = paintLabel('trendline', flat, { hAlign: 'center', vAlign: 'center' });
        const under = paintLabel('trendline', flat, { hAlign: 'center', vAlign: 'bottom' });
        expect(over.top).toBeLessThan(0);
        expect(under.top).toBeGreaterThan(0);
        expect([over.clips, into.clips, under.clips]).toEqual([0, 1, 0]);
    });

    it('sets a box label over it, inside it on the midline, or under it', () => {
        // Box from y 20 (top) to y 60 (bottom), x 10..110.
        const box = [{ time: 10, price: 80 }, { time: 110, price: 40 }];
        const over = paintLabel('box', box, { hAlign: 'right', vAlign: 'top' });
        const inside = paintLabel('box', box, { hAlign: 'right', vAlign: 'center' });
        const under = paintLabel('box', box, { hAlign: 'left', vAlign: 'bottom' });
        expect(over).toMatchObject({ x: 110, align: 'right', clips: 0 });
        expect(over.top).toBeLessThan(20);
        expect(inside).toMatchObject({ x: 105, align: 'right', clips: 1 });
        // Inside, the letters center on the midline at 40: their baseline sits just under it.
        expect(inside.top).toBeGreaterThan(40);
        expect(inside.top).toBeLessThan(50);
        expect(under).toMatchObject({ x: 10, align: 'left' });
        expect(under.top).toBeGreaterThan(60);
        expect(paintLabel('box', box, { hAlign: 'center', vAlign: 'center' }, { midline: false }).clips).toBe(0);
    });
});

describe('sliceKeyFor — which interleave layer a drawing paints on', () => {
    // Boundaries: an indicator at -2, the candles at 0, a raised indicator at 5.
    const bounds = [-2, 0, 5];

    it('a drawing over every boundary stays on the top canvas', () => {
        expect(sliceKeyFor(6, bounds)).toBeNull();
        expect(sliceKeyFor(9, [])).toBeNull();
    });

    it('slots a drawing under the first series at-or-above its z', () => {
        expect(sliceKeyFor(1, bounds)).toBe(5); // between the candles and the raised indicator
        expect(sliceKeyFor(-1, bounds)).toBe(0); // under the candles, over the back indicator
        expect(sliceKeyFor(-9, bounds)).toBe(-2); // under everything
    });

    it('a tie paints under the series carrying that z', () => {
        expect(sliceKeyFor(0, bounds)).toBe(0);
        expect(sliceKeyFor(5, bounds)).toBe(5);
    });
});

describe('DrawingPainter.paintAll muted label', () => {
    /** A ctx that records the strings passed to `fillText`. */
    function textCountingCtx() {
        const base = recordingCtx();
        const texts: string[] = [];
        (base.ctx as unknown as Record<string, unknown>).fillText = (s: string) => { texts.push(s); };
        return { ctx: base.ctx, texts: () => texts };
    }

    const label = (id: string) => createDrawing('text', { id, paneId: 'price', anchors: [{ time: 10, price: 50 }], text: { value: 'Buy zone', size: 'normal', hAlign: 'left', vAlign: 'top' } })!;

    it('paints a text label normally', () => {
        const { ctx, texts } = textCountingCtx();
        new DrawingPainter().paintAll(ctx, [label('a')], fakeProjector(), theme);
        expect(texts()).toEqual(['Buy zone']);
    });

    it('leaves the muted label to its inline editor (and only that one)', () => {
        const { ctx, texts } = textCountingCtx();
        new DrawingPainter().paintAll(ctx, [label('a'), label('b')], fakeProjector(), theme, { mutedLabel: 'a' });
        expect(texts()).toEqual(['Buy zone']); // 'b' still painted, 'a' muted
    });

    it('hides the muted label\u2019s drag handle too (typing, not dragging)', () => {
        const { ctx, arcs } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [label('a')], fakeProjector(), theme, { selected: new Set(['a']), mutedLabel: 'a' });
        expect(arcs()).toBe(0);
    });
});

describe('DrawingPainter.paintAll text label frame', () => {
    /** A ctx that records the stroke color of every `stroke()` (the frame is the only stroke here). */
    function strokeRecordingCtx() {
        const base = recordingCtx();
        const strokes: string[] = [];
        const ctx = base.ctx as unknown as Record<string, unknown>;
        ctx.strokeStyle = '';
        ctx.stroke = () => { strokes.push(String(ctx.strokeStyle)); };
        return { ctx: base.ctx, strokes: () => strokes };
    }

    const label = (id: string) => createDrawing('text', { id, paneId: 'price', anchors: [{ time: 10, price: 50 }], text: { value: 'Buy zone', size: 'normal', hAlign: 'left', vAlign: 'top' } })!;
    const frame = (targets: { selected?: ReadonlySet<string>; hovered?: string | null }): string[] => {
        const { ctx, strokes } = strokeRecordingCtx();
        new DrawingPainter().paintAll(ctx, [label('a')], fakeProjector(), theme, targets);
        // Targeting also paints the handle (a hex-colored border); the frame is the themed rgba stroke.
        return strokes().filter((s) => s.startsWith('rgba('));
    };

    it('frames a selected text label, and a hovered one more faintly', () => {
        const selected = frame({ selected: new Set(['a']) });
        const hovered = frame({ hovered: 'a' });
        expect(selected).toHaveLength(1);
        expect(hovered).toHaveLength(1);
        expect(selected[0]).toContain('0.3'); // firm once clicked
        expect(hovered[0]).toContain('0.12'); // a hint under the cursor
    });

    it('leaves an untargeted label unframed', () => {
        expect(frame({})).toEqual([]);
        expect(frame({ selected: new Set(['other']), hovered: 'other' })).toEqual([]);
    });
});

describe('DrawingPainter.paintAll pane separation', () => {
    /** fakeProjector + paneRect: 'price' is a live 100px pane; 'hidden' is zero-height. */
    function paneAwareProjector(): Projector {
        return {
            ...fakeProjector(),
            paneRect: (paneId) => (paneId === 'price' ? { top: 0, height: 100 } : paneId === 'hidden' ? { top: 100, height: 0 } : null),
        };
    }

    /** A ctx that additionally counts `clip()` and `stroke()` calls. */
    function clipCountingCtx() {
        const base = recordingCtx();
        let clips = 0;
        let strokes = 0;
        const ctx = base.ctx as unknown as Record<string, unknown>;
        ctx.clip = () => { clips += 1; };
        ctx.rect = () => {};
        const origStroke = ctx.stroke as () => void;
        ctx.stroke = () => { strokes += 1; origStroke(); };
        return { ctx: base.ctx, arcs: base.arcs, clips: () => clips, strokes: () => strokes };
    }

    it('clips each drawing to its pane rect', () => {
        const drawings = [hline('a', 30), hline('b', 50)];
        const { ctx, clips } = clipCountingCtx();
        new DrawingPainter().paintAll(ctx, drawings, paneAwareProjector(), theme);
        expect(clips()).toBe(2); // one clip per painted drawing
    });

    it('skips drawings on a hidden (zero-height) pane entirely — body and handles', () => {
        const onHidden = createDrawing('hline', { id: 'h', paneId: 'hidden', anchors: [{ time: 10, price: 30 }] })!;
        const { ctx, arcs, strokes } = clipCountingCtx();
        new DrawingPainter().paintAll(ctx, [onHidden], paneAwareProjector(), theme, { selected: new Set(['h']) });
        expect(strokes()).toBe(0); // nothing painted
        expect(arcs()).toBe(0); // no handles either
    });

    it('paints unclipped when the projector exposes no pane geometry (back-compat)', () => {
        const drawings = [hline('a', 30)];
        const { ctx, clips, strokes } = clipCountingCtx();
        new DrawingPainter().paintAll(ctx, drawings, fakeProjector(), theme);
        expect(clips()).toBe(0);
        expect(strokes()).toBeGreaterThan(0);
    });
});

describe('DrawingPainter trendline label follows the line', () => {
    it('rotates the label to the upright segment angle', () => {
        const d = createDrawing('trendline', {
            id: 't',
            paneId: 'price',
            anchors: [
                { time: 0, price: 0 },
                { time: 50, price: 50 },
            ],
            text: { value: 'zone', size: 'normal', hAlign: 'center', vAlign: 'top' },
        })!;
        const { ctx } = recordingCtx();
        const angles: number[] = [];
        (ctx as unknown as Record<string, unknown>).rotate = (a: number) => {
            angles.push(a);
        };
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        expect(angles).toHaveLength(1);
        // projector y = 100 − price: (0,100) → (50,50) is up-right → −π/4
        expect(angles[0]).toBeCloseTo(-Math.PI / 4);
    });

    it("keeps the label readable where a line crosses it with a halo in the chart's background", () => {
        const d = createDrawing('trendline', {
            id: 't',
            paneId: 'price',
            anchors: [
                { time: 0, price: 0 },
                { time: 50, price: 50 },
            ],
            text: { value: 'zone', size: 'normal', hAlign: 'center', vAlign: 'top' },
        })!;
        const { ctx } = recordingCtx();
        const halos: string[] = [];
        (ctx as unknown as Record<string, unknown>).strokeText = function (this: CanvasRenderingContext2D) {
            halos.push(String(this.strokeStyle));
        };
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), { ...theme, background: '#101010' } as VelaTheme);
        expect(halos).toEqual(['#101010']);
    });

    it('does not rotate a flat text annotation', () => {
        const d = createDrawing('text', {
            id: 'a',
            paneId: 'price',
            anchors: [{ time: 10, price: 50 }],
            text: { value: 'note', size: 'normal', hAlign: 'left', vAlign: 'top' },
        })!;
        const { ctx } = recordingCtx();
        let rotated = 0;
        (ctx as unknown as Record<string, unknown>).rotate = () => {
            rotated += 1;
        };
        new DrawingPainter().paintAll(ctx, [d], fakeProjector(), theme);
        expect(rotated).toBe(0);
    });
});


describe('DrawingPainter ArrowMark label layout', () => {
    function textPositionRecordingCtx() {
        const base = recordingCtx();
        const calls: Array<{
            text: string;
            x: number;
            y: number;
            align: CanvasTextAlign;
        }> = [];
        const ctx = base.ctx as unknown as Record<string, unknown>;

        ctx.fillText = (text: string, x: number, y: number) => {
            calls.push({
                text,
                x,
                y,
                align: ctx.textAlign as CanvasTextAlign,
            });
        };

        return { ctx: base.ctx, calls: () => calls };
    }

    const arrow = (type: 'arrowmarkup' | 'arrowmarkdown', value = '23') =>
        createDrawing(type, {
            id: type,
            paneId: 'price',
            anchors: [{ time: 10, price: 50 }],
            text: { value, size: 'normal', hAlign: 'left', vAlign: 'top' },
        })!;

    it('centers an up-arrow label below the glyph', () => {
        const { ctx, calls } = textPositionRecordingCtx();

        new DrawingPainter().paintAll(ctx, [arrow('arrowmarkup')], fakeProjector(), theme);

        expect(calls()).toEqual([
            { text: '23', x: 10, y: 76, align: 'center' },
        ]);
    });

    it('centers a down-arrow label above the glyph', () => {
        const { ctx, calls } = textPositionRecordingCtx();

        new DrawingPainter().paintAll(ctx, [arrow('arrowmarkdown')], fakeProjector(), theme);

        expect(calls()).toHaveLength(1);

        const label = calls()[0]!;
        expect(label).toMatchObject({
            text: '23',
            x: 10,
            align: 'center',
        });

        expect(label.y).toBeLessThan(24);
    });

    it('keeps multiline down-arrow labels above the glyph', () => {
        const { ctx, calls } = textPositionRecordingCtx();

        new DrawingPainter().paintAll(
            ctx,
            [arrow('arrowmarkdown', 'First line\nSecond line')],
            fakeProjector(),
            theme,
        );

        expect(calls()).toHaveLength(2);
        expect(calls().map(({ text }) => text)).toEqual([
            'First line',
            'Second line',
        ]);

        for (const label of calls()) {
            expect(label.x).toBe(10);
            expect(label.align).toBe('center');
            expect(label.y).toBeLessThan(24);
        }

        expect(calls()[1]!.y).toBeGreaterThan(calls()[0]!.y);
    });
});

describe('DrawingPainter positions', () => {
    const position = (type: 'position' | 'shortposition') =>
        createDrawing(type, {
            id: 'p',
            paneId: 'price',
            anchors: type === 'position'
                ? [{ time: 10, price: 50 }, { time: 60, price: 40 }, { time: 60, price: 70 }]
                : [{ time: 10, price: 50 }, { time: 60, price: 60 }, { time: 60, price: 30 }],
            props: { tick: 0.5 },
        })!;

    it('unselected: two flat zones and the entry line — no handles, no labels', () => {
        const { ctx, rects, texts, arcs, segments } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [position('position')], fakeProjector(), theme);
        expect(rects()).toContainEqual([10, 30, 50, 20]); // profit zone: entry (y 50) up to the target (y 30)
        expect(rects()).toContainEqual([10, 50, 50, 10]); // loss zone: entry down to the stop (y 60)
        expect(segments()).toContainEqual([10, 50, 60, 50]); // the entry line
        expect(texts()).toHaveLength(0);
        expect(arcs()).toBe(0);
    });

    it('a Short stacks the same zones the other way round', () => {
        const { ctx, rects } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [position('shortposition')], fakeProjector(), theme);
        expect(rects()).toContainEqual([10, 50, 50, 20]); // profit zone below the entry (target 30 → y 70)
        expect(rects()).toContainEqual([10, 40, 50, 10]); // loss zone above it
    });

    it('selected: the move circle, three squares, and the TP, SL and R:R labels', () => {
        const { ctx, texts, arcs } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [position('position')], fakeProjector(), theme, { selected: new Set(['p']) });
        expect(arcs()).toBeGreaterThanOrEqual(1);
        expect(texts().map((t) => t[0].split(':')[0])).toEqual(['Target', 'Stop', 'Open PnL', 'Risk/reward ratio']);
        const [tp, sl, trade, rr] = texts();
        expect(tp![2]).toBeLessThan(30); // TP label above its edge (y 30) for a Long
        expect(sl![2]).toBeGreaterThan(60); // SL label below its edge
        expect(trade![2]).toBeGreaterThan(50); // the trade's lines sit just under the entry, in the stop zone
        expect(rr![2]).toBeGreaterThan(trade![2]);
    });

    it('hovering shows the handles and stats; always-on stats show without handles', () => {
        const hovered = recordingCtx();
        new DrawingPainter().paintAll(hovered.ctx, [position('position')], fakeProjector(), theme, { hovered: 'p' });
        expect(hovered.texts()).toHaveLength(4);
        expect(hovered.arcs()).toBeGreaterThanOrEqual(1); // the entry circle
        const idle = recordingCtx();
        new DrawingPainter().paintAll(idle.ctx, [position('position')], fakeProjector(), theme);
        expect(idle.texts()).toHaveLength(0);
        const d = position('position');
        d.applySettings({ alwaysShowStats: true });
        const always = recordingCtx();
        new DrawingPainter().paintAll(always.ctx, [d], fakeProjector(), theme);
        expect(always.texts()).toHaveLength(4);
        expect(always.arcs()).toBe(0);
    });

    it('a trade filled on the forming bar shows at once, across that bar', () => {
        // Only one bar so far, at the entry's time: it holds the entry and closes above it.
        const proj: Projector = { ...fakeProjector(), barIntervalMs: 10, barsInRange: () => [{ time: 10, open: 48, high: 56, low: 47, close: 55 }] };
        const { ctx, rects, segments } = recordingCtx();
        new DrawingPainter().paintAll(ctx, [position('position')], proj, theme);
        expect(rects()).toContainEqual([10, 45, 5, 5]); // the deeper profit shade: half a bar right of the entry's bar (left half is outside the position), up to the close
        expect(segments()).toContainEqual([10, 50, 15, 45]); // the dashed path from the entry to the live close
    });
});
