import type { RendererLayerArgs, RendererLayerInstance } from '../../src/plugin';
import { el } from '../lib/dom';
import type { Emitter } from '../lib/emitter';

// What the trade lines and the ticket lines share: their colors, and a layer whose content is
// DOM over the plot instead of canvas pixels, so its tags take clicks and drags.

export const SL_COLOR = '#ff9800';
// Fixed, not the theme's up/down tokens: those follow the candle colors, which may be black or white.
export const TP_COLOR = '#089981';
export const SELL_COLOR = '#f23645';

/** The geometry the chart last painted with. */
export interface Geometry {
    coords: RendererLayerArgs['coords'];
    scale: RendererLayerArgs['scale'];
    bounds: RendererLayerArgs['bounds'];
}

/** One chart's overlay: the layer canvas it belongs to, its root element, and the latest geometry. */
export interface PlotOverlay {
    canvas: HTMLCanvasElement | null;
    readonly root: HTMLElement;
    geo: Geometry | null;
}

/** A price's y in the plot, or null when it is not a price or falls outside the plot. */
export function priceY(geo: Geometry | null, price: number): number | null {
    if (!geo || !(price > 0)) return null;
    const y = geo.coords.priceToY(price, geo.scale, geo.bounds);
    return y >= geo.bounds.top && y <= geo.bounds.top + geo.bounds.height ? y : null;
}

/**
 * A renderer layer that keeps `overlay.root` over the plot. `paint` runs on every chart frame
 * and whenever `repaints` emits while the chart is on screen; a repaint uses the geometry the
 * chart last painted with, without making the chart paint again.
 */
export function plotOverlay(className: string, repaints: Emitter, paint: () => void): { overlay: PlotOverlay; layer: RendererLayerInstance } {
    const overlay: PlotOverlay = { canvas: null, root: el('div', className), geo: null };
    let off = (): void => {};
    const layer: RendererLayerInstance = {
        mount(canvas) {
            overlay.canvas = canvas;
            // A chart in a hidden tab sizes its layer canvases to nothing; its tags would still
            // lay out on every account update. The frame that shows it again paints them.
            off = repaints.on(() => {
                if (canvas.width > 0) paint();
            });
        },
        destroy() {
            off();
            overlay.root.remove();
        },
        render(args) {
            overlay.geo = { coords: args.coords, scale: args.scale, bounds: args.bounds };
            // The canvas joins the plot after mount; the overlay follows it there.
            if (!overlay.root.isConnected) overlay.canvas?.parentElement?.append(overlay.root);
            paint();
        },
    };
    return { overlay, layer };
}
