// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { perfTools, samplePerf } from '../desktop/agent/perf';
import type { ToolEnv } from '../desktop/agent/types';

// jsdom has no 2D context class: stand one in.
class Ctx2D {
    canvas!: HTMLCanvasElement;
    clearRect(): void {}
}
const proto2d = Ctx2D.prototype as unknown as CanvasRenderingContext2D;
const orig2D = (globalThis as { CanvasRenderingContext2D?: unknown }).CanvasRenderingContext2D;
let observers: Array<{ cb: (l: { getEntries(): unknown[] }) => void; disconnect: ReturnType<typeof vi.fn> }> = [];
const origPO = (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver;
const origRaf = window.requestAnimationFrame;

class GL {
    canvas!: HTMLCanvasElement;
    clear(): void {}
}
const origGLClear = (globalThis as { WebGLRenderingContext?: unknown }).WebGLRenderingContext;

beforeEach(() => {
    vi.useFakeTimers();
    observers = [];
    (globalThis as { CanvasRenderingContext2D?: unknown }).CanvasRenderingContext2D = Ctx2D;
    (globalThis as { WebGLRenderingContext?: unknown }).WebGLRenderingContext = GL;
    (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver = class {
        static supportedEntryTypes = ['long-animation-frame'];
        disconnect = vi.fn();
        constructor(cb: (l: { getEntries(): unknown[] }) => void) {
            observers.push({ cb, disconnect: this.disconnect });
        }
        observe(): void {}
    };
    Object.defineProperty(document, 'hidden', { configurable: true, value: false });
});
afterEach(() => {
    vi.useRealTimers();
    (globalThis as { CanvasRenderingContext2D?: unknown }).CanvasRenderingContext2D = orig2D;
    (globalThis as { WebGLRenderingContext?: unknown }).WebGLRenderingContext = origGLClear;
    (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver = origPO;
    window.requestAnimationFrame = origRaf;
    document.body.innerHTML = '';
});

const mkEnv = (cpu: Array<number | null> = [null, null]) => {
    const root = document.createElement('div');
    root.className = 'vd-stage-host';
    const canvas = document.createElement('canvas');
    root.append(canvas);
    document.body.append(root);
    const other = document.createElement('canvas');
    document.body.append(other);
    const reads = [...cpu];
    const env = { tabs: () => [{ id: 'a', workspace: { root } }], cpuMs: async () => reads.shift() ?? null } as unknown as ToolEnv;
    return { env, canvas, other };
};

const run = async (env: ToolEnv, during: () => void = () => {}) => {
    const p = samplePerf(1000, env);
    await vi.advanceTimersByTimeAsync(10);
    during();
    await vi.advanceTimersByTimeAsync(1000);
    return p;
};

describe('perf_sample', () => {
    it('counts clears per tab, then restores the prototypes', async () => {
        const stub2d = proto2d.clearRect;
        const stubGl = GL.prototype.clear;
        const { env, canvas, other } = mkEnv();
        const ctx = Object.create(proto2d, { canvas: { value: canvas } }) as CanvasRenderingContext2D;
        const ctxOther = Object.create(proto2d, { canvas: { value: other } }) as CanvasRenderingContext2D;
        const gl = new GL();
        gl.canvas = canvas;
        const rep = await run(env, () => {
            for (let i = 0; i < 4; i++) ctx.clearRect(0, 0, 1, 1);
            gl.clear();
            ctxOther.clearRect(0, 0, 1, 1);
        });
        expect(rep.repaintsPerSecond.byTab.a).toBe(5);
        expect(rep.repaintsPerSecond.total).toBe(6);
        expect(proto2d.clearRect).toBe(stub2d);
        expect(GL.prototype.clear).toBe(stubGl);
    });

    it('restores the prototypes when the sample fails', async () => {
        const stub2d = proto2d.clearRect;
        const { env } = mkEnv();
        env.cpuMs = async () => {
            throw new Error('boom');
        };
        const p = samplePerf(1000, env);
        const caught = p.catch((e: Error) => e.message);
        await vi.advanceTimersByTimeAsync(1100);
        expect(await caught).toBe('boom');
        expect(proto2d.clearRect).toBe(stub2d);
    });

    it('a failing setup step does not leave the sampler stuck or the prototypes wrapped', async () => {
        const stub2d = proto2d.clearRect;
        const { env } = mkEnv();
        const GoodPO = (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver;
        (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver = class {
            static supportedEntryTypes = ['long-animation-frame'];
            constructor() {
                throw new Error('no observer');
            }
        };
        await expect(samplePerf(1000, env)).rejects.toThrow('no observer');
        expect(proto2d.clearRect).toBe(stub2d);
        (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver = GoodPO;
        await expect(run(env)).resolves.toBeTruthy();
    });

    it('rejects an overlapping sample and leaves the prototypes as they were', async () => {
        const stub2d = proto2d.clearRect;
        const stubGl = GL.prototype.clear;
        const { env } = mkEnv();
        const first = samplePerf(1000, env);
        await vi.advanceTimersByTimeAsync(10);
        await expect(samplePerf(1000, env)).rejects.toThrow('a performance sample is already running');
        await vi.advanceTimersByTimeAsync(1000);
        await first;
        expect(proto2d.clearRect).toBe(stub2d);
        expect(GL.prototype.clear).toBe(stubGl);
        await expect(run(env)).resolves.toBeTruthy();
    });

    it('settles with cpu null when cpuMs never resolves', async () => {
        const stub2d = proto2d.clearRect;
        const { env } = mkEnv();
        env.cpuMs = () => new Promise(() => {});
        const p = samplePerf(1000, env);
        await vi.advanceTimersByTimeAsync(12_000);
        expect((await p).cpuPercent).toBeNull();
        expect(proto2d.clearRect).toBe(stub2d);
    });

    it('groups long frames by source and invoker and disconnects', async () => {
        const { env } = mkEnv();
        const rep = await run(env, () => {
            const entry = (blocking: number, dur: number) => ({ duration: dur, blockingDuration: blocking, scripts: [{ sourceURL: 'app.js', invoker: 'tick', duration: dur }] });
            observers[0]!.cb({ getEntries: () => [entry(40, 90), entry(60, 120)] });
        });
        expect(rep.longFrames).toEqual([{ source: 'app.js', fn: 'tick', count: 2, totalBlockingMs: 100, worstMs: 120 }]);
        expect(observers[0]!.disconnect).toHaveBeenCalled();
    });

    it('omits long frames when unsupported', async () => {
        (globalThis as { PerformanceObserver?: unknown }).PerformanceObserver = class {
            static supportedEntryTypes: string[] = [];
        };
        const { env } = mkEnv();
        expect((await run(env)).longFrames).toEqual([]);
    });

    it('computes cpuPercent from two reads, clamps at 0, null when unavailable', async () => {
        expect((await run(mkEnv([100, 600]).env)).cpuPercent).toBeCloseTo(50, 0);
        expect((await run(mkEnv([600, 100]).env)).cpuPercent).toBe(0);
        expect((await run(mkEnv([null, 5]).env)).cpuPercent).toBeNull();
    });

    it('notes a hidden window', async () => {
        Object.defineProperty(document, 'hidden', { configurable: true, value: true });
        const rep = await run(mkEnv().env);
        expect(rep.window.visible).toBe(false);
        expect(rep.window.note).toBe('window hidden: frame numbers are throttled and not real');
    });

    it('never calls requestAnimationFrame', async () => {
        const spy = vi.fn(() => 0);
        window.requestAnimationFrame = spy as never;
        await run(mkEnv().env);
        expect(spy).not.toHaveBeenCalled();
    });

    it('declares perf_sample with a 1 000-60 000 ms range', () => {
        const t = perfTools.find((x) => x.name === 'perf_sample')!;
        expect(t).toBeTruthy();
        return expect(t.run({ durationMs: 10 }, mkEnv().env)).rejects.toThrow(/durationMs/);
    });
});
