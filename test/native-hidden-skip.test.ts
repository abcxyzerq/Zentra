import { describe, it, expect } from 'vitest';
import { NativeRenderer } from '../src/renderers/native/NativeRenderer';
import { InvalidateLevel } from '../src/renderers/native/core/Scheduler';

/**
 * A chart nobody can see (a background tab under `visibility: hidden`) keeps taking live
 * ticks, but must not paint them: with several hidden tabs that work dominated the CPU.
 * The first frame once it shows again paints in full, whatever tier asked for it.
 *
 * The vitest env is `node`: the renderer is built unmounted with its paint layer stubbed,
 * and the wrapper is a stand-in whose `checkVisibility` the test controls.
 */

type AnyRenderer = Record<string, any>;

function setup(): { r: AnyRenderer; paints: () => number; setVisible: (v: boolean) => void } {
    const r = new NativeRenderer() as unknown as AnyRenderer;
    let paints = 0;
    let visible = true;
    r.wrapper = { checkVisibility: () => visible };
    r.animator = { active: false };
    r.computeScales = () => {};
    r.paintData = () => { paints += 1; };
    r.renderCrosshairLayer = () => {};
    r.repaintCursorLayers = () => {};
    r.updateLegendValues = () => {};
    return { r, paints: () => paints, setVisible: (v) => { visible = v; } };
}

describe('a hidden chart skips painting', () => {
    it('drops data frames while hidden', () => {
        const { r, paints, setVisible } = setup();
        setVisible(false);
        r.renderFrame(InvalidateLevel.Full);
        r.renderFrame(InvalidateLevel.Light);
        expect(paints()).toBe(0);
    });

    it('paints in full on the first frame after it shows, even a cursor-tier one', () => {
        const { r, paints, setVisible } = setup();
        setVisible(false);
        r.renderFrame(InvalidateLevel.Light);
        setVisible(true);
        r.renderFrame(InvalidateLevel.Cursor);
        expect(paints()).toBe(1);
        r.renderFrame(InvalidateLevel.Cursor);
        expect(paints()).toBe(1);
    });

    it('a visible chart paints as before', () => {
        const { r, paints } = setup();
        r.renderFrame(InvalidateLevel.Full);
        r.renderFrame(InvalidateLevel.Cursor);
        expect(paints()).toBe(1);
    });
});

describe('a hidden chart hands back its canvas bitmaps', () => {
    function withCanvases() {
        const t = setup();
        const canvas = () => ({ width: 1336, height: 753 });
        const data = canvas();
        const pile = [canvas(), data, canvas()];
        Object.assign(t.r, { dataCanvas: data, chromeCanvas: canvas(), drawingsCanvas: canvas(), cursorCanvas: canvas(), canvasPile: () => pile });
        const all = (): Array<{ width: number; height: number }> => t.r.layerCanvases();
        return { ...t, all, pile };
    }

    it('sizes every layer canvas to 0 while hidden and back on the first visible frame', () => {
        const { r, paints, setVisible, all } = withCanvases();
        setVisible(false);
        r.renderFrame(InvalidateLevel.Full);
        expect(all().every((c) => c.width === 0 && c.height === 0)).toBe(true);
        setVisible(true);
        r.renderFrame(InvalidateLevel.Cursor);
        expect(all().every((c) => c.width === 1336 && c.height === 753)).toBe(true);
        expect(paints()).toBe(1);
    });

    it('keeps a size set while hidden, and gives a layer added meanwhile the chart size', () => {
        const { r, setVisible, all, pile } = withCanvases();
        setVisible(false);
        r.renderFrame(InvalidateLevel.Full);
        for (const c of all()) Object.assign(c, { width: 900, height: 500 }); // a resize while hidden
        r.renderFrame(InvalidateLevel.Full); // releases the new size
        pile.push({ width: 0, height: 0 }); // a layer mounted while released
        setVisible(true);
        r.renderFrame(InvalidateLevel.Full);
        expect(all().every((c) => c.width === 900 && c.height === 500)).toBe(true);
    });

    it('a visible chart keeps its canvases', () => {
        const { r, all } = withCanvases();
        r.renderFrame(InvalidateLevel.Full);
        expect(all().every((c) => c.width === 1336)).toBe(true);
    });
});
