// @vitest-environment jsdom
// After a failed GL restore swaps in a fresh data canvas, the keyboard still drives the chart
// and the canvas keeps its focusability and accessible name.
import { describe, it, expect, vi } from 'vitest';

(globalThis as { CSS?: unknown }).CSS ??= { escape: (v: string) => v };
(globalThis as { ResizeObserver?: unknown }).ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
};

import { NativeRenderer } from '../src/renderers/native/NativeRenderer';
import { DARK_THEME } from '../src/core/theme';

describe('canvas2d fallback after a lost GL context', () => {
    it('keeps keyboard control and the ARIA attributes on the new data canvas', () => {
        vi.spyOn(console, 'error').mockImplementation(() => undefined); // jsdom has no canvas
        const host = document.createElement('div');
        document.body.append(host);
        const r = new NativeRenderer();
        r.mount(host, DARK_THEME);
        /* eslint-disable @typescript-eslint/no-explicit-any -- the swap and the canvas are private */
        const anyR = r as any;
        anyR.backend = { kind: 'webgl2', destroy() {} };
        const old: HTMLCanvasElement = anyR.dataCanvas;
        const label = old.getAttribute('aria-label');
        expect(label).toBeTruthy();

        anyR.swapToCanvas2dFallback();
        const canvas: HTMLCanvasElement = anyR.dataCanvas;
        expect(canvas).not.toBe(old);
        expect(canvas.isConnected).toBe(true);
        expect(canvas.tabIndex).toBe(0);
        expect(canvas.getAttribute('role')).toBe('application');
        expect(canvas.getAttribute('aria-label')).toBe(label);

        const pan = vi.spyOn(anyR, 'panByBars').mockImplementation(() => {});
        old.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', shiftKey: true, bubbles: true }));
        expect(pan).not.toHaveBeenCalled();
        canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', shiftKey: true, bubbles: true }));
        expect(pan).toHaveBeenCalledTimes(1);
        r.destroy();
    });
});
