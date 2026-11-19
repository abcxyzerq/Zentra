// A pinch that runs into the renderer's zoom-out floor keeps the bar under the fingers.
import { describe, it, expect, vi } from 'vitest';
import { InputController, type InputControllerDeps } from '../src/renderers/native/core/InputController';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';

function fakeElement() {
    const listeners = new Map<string, Set<(e: unknown) => void>>();
    return {
        addEventListener(type: string, fn: (e: unknown) => void) {
            (listeners.get(type) ?? listeners.set(type, new Set()).get(type)!).add(fn);
        },
        removeEventListener(type: string, fn: (e: unknown) => void) {
            listeners.get(type)?.delete(fn);
        },
        getBoundingClientRect: () => ({ left: 0, top: 0 }),
        style: { setProperty() {} } as unknown as CSSStyleDeclaration,
        setPointerCapture() {},
        releasePointerCapture() {},
        fire(type: string, e: Record<string, unknown>) {
            for (const fn of [...(listeners.get(type) ?? [])]) fn(e);
        },
    };
}

describe('pinch zoom at the zoom-out floor', () => {
    it('pins the start-midpoint bar under the live midpoint after the clamp', () => {
        vi.useFakeTimers();
        // A 375px phone with 300 bars: the renderer will not zoom out past every bar + 6 bars of room.
        const W = 375;
        const n = 300;
        const minBs = W / (n + 6);
        const cs = new CoordinateSystem();
        cs.setSize(W, 600, 1);
        cs.setBars(Array.from({ length: n }, (_, i) => i * 60_000));
        cs.setViewport({ barSpacing: 5, rightOffset: 2 });
        const noop = (): void => {};
        const deps: InputControllerDeps = {
            getCoords: () => cs,
            // The renderer's applyViewport: the spacing is clamped, the rightOffset kept.
            apply: (vp) => cs.setViewport({ barSpacing: Math.max(minBs, vp.barSpacing), rightOffset: vp.rightOffset }),
            clampBarSpacing: (bs) => Math.max(minBs, bs),
            zoomTo: noop,
            fling: noop,
            onPointerMove: noop,
            onClick: noop,
            beginPriceScale: noop,
            priceScaleBy: noop,
            beginPricePan: () => false,
            pricePanBy: noop,
            resetPriceScale: noop,
            dataDblClick: noop,
            paneSeparatorAt: () => false,
            beginPaneResize: noop,
            paneResizeBy: noop,
            resetPaneSize: noop,
            resetView: noop,
        };
        const el = fakeElement();
        new InputController(deps).attach(el as unknown as HTMLElement);
        const touch = (type: string, pointerId: number, x: number): void =>
            el.fire(type, { button: 0, pointerId, pointerType: 'touch', clientX: x, clientY: 300, shiftKey: false, ctrlKey: false, metaKey: false, timeStamp: 0, preventDefault() {} });

        touch('pointerdown', 1, 137);
        touch('pointerdown', 2, 237);
        const anchor = cs.xToLogical(187);
        // Pinch to a fifth of the finger distance around the same midpoint.
        touch('pointermove', 1, 177);
        touch('pointermove', 2, 197);

        expect(cs.getViewport().barSpacing).toBeCloseTo(minBs);
        expect(cs.logicalToX(anchor)).toBeCloseTo(187);
        vi.useRealTimers();
    });
});
