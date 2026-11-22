// The clock timed replay playback runs on. A timer only says "at least this late": browsers
// round delays up to their timer step (15.6 ms on Windows), so one update per timer beat runs
// slower than the pace asked for — 10 ms beats arrive every 15.6 ms, 100 ms ones every 109 ms.
// Counting the updates due since play started, and applying all of them on each beat, keeps
// the pace exact over time.

/** Floor between two beats (~one frame): at a faster pace, the updates due fold into one beat
 *  rather than painting faster than the screen refreshes. */
const MIN_BEAT_MS = 16;

/** How far a beat may catch up: a clock left further behind (a throttled background window)
 *  drops the rest instead of racing through it. */
const MAX_CATCHUP_MS = 250;

const now = (): number => (typeof performance !== 'undefined' ? performance.now() : Date.now());

export class ReplayPace {
    private intervalMs = 1_000;
    private origin = 0;
    private done = 0;

    /** Count from now at `intervalMs` per update: the first falls due one interval on, or at
     *  once with `dueNow` (playback resuming after a wait). */
    restart(intervalMs: number, dueNow = false): void {
        this.intervalMs = intervalMs;
        this.origin = now() - (dueNow ? intervalMs : 0);
        this.done = 0;
    }

    /** The updates due now and not applied yet. */
    due(): number {
        const t = now();
        const late = Math.floor((t - this.origin) / this.intervalMs) - this.done;
        const cap = Math.max(1, Math.ceil(MAX_CATCHUP_MS / this.intervalMs));
        if (late <= cap) return Math.max(0, late);
        this.origin = t - (this.done + cap) * this.intervalMs;
        return cap;
    }

    /** `n` updates were applied. */
    advance(n: number): void {
        this.done += n;
    }

    /** Milliseconds until the next beat. */
    nextDelay(): number {
        return Math.max(MIN_BEAT_MS, this.origin + (this.done + 1) * this.intervalMs - now());
    }
}
