// Line-series geometry in the WebGL2 backend stays bounded: joins only where a vertex shows a
// gap, per-column min/max decimation below one pixel of pitch, one color parse per series, and
// barcolor() entries merged for the visible bars only.
import { describe, it, expect, vi, beforeEach } from 'vitest';

const parsed = vi.hoisted(() => ({ calls: 0 }));
vi.mock('../src/renderers/native/backend/gl/color', () => ({
    parseColor: (css: string | null | undefined) => {
        parsed.calls += 1;
        return css === '#00ff00' ? [0, 1, 0, 1] : [1, 1, 1, 1];
    },
}));

import { Batch } from '../src/renderers/native/backend/gl/Batch';
import { WebGL2Backend, mergeBarColors } from '../src/renderers/native/backend/WebGL2Backend';
import { CoordinateSystem } from '../src/renderers/native/core/CoordinateSystem';
import type { PaneNode } from '../src/renderers/native/core/SceneGraph';
import type { LineLikeSeries } from '../src/core/model/series';
import type { IndicatorModel } from '../src/core/model/indicator';

const T0 = 1_700_000_000_000;
const MIN = 60_000;
const W = 1000;
const H = 400;

interface Emitters {
    emitPolyline(b: unknown, s: LineLikeSeries, pane: PaneNode, coords: CoordinateSystem, i0: number, i1: number, step: boolean, off?: number): void;
}

/** One recorded `Batch.seg`/`circle` call. */
interface Call { kind: 'seg' | 'circle'; x0: number; y0: number; x1: number; y1: number; w: number }

function recorder(): { batch: Batch; calls: Call[] } {
    const calls: Call[] = [];
    const batch = {
        seg: (x0: number, y0: number, x1: number, y1: number, w: number) => calls.push({ kind: 'seg', x0, y0, x1, y1, w }),
        dashedSeg: (x0: number, y0: number, x1: number, y1: number, w: number) => calls.push({ kind: 'seg', x0, y0, x1, y1, w }),
        circle: (x: number, y: number, r: number) => calls.push({ kind: 'circle', x0: x, y0: y, x1: x, y1: y, w: 2 * r }),
    } as unknown as Batch;
    return { batch, calls };
}

function setup(values: number[], spacing: number, dpr: number, width = 1, colors?: (i: number) => string | undefined) {
    const n = values.length;
    const coords = new CoordinateSystem();
    coords.setSize(W, H, dpr);
    coords.setBars(values.map((_, i) => T0 + i * MIN));
    coords.setViewport({ barSpacing: spacing, rightOffset: 0 });
    const pane = { id: 'p', kind: 'study', bounds: { top: 0, height: H }, scale: { min: 0, max: 100 } } as unknown as PaneNode;
    const series: LineLikeSeries = {
        id: 's', title: 's', paneId: 'p', kind: 'line',
        points: values.map((v, i) => ({ time: T0 + i * MIN, value: v, ...(colors?.(i) ? { color: colors(i) } : {}) })),
        style: { color: '#ffffff', width, lineStyle: 'solid' },
    };
    const vr = coords.visibleLogicalRange();
    const i0 = Math.max(0, Math.floor(vr.from));
    const i1 = Math.min(n - 1, Math.ceil(vr.to));
    const backend = new WebGL2Backend() as unknown as Emitters;
    const emit = (b: Batch): void => backend.emitPolyline(b, series, pane, coords, i0, i1, false, 0);
    return { coords, pane, emit, i0, i1 };
}

const zigzag = (n: number): number[] => Array.from({ length: n }, (_, i) => (i % 2 === 0 ? 20 : 80));
const straight = (n: number): number[] => Array.from({ length: n }, (_, i) => 10 + i * 0.01);

beforeEach(() => {
    parsed.calls = 0;
});

describe('WebGL2 line series · joins', () => {
    it('a one-device-pixel line draws no joins, only the two run caps', () => {
        const { emit, i0, i1 } = setup(zigzag(80), 10, 1);
        const b = new Batch();
        emit(b);
        const pts = i1 - Math.max(0, i0 - 2) + 1;
        expect(b.vertexCount).toBe(6 * (pts - 1) + 2 * 6); // a segment per step + two square caps
        expect(b.vertexCount).toBeLessThan(24 * pts / 3); // the per-vertex fan cost 24 vertices a point
    });

    it('nearly collinear vertices of a two-device-pixel line need no join', () => {
        const { emit, i0, i1 } = setup(straight(80), 10, 2);
        const b = new Batch();
        emit(b);
        const pts = i1 - Math.max(0, i0 - 2) + 1;
        expect(b.vertexCount).toBe(6 * (pts - 1) + 2 * 6);
    });

    it('a two-device-pixel line keeps a join at every sharp vertex at normal spacing', () => {
        const { emit, coords } = setup(zigzag(80), 10, 2);
        const { batch, calls } = recorder();
        emit(batch);
        const segs = calls.filter((c) => c.kind === 'seg' && Math.hypot(c.x1 - c.x0, c.y1 - c.y0) > 1.5);
        const joins = calls.filter((c) => c.kind === 'seg' && Math.hypot(c.x1 - c.x0, c.y1 - c.y0) <= 1.5);
        // Every interior vertex gets a w×w square centered on it (plus the two run caps).
        expect(joins).toHaveLength(segs.length - 1 + 2);
        const interior = segs.slice(1).map((s) => [s.x0, s.y0] as const);
        for (const [vx, vy] of interior) {
            const j = joins.find((c) => Math.abs((c.x0 + c.x1) / 2 - vx) < 1e-9 && Math.abs((c.y0 + c.y1) / 2 - vy) < 1e-9);
            expect(j, `join at ${vx},${vy}`).toBeDefined();
            expect(Math.hypot(j!.x1 - j!.x0, j!.y1 - j!.y0)).toBeCloseTo(1, 9); // as long as the line is wide…
            expect(j!.w).toBe(1); // …and as wide: the round join's disc fits inside it
        }
        expect(coords.pxPerBar()).toBe(10);
    });

    it('a thick line keeps true round joins', () => {
        const { emit } = setup(zigzag(40), 10, 2, 3);
        const { batch, calls } = recorder();
        emit(batch);
        const fans = calls.filter((c) => c.kind === 'circle');
        const segs = calls.filter((c) => c.kind === 'seg');
        expect(segs.length).toBeGreaterThan(10);
        expect(fans).toHaveLength(segs.length + 1); // a join at every interior vertex + two caps
        expect(fans.every((f) => f.w === 3)).toBe(true);
    });

    it('joins are skipped once the bar pitch is below the line width', () => {
        const { emit, i0, i1 } = setup(zigzag(2000), 1.5, 2, 2);
        const b = new Batch();
        emit(b);
        const pts = i1 - Math.max(0, i0 - 2) + 1;
        expect(b.vertexCount).toBe(6 * (pts - 1) + 2 * 18); // segments + two round caps (fan, hw = 2 device px)
    });
});

