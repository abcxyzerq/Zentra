// @vitest-environment jsdom
// The loading dots pulse through endless Web Animations. An animation keeps running on a
// removed element, and a running one makes the page render every display frame, so clearing
// the loading state (or destroying the renderer) must cancel them, not only remove the dots.
import { describe, it, expect, afterEach } from 'vitest';
import { NativeRenderer } from '../src/renderers/native/NativeRenderer';
import { resolveAnimations } from '../src/core/options';
import { InputsUI } from '../src/renderers/shared/InputsUI';
import { DARK_THEME } from '../src/core/theme';

/* eslint-disable @typescript-eslint/no-explicit-any -- the wrapper is mount-owned; the test sets it directly */
const realAnimate = Element.prototype.animate;
afterEach(() => {
    Element.prototype.animate = realAnimate;
});

function setup() {
    const anims: { cancelled: boolean }[] = [];
    Element.prototype.animate = function () {
        const a = { cancelled: false, cancel() { a.cancelled = true; } };
        anims.push(a);
        return a as unknown as Animation;
    };
    const r = new NativeRenderer({ currentPriceLine: true, logScale: false, nativeBackend: 'canvas2d', ...resolveAnimations(undefined), glow: 0, upColor: '#0f0', downColor: '#f00', priceStyle: 'candles' });
    (r as any).wrapper = document.createElement('div');
    (r as any).chromeTheme = () => ({ textColor: '#fff' }); // theme resolution is mount-owned
    return { r, anims };
}

describe('NativeRenderer loading dots', () => {
    it('clearing the loading state cancels the dots’ animations', () => {
        const { r, anims } = setup();
        r.setLoading(true);
        expect(anims).toHaveLength(3);
        expect(anims.every((a) => !a.cancelled)).toBe(true);
        r.setLoading(false);
        expect(anims.every((a) => a.cancelled)).toBe(true);
        expect((r as any).wrapper.querySelector('.vela-loading')).toBeNull();
    });

    it('every load starts fresh dots and leaves none running behind', () => {
        const { r, anims } = setup();
        for (let i = 0; i < 4; i++) {
            r.setLoading(true);
            r.setLoading(false);
        }
        expect(anims).toHaveLength(12);
        expect(anims.filter((a) => !a.cancelled)).toHaveLength(0);
    });

    it('destroying the renderer mid-load cancels the dots too', () => {
        const { r, anims } = setup();
        r.setLoading(true);
        try {
            r.destroy();
        } catch {
            // The rest of the teardown needs a mount; the dots are cleared before it.
        }
        expect(anims.every((a) => a.cancelled)).toBe(true);
    });
});

describe('legend load dots', () => {
    function legend() {
        const { anims } = setup();
        const ui = new InputsUI(document.createElement('div'), DARK_THEME, () => ({ top: 0, height: 300, rightAxis: 60 }));
        ui.upsert('ema', 'EMA', [], {}, 'price');
        return { ui, anims, running: () => anims.filter((a) => !a.cancelled).length };
    }

    it('a status change cancels the dots’ animations', () => {
        const { ui, anims, running } = legend();
        ui.setStatus('ema', 'loading');
        expect(anims.length).toBe(3);
        ui.setStatus('ema', 'idle');
        expect(running()).toBe(0);
        ui.destroy();
    });

    it('removing the row or the legend mid-load cancels them', () => {
        const { ui, running } = legend();
        ui.setStatus('ema', 'loading');
        ui.remove('ema');
        expect(running()).toBe(0);
        ui.upsert('rsi', 'RSI', [], {}, 'price');
        ui.setStatus('rsi', 'loading');
        ui.destroy();
        expect(running()).toBe(0);
    });
});
