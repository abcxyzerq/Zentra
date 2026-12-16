/**
 * Wires on the Strategies canvas go around the cards instead of under them: an orthogonal
 * path found with A* on a coarse grid, where a bend costs extra so a wire takes few of them.
 */

export interface Pt {
    x: number;
    y: number;
}
export interface Box {
    x: number;
    y: number;
    w: number;
    h: number;
}
/** The side of its node a port sits on: its wire leaves that way. */
export type Side = 'l' | 'r';

const GRID = 20;
/** Clearance kept around every box. */
const PAD = 12;
/** How far a wire runs straight out of its port before it may turn. */
const STUB = 24;
/** A bend costs this many grid steps. */
const TURN = 3;
/** The search gives up beyond this many grid cells: a wire then draws straight. */
const MAX_CELLS = 120_000;

const DX = [1, 0, -1, 0];
const DY = [0, 1, 0, -1];

/**
 * An orthogonal path from port `a` to port `b` clear of `boxes`, as its corner points from `a`
 * to `b`. Null when every way is blocked or the area is too large to search.
 */
export function routeWire(a: Pt, aSide: Side, b: Pt, bSide: Side, boxes: readonly Box[]): Pt[] | null {
    const a1 = { x: a.x + (aSide === 'r' ? STUB : -STUB), y: a.y };
    const b1 = { x: b.x + (bSide === 'r' ? STUB : -STUB), y: b.y };
    let minX = Math.min(a1.x, b1.x);
    let minY = Math.min(a1.y, b1.y);
    let maxX = Math.max(a1.x, b1.x);
    let maxY = Math.max(a1.y, b1.y);
    for (const r of boxes) {
        minX = Math.min(minX, r.x);
        minY = Math.min(minY, r.y);
        maxX = Math.max(maxX, r.x + r.w);
        maxY = Math.max(maxY, r.y + r.h);
    }
    const margin = GRID * 4;
    // The grid lies on the start's row, so the first run needs no straightening.
    const ox = Math.floor((minX - margin - a1.x) / GRID) * GRID + a1.x;
    const oy = Math.floor((minY - margin - a1.y) / GRID) * GRID + a1.y;
    const cols = Math.ceil((maxX + margin - ox) / GRID) + 1;
    const rows = Math.ceil((maxY + margin - oy) / GRID) + 1;
    if (cols * rows > MAX_CELLS) return null;

    const blocked = new Uint8Array(cols * rows);
    for (const r of boxes) {
        const i0 = Math.max(0, Math.ceil((r.x - PAD - ox) / GRID));
        const i1 = Math.min(cols - 1, Math.floor((r.x + r.w + PAD - ox) / GRID));
        const j0 = Math.max(0, Math.ceil((r.y - PAD - oy) / GRID));
        const j1 = Math.min(rows - 1, Math.floor((r.y + r.h + PAD - oy) / GRID));
        for (let j = j0; j <= j1; j++) blocked.fill(1, j * cols + i0, j * cols + i1 + 1);
    }
    const cellOf = (p: Pt): number => {
        const i = Math.min(cols - 1, Math.max(0, Math.round((p.x - ox) / GRID)));
        const j = Math.min(rows - 1, Math.max(0, Math.round((p.y - oy) / GRID)));
        return j * cols + i;
    };
    const start = cellOf(a1);
    const goal = cellOf(b1);
    blocked[start] = 0;
    blocked[goal] = 0;
    const startDir = aSide === 'r' ? 0 : 2;
    // The last run enters `b` from its outward side.
    const endDir = bSide === 'r' ? 2 : 0;

    const states = cols * rows * 4;
    const g = new Float64Array(states).fill(Infinity);
    const from = new Int32Array(states).fill(-1);
    const heap = new MinHeap();
    const gi = goal % cols;
    const gj = (goal - gi) / cols;
    const h = (cell: number): number => {
        const i = cell % cols;
        return Math.abs(i - gi) + Math.abs((cell - i) / cols - gj);
    };
    const s0 = start * 4 + startDir;
    g[s0] = 0;
    heap.push(s0, h(start));
    let best = Infinity;
    let bestState = -1;
    while (heap.size) {
        const [s, f] = heap.pop();
        if (f >= best) break;
        const cell = s >> 2;
        const dir = s & 3;
        const cost = g[s]!;
        if (cell === goal) {
            const total = cost + (dir === endDir ? 0 : TURN);
            if (total < best) {
                best = total;
                bestState = s;
            }
            continue;
        }
        const i = cell % cols;
        const j = (cell - i) / cols;
        for (let d = 0; d < 4; d++) {
            if (d === (dir ^ 2)) continue; // no doubling back
            const ni = i + DX[d]!;
            const nj = j + DY[d]!;
            if (ni < 0 || nj < 0 || ni >= cols || nj >= rows) continue;
            const next = nj * cols + ni;
            if (blocked[next]) continue;
            const ns = next * 4 + d;
            const nc = cost + 1 + (d === dir ? 0 : TURN);
            if (nc >= g[ns]!) continue;
            g[ns] = nc;
            from[ns] = s;
            heap.push(ns, nc + h(next));
        }
    }
    if (bestState < 0) return null;

    const cells: number[] = [];
    for (let s = bestState; s >= 0; s = from[s]!) cells.push(s >> 2);
    cells.reverse();
    const pts: Pt[] = cells.map((cell) => {
        const i = cell % cols;
        return { x: ox + i * GRID, y: oy + ((cell - i) / cols) * GRID };
    });
    // The last run lands on `b`'s own row: move the grid points of that run onto it.
    let k = pts.length - 1;
    const lastY = pts[k]!.y;
    while (k >= 0 && pts[k]!.y === lastY) pts[k--]!.y = b.y;
    return corners([a, ...pts, b]);
}

