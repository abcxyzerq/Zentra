import { startRunStats } from '../indicators/script/engine';
import type { AgentTool, ToolEnv } from './types';

export interface PerfReport {
    durationMs: number;
    window: { visible: boolean; focused: boolean; note?: string };
    repaintsPerSecond: { total: number; byTab: Record<string, number> };
    longFrames: Array<{ source: string; fn: string; count: number; totalBlockingMs: number; worstMs: number }>;
    scripts: Array<{ id: string; name: string; runs: number; ms: number }>;
    heapMB: number | null;
    animations: number;
    cpuPercent: number | null;
}

interface Loaf {
    duration: number;
    blockingDuration: number;
    scripts?: Array<{ sourceURL?: string; invoker?: string; duration?: number }>;
}

type Clearable = { clear: unknown; clearRect: unknown };

/** Wraps the clear calls the renderer already makes, so measuring adds no frame loop. Returns the counts and the undo. */
function countClears(): { counts: Map<HTMLCanvasElement, number>; restore: () => void } {
    const counts = new Map<HTMLCanvasElement, number>();
    const undo: Array<() => void> = [];
    const wrap = (proto: object | undefined, key: 'clear' | 'clearRect'): void => {
        const p = proto as Partial<Clearable> & Record<string, (...a: unknown[]) => unknown> | undefined;
        const orig = p?.[key];
        if (!p || typeof orig !== 'function') return;
        p[key] = function (this: { canvas?: HTMLCanvasElement }, ...args: unknown[]) {
            if (this.canvas) counts.set(this.canvas, (counts.get(this.canvas) ?? 0) + 1);
            return orig.apply(this, args);
        };
        undo.push(() => {
            p[key] = orig;
        });
    };
    const g = globalThis as { CanvasRenderingContext2D?: { prototype: object }; WebGLRenderingContext?: { prototype: object }; WebGL2RenderingContext?: { prototype: object } };
    wrap(g.CanvasRenderingContext2D?.prototype, 'clearRect');
    wrap(g.WebGLRenderingContext?.prototype, 'clear');
    wrap(g.WebGL2RenderingContext?.prototype, 'clear');
    return { counts, restore: () => undo.forEach((u) => u()) };
}

function watchLongFrames(): { frames: Loaf[]; stop: () => void } {
    const frames: Loaf[] = [];
    const PO = (globalThis as { PerformanceObserver?: typeof PerformanceObserver }).PerformanceObserver;
    if (!PO?.supportedEntryTypes?.includes('long-animation-frame')) return { frames, stop: () => {} };
    const obs = new PO((list) => frames.push(...(list.getEntries() as unknown as Loaf[])));
    obs.observe({ type: 'long-animation-frame' });
    return { frames, stop: () => obs.disconnect() };
}

let sampling = false;
const CPU_READ_TIMEOUT_MS = 5000;
/** A read that never settles counts as unavailable, so the sample always ends. */
const readCpu = (env: ToolEnv): Promise<number | null> =>
    new Promise((resolve, reject) => {
        const timer = setTimeout(() => resolve(null), CPU_READ_TIMEOUT_MS);
        env.cpuMs().then(
            (v) => (clearTimeout(timer), resolve(v)),
            (e: unknown) => (clearTimeout(timer), reject(e)),
        );
    });

export async function samplePerf(durationMs: number, env: ToolEnv): Promise<PerfReport> {
    // Wrappers and run stats are shared state: a second sample would clobber the first.
    if (sampling) throw new Error('a performance sample is already running');
    sampling = true;
    const animations = () => (typeof document.getAnimations === 'function' ? document.getAnimations().length : 0);
    let clears: ReturnType<typeof countClears> | undefined;
    let loaf: ReturnType<typeof watchLongFrames> | undefined;
    let stopStats: ReturnType<typeof startRunStats> | undefined;
    let scripts: ReturnType<ReturnType<typeof startRunStats>> | undefined;
    let cpuPercent: number | null = null;
    try {
        clears = countClears();
        loaf = watchLongFrames();
        stopStats = startRunStats();
        const cpu0 = await readCpu(env);
        const t0 = Date.now();
        await new Promise((r) => setTimeout(r, durationMs));
        const cpu1 = await readCpu(env);
        const wall = Math.max(1, Date.now() - t0);
        // A child process exiting can make the cumulative value drop.
        if (cpu0 !== null && cpu1 !== null) cpuPercent = (Math.max(0, cpu1 - cpu0) / wall) * 100;
    } finally {
        clears?.restore();
        loaf?.stop();
        scripts = stopStats?.();
        sampling = false;
    }

    const tabs = env.tabs();
    const byTab: Record<string, number> = {};
    let total = 0;
    for (const [canvas, n] of clears.counts) {
        const tab = tabs.find((t) => t.workspace.root.contains(canvas));
        const key = tab?.id ?? 'other';
        byTab[key] = (byTab[key] ?? 0) + n;
        total += n;
    }
    const secs = durationMs / 1000;
    const perSec = (n: number) => Math.round((n / secs) * 10) / 10;

    const groups = new Map<string, PerfReport['longFrames'][number]>();
    for (const f of loaf.frames) {
        for (const s of f.scripts?.length ? f.scripts : [{}]) {
            const source = s.sourceURL || 'unknown';
            const fn = s.invoker || 'unknown';
            const g = groups.get(`${source}\n${fn}`) ?? { source, fn, count: 0, totalBlockingMs: 0, worstMs: 0 };
            g.count += 1;
            g.totalBlockingMs += f.blockingDuration;
            g.worstMs = Math.max(g.worstMs, f.duration);
            groups.set(`${source}\n${fn}`, g);
        }
    }

    const hidden = document.hidden;
    const heap = (performance as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize;
    return {
        durationMs,
        window: { visible: !hidden, focused: document.hasFocus(), ...(hidden ? { note: 'window hidden: frame numbers are throttled and not real' } : {}) },
        repaintsPerSecond: { total: perSec(total), byTab: Object.fromEntries(Object.entries(byTab).map(([k, n]) => [k, perSec(n)])) },
        longFrames: [...groups.values()].sort((a, b) => b.totalBlockingMs - a.totalBlockingMs),
        scripts: [...scripts].map(([id, s]) => ({ id, name: s.name, runs: s.runs, ms: Math.round(s.ms * 10) / 10 })),
        heapMB: heap === undefined ? null : Math.round((heap / 1048576) * 10) / 10,
        animations: animations(),
        cpuPercent,
    };
}

export const perfTools: AgentTool[] = [
    {
        name: 'perf_sample',
        description:
            'Measure what the app does for durationMs (1000 to 60000): repaints per second (total and per tab), long animation frames by source, script runs, JS heap, running animations and CPU percent of the app process tree. Reads only. A hidden window throttles frames, and the report says so.',
        inputSchema: { type: 'object', properties: { durationMs: { type: 'integer', description: 'Sample window in ms, 1000 to 60000.' } }, required: ['durationMs'] },
        async run(params, env) {
            const d = params.durationMs;
            if (typeof d !== 'number' || !Number.isFinite(d) || d < 1000 || d > 60_000) throw new Error('durationMs must be a number from 1000 to 60000');
            return samplePerf(d, env);
        },
    },
];
