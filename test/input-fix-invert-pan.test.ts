// A vertical price pan keeps the content under the pointer on an inverted axis too.
import { describe, it, expect } from 'vitest';
import { shiftScale } from '../src/renderers/native/core/manualScale';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';
import type { PriceScale } from '../src/renderers/native/core/CoordinateSystem';

const bounds = { top: 0, height: 400 };

function contentMove(start: PriceScale, price: number, dy: number): number {
    const c = new CoordinateSystem();
    const next = { ...shiftScale(start, dy, bounds.height), invert: start.invert };
    return c.priceToY(price, next, bounds) - c.priceToY(price, start, bounds);
}

describe('vertical price pan', () => {
    for (const invert of [false, true]) {
        it(`follows a 40px drag down on ${invert ? 'an inverted' : 'a normal'} linear axis`, () => {
            expect(contentMove({ min: 100, max: 200, invert }, 150, 40)).toBeCloseTo(40);
        });

        it(`follows a 40px drag up on ${invert ? 'an inverted' : 'a normal'} log axis`, () => {
            expect(contentMove({ min: 10, max: 1000, log: true, invert }, 100, -40)).toBeCloseTo(-40);
        });
    }
});