/** Only the points where the path turns, with its two ends. */
export function corners(pts: readonly Pt[]): Pt[] {
    const out: Pt[] = [];
    for (const p of pts) {
        const last = out[out.length - 1];
        if (last && last.x === p.x && last.y === p.y) continue;
        const prev = out[out.length - 2];
        if (last && prev && ((prev.x === last.x && last.x === p.x) || (prev.y === last.y && last.y === p.y))) out[out.length - 1] = p;
        else out.push(p);
    }
    return out;
}

/** An SVG path through `pts` with its bends rounded to `radius`. */
export function roundedPath(pts: readonly Pt[], radius = 10): string {
    if (pts.length < 2) return '';
    let d = `M${pts[0]!.x} ${pts[0]!.y}`;
    for (let i = 1; i < pts.length - 1; i++) {
        const p = pts[i - 1]!;
        const c = pts[i]!;
        const n = pts[i + 1]!;
        const r = Math.min(radius, Math.hypot(c.x - p.x, c.y - p.y) / 2, Math.hypot(n.x - c.x, n.y - c.y) / 2);
        const into = unit(p, c);
        const out = unit(c, n);
        d += ` L${c.x - into.x * r} ${c.y - into.y * r} Q${c.x} ${c.y} ${c.x + out.x * r} ${c.y + out.y * r}`;
    }
    const last = pts[pts.length - 1]!;
    return `${d} L${last.x} ${last.y}`;
}

/** The point halfway along the path. */
export function midpoint(pts: readonly Pt[]): Pt {
    let total = 0;
    for (let i = 1; i < pts.length; i++) total += Math.hypot(pts[i]!.x - pts[i - 1]!.x, pts[i]!.y - pts[i - 1]!.y);
    let left = total / 2;
    for (let i = 1; i < pts.length; i++) {
        const p = pts[i - 1]!;
        const q = pts[i]!;
        const len = Math.hypot(q.x - p.x, q.y - p.y);
        if (len >= left && len > 0) return { x: p.x + ((q.x - p.x) * left) / len, y: p.y + ((q.y - p.y) * left) / len };
        left -= len;
    }
    return pts[0] ?? { x: 0, y: 0 };
}

function unit(a: Pt, b: Pt): Pt {
    const len = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    return { x: (b.x - a.x) / len, y: (b.y - a.y) / len };
}

/** A binary min-heap of (state, priority). */
class MinHeap {
    private keys: number[] = [];
    private pri: number[] = [];
    get size(): number {
        return this.keys.length;
    }
    push(key: number, p: number): void {
        const k = this.keys;
        const q = this.pri;
        let i = k.length;
        k.push(key);
        q.push(p);
        while (i > 0) {
            const up = (i - 1) >> 1;
            if (q[up]! <= p) break;
            k[i] = k[up]!;
            q[i] = q[up]!;
            i = up;
        }
        k[i] = key;
        q[i] = p;
    }
    pop(): [number, number] {
        const k = this.keys;
        const q = this.pri;
        const top: [number, number] = [k[0]!, q[0]!];
        const key = k.pop()!;
        const p = q.pop()!;
        const n = k.length;
        if (n) {
            let i = 0;
            for (;;) {
                const l = i * 2 + 1;
                if (l >= n) break;
                const c = l + 1 < n && q[l + 1]! < q[l]! ? l + 1 : l;
                if (q[c]! >= p) break;
                k[i] = k[c]!;
                q[i] = q[c]!;
                i = c;
            }
            k[i] = key;
            q[i] = p;
        }
        return top;
    }
}
