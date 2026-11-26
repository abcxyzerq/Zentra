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
