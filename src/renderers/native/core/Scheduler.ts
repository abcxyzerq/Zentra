/**
 * Invalidation level — higher levels subsume lower ones within a frame.
 *  - None:   nothing to redraw.
 *  - Cursor: only the crosshair/overlay moved (cheapest; viewport unchanged).
 *  - Chrome: only the chrome layer's content moved (the countdown chip's wall-clock
 *            tick) — repaint chrome + crosshair over the frame's existing scales;
 *            the geometry/volume/VPVR/SDK layers stay untouched.
 *  - Light:  data unchanged but a value/style changed; repaint data + chrome.
 *  - Full:   viewport/layout/data changed; repaint everything.
 *
 * Invariant enforced by callers: any ViewportState change must invalidate at
 * Light or Full (never Cursor/Chrome) so data and chrome repaint in the SAME frame.
 */
export enum InvalidateLevel {
    None = 0,
    Cursor = 1,
    Chrome = 2,
    Light = 3,
    Full = 4,
}

/**
 * Whether a frame at this level must repaint the DATA layer (series/fills/
 * drawings/axes/grid). `Cursor` repaints only the crosshair overlay and `Chrome`
 * only the chrome canvas; `Light`/`Full` repaint the data layer too. The crosshair
 * overlay is repainted on every frame regardless (it's cheap and must stay aligned
 * after a pan/zoom).
 */
export function repaintsData(level: InvalidateLevel): boolean {
    return level >= InvalidateLevel.Light;
}

/** Whether a frame at this level must repaint the CHROME layer (axes, Pine drawings,
 *  price line + countdown chips). Data-tier frames repaint chrome too (paintData). */
export function repaintsChrome(level: InvalidateLevel): boolean {
    return level >= InvalidateLevel.Chrome;
}

type FrameFn = (level: InvalidateLevel) => void;
type RafScheduler = (cb: () => void) => number;
type RafCanceller = (handle: number) => void;

/** Least time between two data frames that only live data asked for. A feed can tick
 *  10+ times a second and each re-run indicator lands in a frame of its own, while a data
 *  frame repaints every layer; faster than this, nobody reads the difference. */
export const LIVE_FRAME_MS = 100;

/**
 * A re-armable single-rAF scheduler: many `invalidate()` calls within a frame
 * coalesce into one repaint at the highest requested level. Static charts cost
 * zero idle frames (no rAF is armed when nothing is invalid).
 */
export class Scheduler {
    private level = InvalidateLevel.None;
    private handle: number | null = null;
    private readonly raf: RafScheduler;
    private readonly cancel: RafCanceller;
    /** Live data waiting for {@link LIVE_FRAME_MS} to pass since the last data frame. */
    private liveLevel = InvalidateLevel.None;
    private liveTimer: ReturnType<typeof setTimeout> | null = null;
    private lastDataAt = -Infinity;

    constructor(
        private readonly onFrame: FrameFn,
        raf?: RafScheduler,
        cancel?: RafCanceller,
    ) {
        this.raf = raf ?? ((cb) => requestAnimationFrame(cb));
        this.cancel = cancel ?? ((h) => cancelAnimationFrame(h));
    }

    invalidate(level: InvalidateLevel): void {
        if (level <= InvalidateLevel.None) return;
        if (level > this.level) this.level = level;
        if (this.handle === null) this.handle = this.raf(() => this.flush());
    }

    /** Invalidate for live data (a tick, a re-run indicator): it paints at most once per
     *  {@link LIVE_FRAME_MS}, and a data frame painted meanwhile carries it. Only for changes
     *  that leave the viewport alone, since cursor frames keep painting over the old data. */
    invalidateLive(level: InvalidateLevel): void {
        if (level <= InvalidateLevel.None) return;
        if (level > this.liveLevel) this.liveLevel = level;
        if (this.liveTimer !== null) return;
        const wait = this.lastDataAt + LIVE_FRAME_MS - performance.now();
        if (wait <= 0) {
            this.releaseLive();
            return;
        }
        this.liveTimer = setTimeout(() => {
            this.liveTimer = null;
            this.releaseLive();
        }, wait);
    }

    private releaseLive(): void {
        const level = this.liveLevel;
        this.liveLevel = InvalidateLevel.None;
        this.invalidate(level);
    }

    private dropLive(): void {
        if (this.liveTimer !== null) clearTimeout(this.liveTimer);
        this.liveTimer = null;
        this.liveLevel = InvalidateLevel.None;
    }

    /** Force a synchronous repaint now (used by resize so layout is immediate). */
    flushNow(level: InvalidateLevel): void {
        if (this.handle !== null) {
            this.cancel(this.handle);
            this.handle = null;
        }
        if (level > this.level) this.level = level;
        this.flush();
    }

    private flush(): void {
        this.handle = null;
        let level = this.level;
        this.level = InvalidateLevel.None;
        // A data frame (a pan, a resize) carries the live data waiting for its turn; a hover
        // frame stays cheap and leaves it waiting.
        if (repaintsData(level)) {
            level = Math.max(level, this.liveLevel) as InvalidateLevel;
            this.dropLive();
            this.lastDataAt = performance.now();
        }
        if (level !== InvalidateLevel.None) this.onFrame(level);
    }

    destroy(): void {
        if (this.handle !== null) {
            this.cancel(this.handle);
            this.handle = null;
        }
        this.level = InvalidateLevel.None;
        this.dropLive();
    }
}
