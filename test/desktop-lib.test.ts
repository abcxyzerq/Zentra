// @vitest-environment jsdom
import { describe, it, expect, vi } from 'vitest';
import { attrs, el } from '../desktop/lib/dom';
import { createEmitter } from '../desktop/lib/emitter';
import { readJson, writeJson } from '../desktop/lib/storage';
import { formatPrice, money } from '../desktop/lib/format';
import { plotOverlay, priceY, type Geometry } from '../desktop/trading/price-lines';
import type { RendererLayerArgs } from '../src/plugin';

describe('desktop helpers', () => {
    it('el takes a class name or properties, and skips empty text', () => {
        const a = el('span', 'tag', 'Buy', '');
        expect([a.className, a.textContent, a.childNodes.length]).toEqual(['tag', 'Buy', 1]);
        const b = el('button', { type: 'button', title: 'Close' }, el('i'));
        expect([b.type, b.title, b.firstElementChild?.tagName]).toEqual(['button', 'Close', 'I']);
        expect(attrs(el('div'), { role: 'tab', 'data-drag': '' }).outerHTML).toBe('<div role="tab" data-drag=""></div>');
    });

    it('an emitter calls every listener, even when one removes itself', () => {
        const changes = createEmitter<[number]>();
        const seen: string[] = [];
        const offA = changes.on((n) => { seen.push(`a${n}`); offA(); });
        changes.on((n) => seen.push(`b${n}`));
        changes.emit(1);
        changes.emit(2);
        expect(seen).toEqual(['a1', 'b1', 'b2']);
    });

    it('stored values round-trip, and an unreadable one reads as null', () => {
        writeJson('t-key', { a: 1 });
        expect(readJson('t-key')).toEqual({ a: 1 });
        localStorage.setItem('t-bad', '{oops');
        expect(readJson('t-bad')).toBeNull();
        expect(readJson('t-missing')).toBeNull();
    });

    it('formats prices and money with fixed decimals', () => {
        expect(formatPrice(1234.5, 3)).toBe('1,234.500');
        expect(money(-0.5)).toBe('-0.50');
    });
});

describe('plot overlay', () => {
    const args = (top = 0, height = 100): RendererLayerArgs => ({
        coords: { width: 300, priceToY: (p: number) => 100 - p },
        scale: {},
        bounds: { top, height },
    }) as unknown as RendererLayerArgs;

    it('joins the plot on the first frame, paints on frames and repaints, and stops on destroy', () => {
        const repaints = createEmitter();
        const paint = vi.fn();
        const { overlay, layer } = plotOverlay('ov', repaints, paint);
        const plot = document.createElement('div');
        const canvas = plot.appendChild(document.createElement('canvas'));
        layer.mount(canvas);
        repaints.emit();
        layer.render(args());
        expect(overlay.root.parentElement).toBe(plot);
        expect(overlay.geo?.bounds).toEqual({ top: 0, height: 100 });
        repaints.emit();
        expect(paint).toHaveBeenCalledTimes(3);
        layer.destroy?.();
        repaints.emit();
        expect(paint).toHaveBeenCalledTimes(3);
        expect(overlay.root.isConnected).toBe(false);
    });

    it('skips repaints while its chart is hidden, and paints again on the chart frame that shows it', () => {
        const repaints = createEmitter();
        const paint = vi.fn();
        const { layer } = plotOverlay('ov', repaints, paint);
        const plot = document.createElement('div');
        const canvas = plot.appendChild(document.createElement('canvas'));
        layer.mount(canvas);
        canvas.width = 0; // a chart in a hidden tab sizes its layer canvases to nothing
        canvas.height = 0;
        for (let i = 0; i < 5; i++) repaints.emit(); // account updates while the tab is hidden
        expect(paint).not.toHaveBeenCalled();
        canvas.width = 600; // the tab comes to the front: its chart sizes up and paints a frame
        canvas.height = 400;
        layer.render(args());
        expect(paint).toHaveBeenCalledTimes(1);
        repaints.emit();
        expect(paint).toHaveBeenCalledTimes(2);
    });

    it('places a price inside the plot, and nothing outside it', () => {
        const geo = args(10, 50) as unknown as Geometry;
        expect(priceY(geo, 60)).toBe(40);
        expect(priceY(geo, 95)).toBeNull(); // y 5, above the plot
        expect(priceY(geo, 0)).toBeNull();
        expect(priceY(null, 60)).toBeNull();
    });
});
