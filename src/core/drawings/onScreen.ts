import type { Projector } from './geometry';

/** Reach kept past each plot edge: wider than the hit tolerance, so hit-testing a trimmed line matches the full one. */
const REACH_PX = 16;

/**
 * Index span `[start, end)` of time-ascending samples worth projecting: those within reach of
 * the plot, plus one beyond each side so a line leaving the plot still runs to its edge.
 */
export function onScreenSpan(n: number, timeAt: (i: number) => number, proj: Projector): [number, number] {
    const firstFrom = (x: number): number => {
        let lo = 0;
        let hi = n;
        while (lo < hi) {
            const mid = (lo + hi) >> 1;
            if (proj.xOf(timeAt(mid)) < x) lo = mid + 1;
            else hi = mid;
        }
        return lo;
    };
    return [Math.max(0, firstFrom(-REACH_PX) - 1), Math.min(n, firstFrom(proj.width + REACH_PX) + 1)];
}