describe('WebGL2 line series · sub-pixel decimation', () => {
    it('keeps every pixel column\'s highest and lowest point, bounded by the plot width', () => {
        let seed = 7;
        const rnd = (): number => ((seed = (seed * 16807) % 2147483647) / 2147483647);
        let v = 50;
        const values = Array.from({ length: 20_000 }, () => (v = Math.min(99, Math.max(1, v + (rnd() - 0.5) * 6))));
        const { emit, coords, pane, i0, i1 } = setup(values, 0.05, 1);
        const { batch, calls } = recorder();
        emit(batch);
        const lines = calls.filter((c) => c.kind === 'seg');
        // Per rounded pixel column: the y range of the original points…
        const want = new Map<number, { lo: number; hi: number }>();
        for (let i = Math.max(0, i0 - 2); i <= i1; i += 1) {
            const col = Math.round(coords.logicalToX(i));
            const y = coords.priceToY(values[i]!, pane.scale, pane.bounds);
            const r = want.get(col);
            if (!r) want.set(col, { lo: y, hi: y });
            else { r.lo = Math.min(r.lo, y); r.hi = Math.max(r.hi, y); }
        }
        // …is reached by the emitted polyline's vertices in that column.
        const got = new Map<number, Set<number>>();
        for (const s of lines) {
            for (const [x, y] of [[s.x0, s.y0], [s.x1, s.y1]] as const) {
                const col = Math.round(x);
                (got.get(col) ?? got.set(col, new Set()).get(col)!).add(y);
            }
        }
        for (const [col, { lo, hi }] of want) {
            expect(got.get(col)?.has(lo), `column ${col} low`).toBe(true);
            expect(got.get(col)?.has(hi), `column ${col} high`).toBe(true);
        }
        expect(want.size).toBeLessThanOrEqual(W + 2);
        expect(lines.length).toBeLessThanOrEqual(4 * want.size + 2); // ≤ 3 in-column steps + 1 connector per column, + caps
        const b = new Batch();
        emit(b);
        expect(b.vertexCount).toBeLessThan(20_000 * 24 / 15);
    });
});

describe('WebGL2 line series · color parsing', () => {
    it('parses the series color once, not once per point', () => {
        const { emit } = setup(zigzag(200), 5, 2);
        emit(new Batch());
        expect(parsed.calls).toBe(1);
    });

    it('still parses each per-point color', () => {
        const { emit, i0, i1 } = setup(zigzag(200), 5, 2, 1, (i) => (i % 3 === 0 ? '#00ff00' : undefined));
        emit(new Batch());
        let colored = 0;
        for (let i = Math.max(0, i0 - 2); i <= i1; i += 1) if (i % 3 === 0) colored += 1;
        expect(parsed.calls).toBe(1 + colored);
    });
});

describe('barcolor() merge', () => {
    const model = (id: string, entries: Array<{ time: number; color: string }>): IndicatorModel =>
        ({ id, title: id, overlay: true, paneHint: 'price', paneId: 'price', series: [], fills: [], backgrounds: [], priceLines: [], inputs: [], inputValues: {}, barColors: entries }) as IndicatorModel;

    it('keeps only the entries of the visible bars, later models winning', () => {
        const a = model('a', Array.from({ length: 20_000 }, (_, i) => ({ time: i, color: 'red' })));
        const b = model('b', [{ time: 105, color: 'blue' }, { time: 5, color: 'blue' }]);
        const map = mergeBarColors(new Map([['a', a], ['b', b]]), 100, 199);
        expect(map.size).toBe(100);
        expect(map.get(100)).toBe('red');
        expect(map.get(105)).toBe('blue');
        expect(map.has(5)).toBe(false);
        expect(map.has(200)).toBe(false);
    });

    it('reflects data changes on the very next frame, in place or replaced', () => {
        const entries = [{ time: 10, color: 'red' }];
        const m = model('a', entries);
        const models = new Map([['a', m]]);
        expect(mergeBarColors(models, 0, 20).get(10)).toBe('red');
        entries.push({ time: 11, color: 'green' }); // the forming bar recolored in place
        entries[0] = { time: 10, color: 'blue' };
        const next = mergeBarColors(models, 0, 20);
        expect(next.get(10)).toBe('blue');
        expect(next.get(11)).toBe('green');
        m.barColors = [];
        expect(mergeBarColors(models, 0, 20).size).toBe(0);
    });
});
