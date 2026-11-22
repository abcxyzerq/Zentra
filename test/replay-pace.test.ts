// The replay playback clock: the pace holds however late the timer fires.
import { describe, it, expect, afterEach, vi } from 'vitest';
import { ReplayPace } from '../src/core/replayPace';

describe('ReplayPace', () => {
    let t = 0;
    afterEach(() => {
        vi.restoreAllMocks();
    });
    const pace = (intervalMs: number, dueNow = false): ReplayPace => {
        t = 0;
        vi.spyOn(performance, 'now').mockImplementation(() => t);
        const p = new ReplayPace();
        p.restart(intervalMs, dueNow);
        return p;
    };

    it('keeps the pace when every beat arrives late on a coarse timer step', () => {
        const p = pace(10);
        let applied = 0;
        while (t < 1_000) {
            t += 15.625; // a 10 ms timer on a 15.6 ms system timer
            const due = p.due();
            applied += due;
            p.advance(due);
        }
        expect(applied).toBe(100);
    });

    it('never beats faster than a frame, and waits for the next update otherwise', () => {
        expect(pace(5).nextDelay()).toBe(16);
        expect(pace(100).nextDelay()).toBe(100);
    });

    it('catches up a quarter second at most, then carries on from there', () => {
        const p = pace(10);
        t = 5_000; // a throttled background window
        expect(p.due()).toBe(25);
        p.advance(25);
        t += 10;
        expect(p.due()).toBe(1);
    });

    it('a restart with an update due now applies one at once', () => {
        expect(pace(100, true).due()).toBe(1);
        expect(pace(100).due()).toBe(0);
    });
});
