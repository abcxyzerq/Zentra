import { describe, it, expect, vi, afterEach } from 'vitest';
import { Scheduler, InvalidateLevel, LIVE_FRAME_MS, repaintsData, repaintsChrome } from '../src/renderers/native/core/Scheduler';

/** Controllable rAF: capture the pending callback so the test can fire frames. */
function harness() {
    let pending: (() => void) | null = null;
    const raf = (cb: () => void): number => {
        pending = cb;
        return 1;
    };
    const cancel = (): void => {
        pending = null;
    };
    const frames: InvalidateLevel[] = [];
    const scheduler = new Scheduler((lvl) => frames.push(lvl), raf, cancel);
    const fire = (): void => {
        const cb = pending;
        pending = null;
        cb?.();
    };
    return { scheduler, frames, fire, isArmed: () => pending !== null };
}

describe('native Scheduler', () => {
    it('coalesces multiple invalidations in a frame to the highest level', () => {
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Cursor);
        h.scheduler.invalidate(InvalidateLevel.Full);
        h.scheduler.invalidate(InvalidateLevel.Light);
        expect(h.isArmed()).toBe(true);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Full]); // one frame, highest level
    });

    it('re-arms for the next frame after flushing', () => {
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Light);
        h.fire();
        h.scheduler.invalidate(InvalidateLevel.Cursor);
        expect(h.isArmed()).toBe(true);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Light, InvalidateLevel.Cursor]);
    });

    it('treats None as a no-op (no frame, no arm)', () => {
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.None);
        expect(h.isArmed()).toBe(false);
        h.fire();
        expect(h.frames).toEqual([]);
    });

    it('flushNow paints synchronously', () => {
        const h = harness();
        h.scheduler.flushNow(InvalidateLevel.Full);
        expect(h.frames).toEqual([InvalidateLevel.Full]);
        expect(h.isArmed()).toBe(false);
    });

    it('destroy cancels a pending frame', () => {
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Full);
        h.scheduler.destroy();
        h.fire();
        expect(h.frames).toEqual([]);
    });
});

describe('native Scheduler · Cursor-tier gate (repaintsData)', () => {
    it('repaints the data layer only at Light or Full', () => {
        expect(repaintsData(InvalidateLevel.None)).toBe(false);
        expect(repaintsData(InvalidateLevel.Cursor)).toBe(false); // hover → crosshair only
        expect(repaintsData(InvalidateLevel.Chrome)).toBe(false); // countdown tick → chrome only
        expect(repaintsData(InvalidateLevel.Light)).toBe(true);
        expect(repaintsData(InvalidateLevel.Full)).toBe(true);
    });
});

describe('native Scheduler · Chrome tier', () => {
    it('sits between Cursor and Light (subsumption order)', () => {
        expect(InvalidateLevel.Cursor).toBeLessThan(InvalidateLevel.Chrome);
        expect(InvalidateLevel.Chrome).toBeLessThan(InvalidateLevel.Light);
    });

    it('repaintsChrome: true from Chrome up (data-tier frames repaint chrome too)', () => {
        expect(repaintsChrome(InvalidateLevel.None)).toBe(false);
        expect(repaintsChrome(InvalidateLevel.Cursor)).toBe(false);
        expect(repaintsChrome(InvalidateLevel.Chrome)).toBe(true);
        expect(repaintsChrome(InvalidateLevel.Light)).toBe(true);
        expect(repaintsChrome(InvalidateLevel.Full)).toBe(true);
    });

    it('coalesces with its neighbors at the highest level', () => {
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Chrome);
        h.scheduler.invalidate(InvalidateLevel.Cursor);
        h.fire();
        h.scheduler.invalidate(InvalidateLevel.Chrome);
        h.scheduler.invalidate(InvalidateLevel.Light);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Chrome, InvalidateLevel.Light]);
    });

    it('a lone countdown tick flushes as one Chrome frame', () => {
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Chrome);
        expect(h.isArmed()).toBe(true);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Chrome]);
    });
});

describe('native Scheduler · live data', () => {
    afterEach(() => vi.useRealTimers());

    it('paints a burst of live updates at most once per LIVE_FRAME_MS', () => {
        vi.useFakeTimers();
        const h = harness();
        h.scheduler.invalidateLive(InvalidateLevel.Full); // nothing painted yet: arms at once
        expect(h.isArmed()).toBe(true);
        h.fire();
        // Ten ticks and indicator re-runs inside one window fold into a single trailing frame.
        for (let i = 0; i < 10; i += 1) {
            vi.advanceTimersByTime(LIVE_FRAME_MS / 10 - 1);
            h.scheduler.invalidateLive(i % 2 ? InvalidateLevel.Light : InvalidateLevel.Full);
            expect(h.isArmed()).toBe(false);
        }
        vi.advanceTimersByTime(10);
        expect(h.isArmed()).toBe(true);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Full, InvalidateLevel.Full]);
    });

    it('rides along with a data frame armed meanwhile, then waits a full window again', () => {
        vi.useFakeTimers();
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Full);
        h.fire();
        h.scheduler.invalidateLive(InvalidateLevel.Full);
        expect(h.isArmed()).toBe(false);
        h.scheduler.invalidate(InvalidateLevel.Light); // a pan takes the waiting tick along
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Full, InvalidateLevel.Full]);
        vi.advanceTimersByTime(LIVE_FRAME_MS);
        expect(h.isArmed()).toBe(false); // the pending timer was dropped with it
    });

    it('a hover frame meanwhile stays a cursor frame, and the tick keeps its turn', () => {
        vi.useFakeTimers();
        const h = harness();
        h.scheduler.invalidate(InvalidateLevel.Full);
        h.fire();
        h.scheduler.invalidateLive(InvalidateLevel.Full);
        h.scheduler.invalidate(InvalidateLevel.Cursor);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Full, InvalidateLevel.Cursor]);
        vi.advanceTimersByTime(LIVE_FRAME_MS);
        h.fire();
        expect(h.frames).toEqual([InvalidateLevel.Full, InvalidateLevel.Cursor, InvalidateLevel.Full]);
    });

    it('destroy drops waiting live data', () => {
        vi.useFakeTimers();
        const h = harness();
        h.scheduler.flushNow(InvalidateLevel.Full);
        h.scheduler.invalidateLive(InvalidateLevel.Full);
        h.scheduler.destroy();
        vi.advanceTimersByTime(LIVE_FRAME_MS);
        expect(h.isArmed()).toBe(false);
        expect(h.frames).toEqual([InvalidateLevel.Full]);
    });
});
