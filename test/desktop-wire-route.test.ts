import { describe, expect, it } from 'vitest';
import { corners, midpoint, routeWire, type Box, type Pt } from '../desktop/algo/wire-route';

/** True when the segment p→q (axis-aligned) passes through the inside of `r`. */
const crosses = (p: Pt, q: Pt, r: Box): boolean => {
    const x0 = Math.min(p.x, q.x);
    const x1 = Math.max(p.x, q.x);
    const y0 = Math.min(p.y, q.y);
    const y1 = Math.max(p.y, q.y);
    return x1 > r.x && x0 < r.x + r.w && y1 > r.y && y0 < r.y + r.h;
};

describe('routeWire', () => {
    it('runs straight when nothing is in the way', () => {
        expect(routeWire({ x: 0, y: 50 }, 'r', { x: 400, y: 50 }, 'l', [])).toEqual([
            { x: 0, y: 50 },
            { x: 400, y: 50 },
        ]);
    });

    it('goes around a card that sits between the ends, with orthogonal segments', () => {
        const card = { x: 150, y: 0, w: 120, h: 120 };
        const path = routeWire({ x: 0, y: 60 }, 'r', { x: 420, y: 60 }, 'l', [card])!;
        expect(path).not.toBeNull();
        expect(path[0]).toEqual({ x: 0, y: 60 });
        expect(path[path.length - 1]).toEqual({ x: 420, y: 60 });
        for (let i = 1; i < path.length; i++) {
            const p = path[i - 1]!;
            const q = path[i]!;
            expect(p.x === q.x || p.y === q.y).toBe(true);
            expect(crosses(p, q, card)).toBe(false);
        }
    });

    it('leaves each port outward and never crosses its own nodes', () => {
        const chart = { x: 0, y: 0, w: 300, h: 200 };
        const strategy = { x: -400, y: 0, w: 200, h: 100 };
        // The strategy sits left of the chart but links to the chart's right port.
        const path = routeWire({ x: 300, y: 20 }, 'r', { x: -200, y: 40 }, 'r', [chart, strategy])!;
        expect(path[1]!.x).toBeGreaterThan(300);
        expect(path[path.length - 2]!.x).toBeGreaterThan(-200);
        for (let i = 1; i < path.length; i++) {
            expect(crosses(path[i - 1]!, path[i]!, chart)).toBe(false);
            expect(crosses(path[i - 1]!, path[i]!, strategy)).toBe(false);
        }
    });

    it('gives up on an area too large to search', () => {
        expect(routeWire({ x: 0, y: 0 }, 'r', { x: 100_000, y: 100_000 }, 'l', [])).toBeNull();
    });
});

describe('path helpers', () => {
    it('keep only the turns', () => {
        expect(
            corners([
                { x: 0, y: 0 },
                { x: 10, y: 0 },
                { x: 20, y: 0 },
                { x: 20, y: 10 },
                { x: 20, y: 10 },
                { x: 20, y: 30 },
            ]),
        ).toEqual([
            { x: 0, y: 0 },
            { x: 20, y: 0 },
            { x: 20, y: 30 },
        ]);
    });

    it('find the point halfway along', () => {
        expect(
            midpoint([
                { x: 0, y: 0 },
                { x: 10, y: 0 },
                { x: 10, y: 10 },
            ]),
        ).toEqual({ x: 10, y: 0 });
    });
});
