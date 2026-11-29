// The chart's indicator text size scales the text indicators draw: labels, box text and tables.
import { describe, it, expect } from 'vitest';
import { NativeRenderer } from '../src/renderers/native/NativeRenderer';
import { resolveAnimations } from '../src/core/options';
import { DrawingSceneRenderer, EMPTY_DRAWING_SET } from '../src/renderers/shared/DrawingSceneRenderer';
import { paintTable } from '../src/renderers/shared/TableCanvasRenderer';
import type { DrawingLabel, DrawingTable } from '../src/core/model/drawings';
import type { VelaTheme } from '../src/core/options';

const theme = { fontFamily: 'sans-serif', textColor: '#ddd' } as VelaTheme;

/** A 2D context that records the font of every text it fills. */
function fontsCtx() {
    const fonts: string[] = [];
    let font = '';
    const noop = () => {};
    const ctx = new Proxy(
        {
            set font(v: string) {
                font = v;
            },
            get font() {
                return font;
            },
            fillText: () => fonts.push(font),
            measureText: () => ({ width: 10 }),
        } as Record<string, unknown>,
        { get: (t, k) => (k in t ? t[k as string] : noop), set: (t, k, v) => ((t[k as string] = v), true) },
    );
    return { ctx: ctx as unknown as CanvasRenderingContext2D, fonts };
}

const label: DrawingLabel = { id: 'l', paneId: 'price', xloc: 'bar_index', x: 10, y: 10, yloc: 'price', text: 'SMT', style: 'label_down', noFill: true, size: 'small', textAlign: 'center', fontFamily: 'default' };

describe('indicator text size', () => {
    it('scales label text', () => {
        const paint = (textScale?: number) => {
            const scene = new DrawingSceneRenderer({ timeToLogical: (ms) => ms, barAt: () => null, theme, ...(textScale ? { textScale } : {}) }, { ...EMPTY_DRAWING_SET, labels: [label] });
            const rec = fontsCtx();
            scene.render(rec.ctx, 400, 400, (l) => l, (p) => p);
            return rec.fonts;
        };
        expect(paint()).toEqual(['12px sans-serif']);
        expect(paint(0.75)).toEqual(['9px sans-serif']);
    });

    it('scales table text', () => {
        const table = {
            id: 't', paneId: 'price', position: 'top_right', columns: 1, rows: 1, frameWidth: 0, borderWidth: 0,
            cells: [[{ text: 'Asia', textSize: 'normal', hAlign: 'center', vAlign: 'center' }]],
            merges: [],
        } as unknown as DrawingTable;
        const rec = fontsCtx();
        paintTable(rec.ctx, table, { paneHeight: 400, plotWidth: 400, theme, textScale: 0.75 }, []);
        expect(rec.fonts[rec.fonts.length - 1]).toMatch(/^10px /);
    });

    it('starts from the host option and travels in the chart config, kept to 50–200%', () => {
        const display = { currentPriceLine: true, logScale: false, nativeBackend: 'canvas2d' as const, ...resolveAnimations(false), glow: 0, upColor: '#0f0', downColor: '#f00', priceStyle: 'candles' };
        expect(new NativeRenderer(display).getConfig().layout.indicatorTextSize).toBe(100);
        const r = new NativeRenderer({ ...display, indicatorTextSize: 75 });
        expect(r.getConfig().layout.indicatorTextSize).toBe(75);
        r.applyConfig({ layout: { indicatorTextSize: 120 } });
        expect(r.getConfig().layout.indicatorTextSize).toBe(120);
        r.applyConfig({ layout: { indicatorTextSize: 10 } });
        expect(r.getConfig().layout.indicatorTextSize).toBe(50);
        // A saved config from before the setting keeps the host's size.
        const old = new NativeRenderer({ ...display, indicatorTextSize: 75 });
        old.applyConfig({ layout: { fontSize: 12 } });
        expect(old.getConfig().layout.indicatorTextSize).toBe(75);
    });
});
