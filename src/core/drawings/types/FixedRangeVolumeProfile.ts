import { msg } from '../../i18n/message';
import { Drawing, type AnchorSlot, type SerializedDrawing } from '../Drawing';
import type { LineStyle } from '../../model/series';
import type { Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { LINE_STYLE_OPTIONS } from '../schema';
import { pointInPolygon, handleAt, distToSegment } from '../hittest';
import { onScreenSpan } from '../onScreen';
import { ACCENT, BEARISH, BULLISH, NEUTRAL } from '../../palette';

/** One OHLCV bar the fixed-range profile buckets (estimation uses O/H/L/C + volume). */
export interface FrvpBar {
    time: number;
    open: number;
    high: number;
    low: number;
    close: number;
    volume: number;
}

/** One profile row: `[price, price + rowH)` with the up/down volume that landed in it. */
export interface FrvpRow {
    /** The row's LOWER price bound. */
    price: number;
    up: number;
    down: number;
}

/** The bucketed fixed-range volume-by-price profile. */
export interface FrvpProfile {
    rows: FrvpRow[];
    rowH: number;
    min: number;
    maxTotal: number;
    poc: number;
    vaFrom: number;
    vaTo: number;
}

/** One sample of a developing level (POC / VA edge) at a bar's time. */
export interface FrvpDevelopingPoint {
    time: number;
    price: number;
}

/** Cosmetics + behavior for the fixed-range volume profile (round-trips through `props`). */
export interface FrvpStyle {
    /** Number of equal-height price rows. */
    rows: number;
    /** Value-area coverage as a percent of total volume (0–100). */
    valueAreaPct: number;
    /** Profile width as a percent of the anchor time-span (0–100). */
    widthPct: number;
    /** Which side of the range the histogram grows from. */
    anchor: 'left' | 'right';
    volumeMode: 'updown' | 'total' | 'delta';
    showProfile: boolean;
    showValues: boolean;
    /** Buy / up volume outside the value area (typically translucent). */
    upColor: string;
    /** Sell / down volume outside the value area (typically translucent). */
    downColor: string;
    /** Buy / up volume inside the value area. */
    vaUpColor: string;
    /** Sell / down volume inside the value area. */
    vaDownColor: string;
    showVah: boolean;
    vahColor: string;
    vahStyle: LineStyle;
    showVal: boolean;
    valColor: string;
    valStyle: LineStyle;
    showPoc: boolean;
    /** `undefined` ⇒ the theme's contrast ink (white on dark, black on light), resolved at
     *  paint time so it follows theme switches live; a set color always wins. */
    pocColor?: string;
    pocStyle: LineStyle;
    showDevelopingPoc: boolean;
    developingPocColor: string;
    developingPocStyle: LineStyle;
    showDevelopingVa: boolean;
    developingVaColor: string;
    developingVaStyle: LineStyle;
    /** Keep the VAH, VAL and POC prices marked on the price scale. */
    priceLabels: boolean;
}

/** Value-area fills at 25% transparency; outside-VA fills at 60% transparency — the value
 *  area is the profile's emphasized region, the tails around it recede. */
const OUTSIDE_UP = `${BULLISH}66`;
const OUTSIDE_DOWN = `${BEARISH}66`;
const VA_UP = `${BULLISH}BF`;
const VA_DOWN = `${BEARISH}BF`;

function defaultFrvpStyle(): FrvpStyle {
    return {
        rows: 24,
        valueAreaPct: 70,
        widthPct: 30,
        anchor: 'left',
        volumeMode: 'updown',
        showProfile: true,
        showValues: false,
        upColor: OUTSIDE_UP,
        downColor: OUTSIDE_DOWN,
        vaUpColor: VA_UP,
        vaDownColor: VA_DOWN,
        showVah: true,
        vahColor: NEUTRAL,
        vahStyle: 'solid',
        showVal: true,
        valColor: NEUTRAL,
        valStyle: 'solid',
        showPoc: true,
        pocColor: undefined, // theme contrast ink until the user picks a color
        pocStyle: 'solid',
        showDevelopingPoc: false,
        developingPocColor: ACCENT,
        developingPocStyle: 'dotted',
        showDevelopingVa: false,
        developingVaColor: ACCENT,
        developingVaStyle: 'dotted',
        priceLabels: false,
    };
}

function levelPrices(profile: FrvpCompute['profile']): { vahPrice: number; valPrice: number; pocPrice: number } {
    return {
        vahPrice: profile.rows[profile.vaTo]!.price + profile.rowH,
        valPrice: profile.rows[profile.vaFrom]!.price,
        pocPrice: profile.rows[profile.poc]!.price + profile.rowH / 2,
    };
}

function clampIndex(k: number, n: number): number {
    return k < 0 ? 0 : k >= n ? n - 1 : k;
}

/**
 * Grow the value area from the POC by repeatedly absorbing the larger adjacent row until
 * accumulated volume covers `valueAreaFrac` of the total.
 */
function growValueArea(rows: readonly FrvpRow[], poc: number, valueAreaFrac: number): { vaFrom: number; vaTo: number } {
    const n = rows.length;
    let total = 0;
    let maxTotal = 0;
    for (let k = 0; k < n; k += 1) {
        const t = rows[k]!.up + rows[k]!.down;
        total += t;
        if (t > maxTotal) maxTotal = t;
    }
    const target = total * Math.min(1, Math.max(0, valueAreaFrac));
    let vaFrom = poc;
    let vaTo = poc;
    let acc = maxTotal;
    while (acc < target && (vaFrom > 0 || vaTo < n - 1)) {
        const below = vaFrom > 0 ? rows[vaFrom - 1]!.up + rows[vaFrom - 1]!.down : -1;
        const above = vaTo < n - 1 ? rows[vaTo + 1]!.up + rows[vaTo + 1]!.down : -1;
        if (above > below) {
            vaTo += 1;
            acc += above;
        } else {
            vaFrom -= 1;
            acc += below;
        }
    }
    return { vaFrom, vaTo };
}

/** Spread one bar's volume over the rows its high–low range crosses, each row taking the share
 *  of the range inside it; a bar with no range puts it all in its one row. */
function accumulateBar(rows: FrvpRow[], min: number, rowH: number, bar: FrvpBar): void {
    const v = bar.volume;
    if (!(v > 0)) return;
    const n = rows.length;
    const side = bar.close >= bar.open ? 'up' : 'down';
    const lo = Math.min(bar.low, bar.high);
    const hi = Math.max(bar.low, bar.high);
    const from = clampIndex(Math.floor((lo - min) / rowH), n);
    const to = clampIndex(Math.floor((hi - min) / rowH), n);
    if (hi <= lo || from === to) {
        rows[from]![side] += v;
        return;
    }
    for (let k = from; k <= to; k += 1) {
        const bottom = min + k * rowH;
        const inside = Math.min(hi, bottom + rowH) - Math.max(lo, bottom);
        if (inside > 0) rows[k]![side] += (v * inside) / (hi - lo);
    }
}

/** POC index + max row total, or null when every row is empty. */
function findPoc(rows: readonly FrvpRow[]): { poc: number; maxTotal: number } | null {
    let maxTotal = 0;
    let poc = 0;
    for (let k = 0; k < rows.length; k += 1) {
        const t = rows[k]!.up + rows[k]!.down;
        if (t > maxTotal) {
            maxTotal = t;
            poc = k;
        }
    }
    return maxTotal > 0 ? { poc, maxTotal } : null;
}

/**
 * Volume profile over equal-height price rows: each bar's volume spreads across its high–low
 * range, so every row the bar crossed gets its share and the total is conserved. Volume is
 * split up/down by bar direction (`close >= open`). Returns null when the window holds no volume.
 */
export function buildEstimatedProfile(
    bars: readonly FrvpBar[],
    rowCount: number,
    valueAreaFrac: number,
): FrvpProfile | null {
    let min = Infinity;
    let max = -Infinity;
    for (const b of bars) {
        if (!(b.volume > 0)) continue;
        if (b.low < min) min = b.low;
        if (b.high > max) max = b.high;
    }
    if (!Number.isFinite(min)) return null;

    const n = max > min ? Math.max(1, Math.round(rowCount)) : 1;
    const rowH = max > min ? (max - min) / n : 1;
    const rows: FrvpRow[] = Array.from({ length: n }, (_, k) => ({ price: min + k * rowH, up: 0, down: 0 }));

    for (const b of bars) accumulateBar(rows, min, rowH, b);

    const pocInfo = findPoc(rows);
    if (!pocInfo) return null;
    const { poc, maxTotal } = pocInfo;
    const { vaFrom, vaTo } = growValueArea(rows, poc, valueAreaFrac);
    return { rows, rowH, min, maxTotal, poc, vaFrom, vaTo };
}

/** Full compute for paint: the final profile plus optional developing POC / VA polylines. */
export interface FrvpCompute {
    profile: FrvpProfile;
    /** Mid-price of the POC row after each successive bar. */
    developingPoc: FrvpDevelopingPoint[];
    /** Top of the value area after each successive bar. */
    developingVaHigh: FrvpDevelopingPoint[];
    /** Bottom of the value area after each successive bar. */
    developingVaLow: FrvpDevelopingPoint[];
}

/**
 * Build the fixed-range profile over `bars` and (when requested) the developing POC / VA
 * series. Developing levels accumulate into the **final** price grid bar-by-bar (same
 * min / rowH / row count as the finished profile) — so the lines track how POC and the
 * value area evolve as the range fills, rather than re-bucketing a changing price span.
 */
export function computeFixedRangeProfile(
    bars: readonly FrvpBar[],
    rowCount: number,
    valueAreaFrac: number,
    wantDeveloping: boolean,
): FrvpCompute | null {
    const profile = buildEstimatedProfile(bars, rowCount, valueAreaFrac);
    if (!profile) return null;
    if (!wantDeveloping || bars.length < 1) {
        return { profile, developingPoc: [], developingVaHigh: [], developingVaLow: [] };
    }

    const { min, rowH } = profile;
    const n = profile.rows.length;
    const rows: FrvpRow[] = Array.from({ length: n }, (_, k) => ({ price: min + k * rowH, up: 0, down: 0 }));
    const developingPoc: FrvpDevelopingPoint[] = [];
    const developingVaHigh: FrvpDevelopingPoint[] = [];
    const developingVaLow: FrvpDevelopingPoint[] = [];

    for (const bar of bars) {
        accumulateBar(rows, min, rowH, bar);
        const pocInfo = findPoc(rows);
        if (!pocInfo) continue;
        const { poc } = pocInfo;
        const { vaFrom, vaTo } = growValueArea(rows, poc, valueAreaFrac);
        developingPoc.push({ time: bar.time, price: rows[poc]!.price + rowH / 2 });
        developingVaHigh.push({ time: bar.time, price: rows[vaTo]!.price + rowH });
        developingVaLow.push({ time: bar.time, price: rows[vaFrom]!.price });
    }

    return { profile, developingPoc, developingVaHigh, developingVaLow };
}

/** Pixel geometry the painter / hit-test consume. */
export interface FrvpLayout {
    /** Left / right pixel edges of the time span. */
    x0: number;
    x1: number;
    /** Pixel edge the histogram is anchored to (left or right of the span). */
    anchorX: number;
    /** Pixel width of the largest row. */
    maxW: number;
    /** Sign: +1 grows right from `anchorX`, −1 grows left. */
    grow: 1 | -1;
    profile: FrvpProfile;
    /** Resolved y for each row's lower bound (length = rows + 1 for the top edge). */
    yEdges: number[];
    vahY: number | null;
    valY: number | null;
    pocY: number | null;
    developingPoc: Array<[number, number]>;
    developingVaHigh: Array<[number, number]>;
    developingVaLow: Array<[number, number]>;
}

/**
 * A **fixed-range volume profile**: two time anchors bound a range, and the tool buckets
 * bar volume into equal-height price rows (each bar's volume spread across its high–low
 * range). Histogram width, value
 * area, POC / VAH / VAL lines, and optional developing levels are data-driven — they
 * recompute live as an endpoint is dragged or new bars arrive, via {@link Projector.barsInRange}.
 */
export class FixedRangeVolumeProfile extends Drawing {
    readonly type: 'fixedrangevp' | 'anchoredvolumeprofile' = 'fixedrangevp';

    /** Cosmetics + behavior (seeded from defaults, persisted via props). */
    frvp!: FrvpStyle;

    private cachedRange: { min: number; max: number } | null = null;
    private cachedExtent: { min: number; max: number } | null = null;

    private computeKey = '';
    private computeValue: FrvpCompute | null = null;

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        super(init);
        if (!this.frvp) this.frvp = defaultFrvpStyle();
    }

    anchorSchema(): { min: number; max: number; slots: AnchorSlot[] } {
        if (this.type === 'anchoredvolumeprofile') {
            return { min: 1, max: 1, slots: [{ role: 'anchor', free: 'x' }] };
        }
        // Two points bound the time range; the profile ignores their price (data-driven),
        // so handles are constrained to horizontal moves — same UX as the regression channel.
        return { min: 2, max: 2, slots: [{ role: 'start', free: 'x' }, { role: 'end', free: 'x' }] };
    }

    /** Bars in the anchor time-range (inclusive), or null when either anchor / feed is missing. */
    private barsInSpan(proj: Projector): FrvpBar[] | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        const anchored = this.type === 'anchoredvolumeprofile';
        if (!a || (!anchored && !b)) return null;
        const from = anchored ? a.time : Math.min(a.time, b!.time);
        const to = anchored ? Number.POSITIVE_INFINITY : Math.max(a.time, b!.time);
        const raw = proj.barsInRange?.(from, to) ?? null;
        if (!raw || raw.length < 1) return null;
        if (anchored) {
            let last = a.time;
            for (const bar of raw) last = Math.max(last, bar.time);
            this.cachedExtent = { min: a.time, max: last };
        }
        return raw.map((bar) => ({
            time: bar.time,
            open: bar.open,
            high: bar.high,
            low: bar.low,
            close: bar.close,
            volume: bar.volume ?? 0,
        }));
    }

    /** Compute the profile (+ developing series when enabled), caching the price span for autoscale.
     *  Recomputed only when an anchor, a setting it depends on or the bars change. */
    compute(proj: Projector): FrvpCompute | null {
        const s = this.frvp;
        const wantDev = s.showDevelopingPoc || s.showDevelopingVa;
        const signature = proj.barsSignature?.();
        const key = signature == null ? '' : `${this.anchors[0]?.time}|${this.anchors[1]?.time}|${s.rows}|${s.valueAreaPct}|${wantDev}|${signature}`;
        if (key !== '' && key === this.computeKey) return this.computeValue;
        if (this.type === 'anchoredvolumeprofile') this.cachedExtent = null;
        const bars = this.barsInSpan(proj);
        const result = bars ? computeFixedRangeProfile(bars, s.rows, s.valueAreaPct / 100, wantDev) : null;
        if (result) {
            const { profile } = result;
            this.cachedRange = {
                min: profile.min,
                max: profile.min + profile.rowH * profile.rows.length,
            };
        }
        this.computeValue = result;
        this.computeKey = key;
        return result;
    }

    /** Resolve the compute to pixel geometry for the painter + hit-test. */
    layout(proj: Projector): FrvpLayout | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        const anchored = this.type === 'anchoredvolumeprofile';
        if (!a || (!anchored && !b)) return null;
        const computed = this.compute(proj);
        if (!computed) return null;
        const { profile } = computed;
        const t0 = anchored ? a.time : Math.min(a.time, b!.time);
        const t1 = anchored ? this.cachedExtent?.max : Math.max(a.time, b!.time);
        if (t1 == null) return null;
        const x0 = proj.xOf(t0);
        const x1 = proj.xOf(t1);
        const spanW = Math.abs(x1 - x0);
        const maxW = Math.max(1, (Math.min(100, Math.max(0, this.frvp.widthPct)) / 100) * spanW);
        const growRight = this.frvp.anchor === 'left';
        const anchorX = growRight ? Math.min(x0, x1) : Math.max(x0, x1);
        const grow: 1 | -1 = growRight ? 1 : -1;

        const yEdges: number[] = [];
        for (let k = 0; k <= profile.rows.length; k += 1) {
            const y = proj.yOf(profile.min + k * profile.rowH, this.paneId);
            if (y == null) return null;
            yEdges.push(y);
        }

        const yAt = (price: number): number | null => proj.yOf(price, this.paneId);
        const { vahPrice, valPrice, pocPrice } = levelPrices(profile);

        const toPoly = (pts: readonly FrvpDevelopingPoint[], style: LineStyle): Array<[number, number]> => {
            const out: Array<[number, number]> = [];
            const [start, end] = onScreenSpan(pts.length, (i) => pts[i]!.time, proj);
            // Dashes restart at a line's first point: drop the off-screen head only from a solid line.
            for (let i = style === 'solid' ? start : 0; i < end; i += 1) {
                const p = pts[i]!;
                const y = yAt(p.price);
                if (y == null) continue;
                out.push([proj.xOf(p.time), y]);
            }
            return out;
        };

        return {
            x0: Math.min(x0, x1),
            x1: Math.max(x0, x1),
            anchorX,
            maxW,
            grow,
            profile,
            yEdges,
            vahY: yAt(vahPrice),
            valY: yAt(valPrice),
            pocY: yAt(pocPrice),
            developingPoc: toPoly(computed.developingPoc, this.frvp.developingPocStyle),
            developingVaHigh: toPoly(computed.developingVaHigh, this.frvp.developingVaStyle),
            developingVaLow: toPoly(computed.developingVaLow, this.frvp.developingVaStyle),
        };
    }

    hitTest(px: number, py: number, proj: Projector, tol: number): boolean {
        const L = this.layout(proj);
        if (!L) return false;
        // Hit the histogram's bounding box (anchored strip covering the full price span).
        const left = L.grow === 1 ? L.anchorX : L.anchorX - L.maxW;
        const right = L.grow === 1 ? L.anchorX + L.maxW : L.anchorX;
        const yLo = Math.min(L.yEdges[0]!, L.yEdges[L.yEdges.length - 1]!);
        const yHi = Math.max(L.yEdges[0]!, L.yEdges[L.yEdges.length - 1]!);
        if (pointInPolygon(px, py, [
            [left, yLo],
            [right, yLo],
            [right, yHi],
            [left, yHi],
        ])) return true;
        // Also hit the horizontal levels and developing polylines.
        const hLines: Array<[number, number | null]> = [
            [L.x0, L.vahY],
            [L.x0, L.valY],
            [L.x0, L.pocY],
        ];
        for (const [, y] of hLines) {
            if (y != null && distToSegment(px, py, L.x0, y, L.x1, y) <= tol) return true;
        }
        for (const poly of [L.developingPoc, L.developingVaHigh, L.developingVaLow]) {
            for (let i = 1; i < poly.length; i += 1) {
                if (distToSegment(px, py, poly[i - 1]![0], poly[i - 1]![1], poly[i]![0], poly[i]![1]) <= tol) return true;
            }
        }
        return false;
    }

    handlePoints(proj: Projector): Array<[number, number]> {
        const L = this.layout(proj);
        if (this.type === 'anchoredvolumeprofile') {
            const a = this.anchors[0];
            if (!a) return [];
            const y = L?.pocY ?? proj.yOf(a.price, this.paneId);
            return y == null ? [] : [[proj.xOf(a.time), y]];
        }
        if (L && L.pocY != null) return [[L.x0, L.pocY], [L.x1, L.pocY]];
        const pts: Array<[number, number]> = [];
        for (const a of this.anchors) {
            const y = proj.yOf(a.price, this.paneId);
            if (y == null) return [];
            pts.push([proj.xOf(a.time), y]);
        }
        return pts;
    }

    hitHandle(px: number, py: number, proj: Projector, tol: number): number {
        return handleAt(px, py, this.handlePoints(proj), tol + 3);
    }

    bounds(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const L = this.layout(proj);
        if (!L) return null;
        const left = Math.min(L.x0, L.grow === 1 ? L.anchorX : L.anchorX - L.maxW);
        const right = Math.max(L.x1, L.grow === 1 ? L.anchorX + L.maxW : L.anchorX);
        const yLo = Math.min(L.yEdges[0]!, L.yEdges[L.yEdges.length - 1]!);
        const yHi = Math.max(L.yEdges[0]!, L.yEdges[L.yEdges.length - 1]!);
        return { x: left, y: yLo, w: right - left, h: yHi - yLo };
    }

    priceRange(): { min: number; max: number } | null {
        if (this.cachedRange) return this.cachedRange;
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return null;
        return { min: Math.min(a.price, b.price), max: Math.max(a.price, b.price) };
    }

    /** The shown VAH, VAL and POC of the last computed profile, with their colors. */
    private axisLevels(): Array<{ price: number; color: string | undefined }> {
        const s = this.frvp;
        const profile = this.computeValue?.profile;
        if (!s.priceLabels || !profile || profile.rows.length === 0) return [];
        const { vahPrice, valPrice, pocPrice } = levelPrices(profile);
        const out: Array<{ price: number; color: string | undefined }> = [];
        if (s.showVah) out.push({ price: vahPrice, color: s.vahColor });
        if (s.showVal) out.push({ price: valPrice, color: s.valColor });
        if (s.showPoc) out.push({ price: pocPrice, color: s.pocColor });
        return out;
    }

    override axisPrices(): number[] {
        return this.axisLevels().map((l) => l.price);
    }

    override axisPriceColor(i: number, ink: string): string | undefined {
        return this.axisLevels()[i]?.color ?? ink;
    }

    override timeExtent(): { min: number; max: number } | null {
        if (this.type !== 'anchoredvolumeprofile') return super.timeExtent();
        const a = this.anchors[0];
        return a ? { min: a.time, max: Number.POSITIVE_INFINITY } : null;
    }

    schema(): SettingsSchema {
        // All FRVP controls live in the gear panel: the counting on its Inputs tab, the look on Style.
        return {
            fields: [
                // Inputs: what the profile counts.
                { path: 'frvp.rows', label: msg('drawing.fixedrangevp.frvpRows', 'Row size'), kind: 'number', min: 1, max: 500, step: 1, group: 'behavior' },
                {
                    path: 'frvp.volumeMode',
                    label: msg('drawing.fixedrangevp.volumeMode', 'Volume'),
                    kind: 'select',
                    options: [
                        { value: 'updown', label: msg('drawing.fixedrangevp.volumeMode.updown', 'Up/Down') },
                        { value: 'total', label: msg('drawing.fixedrangevp.volumeMode.total', 'Total') },
                        { value: 'delta', label: msg('drawing.fixedrangevp.volumeMode.delta', 'Delta') },
                    ],
                    group: 'behavior',
                },
                { path: 'frvp.valueAreaPct', label: msg('drawing.fixedrangevp.frvpValueAreaPct', 'Value area %'), kind: 'number', min: 0, max: 100, step: 1, group: 'behavior' },
                // Style: how it draws.
                { path: 'frvp.showProfile', label: msg('drawing.fixedrangevp.showProfile', 'Volume profile'), kind: 'boolean', group: 'fill' },
                { path: 'frvp.widthPct', label: msg('drawing.fixedrangevp.frvpWidthPct', 'Width %'), kind: 'number', min: 0, max: 100, step: 1, group: 'fill' },
                {
                    path: 'frvp.anchor',
                    label: msg('drawing.fixedrangevp.frvpAnchor', 'Placement'),
                    kind: 'select',
                    options: [
                        { value: 'right', label: msg('drawing.fixedrangevp.option.right', 'Right') },
                        { value: 'left', label: msg('drawing.fixedrangevp.option.left', 'Left') },
                    ],
                    group: 'fill',
                },
                { path: 'frvp.upColor', label: msg('drawing.fixedrangevp.frvpUpColor', 'Up Volume'), rowLabel: msg('drawing.fixedrangevp.volumeColors', 'Up/Down'), kind: 'color', group: 'fill' },
                { path: 'frvp.downColor', label: msg('drawing.fixedrangevp.frvpDownColor', 'Down Volume'), kind: 'color', group: 'fill' },
                { path: 'frvp.vaUpColor', label: msg('drawing.fixedrangevp.frvpVaUpColor', 'Value Area Up'), rowLabel: msg('drawing.fixedrangevp.valueAreaColors', 'Value area'), kind: 'color', group: 'fill' },
                { path: 'frvp.vaDownColor', label: msg('drawing.fixedrangevp.frvpVaDownColor', 'Value Area Down'), kind: 'color', group: 'fill' },
                { path: 'frvp.showValues', label: msg('drawing.fixedrangevp.showValues', 'Values'), kind: 'boolean', group: 'text' },
                // Each level: its switch, then its color and dash (one row, named after the switch).
                { path: 'frvp.showPoc', label: msg('drawing.fixedrangevp.frvpShowPoc', 'POC'), kind: 'boolean', group: 'line' },
                { path: 'frvp.pocColor', label: msg('drawing.fixedrangevp.frvpPocColor', 'POC color'), rowLabel: msg('drawing.fixedrangevp.frvpShowPoc', 'POC'), kind: 'color', group: 'line' },
                { path: 'frvp.pocStyle', label: msg('drawing.fixedrangevp.frvpPocStyle', 'POC style'), kind: 'lineStyle', options: LINE_STYLE_OPTIONS, group: 'line' },
                { path: 'frvp.showVah', label: msg('drawing.fixedrangevp.frvpShowVah', 'VAH'), kind: 'boolean', group: 'line' },
                { path: 'frvp.vahColor', label: msg('drawing.fixedrangevp.frvpVahColor', 'VAH color'), rowLabel: msg('drawing.fixedrangevp.frvpShowVah', 'VAH'), kind: 'color', group: 'line' },
                { path: 'frvp.vahStyle', label: msg('drawing.fixedrangevp.frvpVahStyle', 'VAH style'), kind: 'lineStyle', options: LINE_STYLE_OPTIONS, group: 'line' },
                { path: 'frvp.showVal', label: msg('drawing.fixedrangevp.frvpShowVal', 'VAL'), kind: 'boolean', group: 'line' },
                { path: 'frvp.valColor', label: msg('drawing.fixedrangevp.frvpValColor', 'VAL color'), rowLabel: msg('drawing.fixedrangevp.frvpShowVal', 'VAL'), kind: 'color', group: 'line' },
                { path: 'frvp.valStyle', label: msg('drawing.fixedrangevp.frvpValStyle', 'VAL style'), kind: 'lineStyle', options: LINE_STYLE_OPTIONS, group: 'line' },
                { path: 'frvp.showDevelopingPoc', label: msg('drawing.fixedrangevp.frvpShowDevelopingPoc', 'Developing POC'), kind: 'boolean', group: 'line' },
                { path: 'frvp.developingPocColor', label: msg('drawing.fixedrangevp.frvpDevelopingPocColor', 'Developing POC color'), rowLabel: msg('drawing.fixedrangevp.frvpShowDevelopingPoc', 'Developing POC'), kind: 'color', group: 'line' },
                { path: 'frvp.developingPocStyle', label: msg('drawing.fixedrangevp.frvpDevelopingPocStyle', 'Developing POC style'), kind: 'lineStyle', options: LINE_STYLE_OPTIONS, group: 'line' },
                { path: 'frvp.showDevelopingVa', label: msg('drawing.fixedrangevp.frvpShowDevelopingVa', 'Developing VA'), kind: 'boolean', group: 'line' },
                { path: 'frvp.developingVaColor', label: msg('drawing.fixedrangevp.frvpDevelopingVaColor', 'Developing VA color'), rowLabel: msg('drawing.fixedrangevp.frvpShowDevelopingVa', 'Developing VA'), kind: 'color', group: 'line' },
                { path: 'frvp.developingVaStyle', label: msg('drawing.fixedrangevp.frvpDevelopingVaStyle', 'Developing VA style'), kind: 'lineStyle', options: LINE_STYLE_OPTIONS, group: 'line' },
                { path: 'frvp.priceLabels', label: msg('drawing.fixedrangevp.priceLabels', 'Labels on price scale'), kind: 'boolean', group: 'line' },
            ],
        };
    }

    protected override writeProps(): Record<string, unknown> {
        return { ...this.frvp };
    }

    protected override readProps(props: Record<string, unknown>): void {
        this.frvp = { ...defaultFrvpStyle(), ...(props as Partial<FrvpStyle>) };
    }
}

/** A one-click profile accumulated from its anchor through the latest available bar. */
export class AnchoredVolumeProfile extends FixedRangeVolumeProfile {
    override readonly type = 'anchoredvolumeprofile' as const;

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        super(init);
        if (init.props?.rows == null) this.frvp.rows = 400;
        if (init.props?.widthPct == null) this.frvp.widthPct = 30;
        if (init.props?.anchor == null) this.frvp.anchor = 'right';
        if (init.props?.priceLabels == null) this.frvp.priceLabels = true;
    }
}
