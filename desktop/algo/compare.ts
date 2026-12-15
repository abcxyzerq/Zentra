/**
 * Running several strategies side by side. Each picked strategy holds one color slot for as long as
 * it stays picked, so removing one never repaints the others.
 */

/** Most strategies one run compares: the palette has this many colors that stay apart. */
export const MAX_COMPARED = 6;

/**
 * The color slot (0 to {@link MAX_COMPARED} − 1) of each picked strategy: the one it had in `prev`
 * when still free, otherwise the lowest free slot, in pick order. Strategies past the cap get none.
 */
export function colorSlots(picked: readonly string[], prev: Readonly<Record<string, number>>): Record<string, number> {
    const out: Record<string, number> = {};
    const taken = new Set<number>();
    const ids = [...new Set(picked)].slice(0, MAX_COMPARED);
    for (const id of ids) {
        const slot = prev[id];
        if (slot !== undefined && Number.isInteger(slot) && slot >= 0 && slot < MAX_COMPARED && !taken.has(slot)) {
            out[id] = slot;
            taken.add(slot);
        }
    }
    for (const id of ids) {
        if (id in out) continue;
        let slot = 0;
        while (taken.has(slot)) slot += 1;
        out[id] = slot;
        taken.add(slot);
    }
    return out;
}

/**
 * Several markets' equity curves (money over the start, by time) summed on `steps` evenly spaced
 * times across all of them. A market holds its last value between points and 0 before its first.
 */
export function sumCurves(curves: ReadonlyArray<ReadonlyArray<{ x: number; y: number }>>, steps: number): Array<{ x: number; y: number }> {
    let lo = Infinity;
    let hi = -Infinity;
    for (const c of curves) {
        if (!c.length) continue;
        lo = Math.min(lo, c[0]!.x);
        hi = Math.max(hi, c[c.length - 1]!.x);
    }
    if (!(hi >= lo) || steps < 1) return [];
    const n = hi > lo ? Math.max(2, steps) : 1;
    const out = Array.from({ length: n }, (_, i) => ({ x: n === 1 ? lo : lo + ((hi - lo) * i) / (n - 1), y: 0 }));
    for (const c of curves) {
        let k = -1;
        for (const p of out) {
            while (k + 1 < c.length && c[k + 1]!.x <= p.x) k += 1;
            if (k >= 0) p.y += c[k]!.y;
        }
    }
    return out;
}

/** The deepest fall of a curve from its running high, as a share of `base + high` (0 to 1). */
export function curveDrawdown(curve: ReadonlyArray<{ y: number }>, base: number): number {
    let high = 0;
    let worst = 0;
    for (const p of curve) {
        if (p.y > high) high = p.y;
        const total = base + high;
        if (total > 0) worst = Math.max(worst, (high - p.y) / total);
    }
    return worst;
}

export interface SideFigures {
    net: number;
    trades: number;
    grossWin: number;
    grossLoss: number;
}

/** The trades opened before `split` and from it on, summed. */
export function splitTrades(trades: ReadonlyArray<{ openedAt: number; net: number }>, split: number): { is: SideFigures; oos: SideFigures } {
    const side = (): SideFigures => ({ net: 0, trades: 0, grossWin: 0, grossLoss: 0 });
    const out = { is: side(), oos: side() };
    for (const t of trades) {
        const s = t.openedAt < split ? out.is : out.oos;
        s.net += t.net;
        s.trades += 1;
        if (t.net > 0) s.grossWin += t.net;
        else s.grossLoss -= t.net;
    }
    return out;
}

/** Closed trades by exit reason, most first; reasons past `max - 1` fold into "Other". */
export function exitMix(reasons: ReadonlyArray<string>, max = 5): Array<{ reason: string; count: number }> {
    const counts = new Map<string, number>();
    for (const r of reasons) {
        const key = r.trim() || 'Other';
        counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    const sorted = [...counts].map(([reason, count]) => ({ reason, count })).sort((a, b) => b.count - a.count || a.reason.localeCompare(b.reason));
    if (sorted.length <= max) return sorted;
    const head = sorted.slice(0, max - 1);
    const rest = sorted.slice(max - 1).reduce((n, r) => n + r.count, 0);
    return [...head, { reason: 'Other', count: rest }];
}
