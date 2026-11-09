import { msg } from '../../i18n/message';
import type { MessageLike, Translator } from '../../i18n/types';
import { localizeNumberText } from '../../i18n/text';
import { Drawing, type AnchorSlot, type SerializedDrawing } from '../Drawing';
import type { DrawingPoint, Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { TEXT_SIZE_OPTIONS } from '../schema';
import { pointInBox, handleAt } from '../hittest';
import { VALID, INVALID } from '../../palette';
import { simulateTrade, type TradeSimulation } from '../tradeSimulation';

/** How the TP / SL labels express their distance from the entry. */
export type PositionOffsetUnit = 'price' | 'ticks' | 'percent';

export const OFFSET_UNIT_OPTIONS: ReadonlyArray<{ value: string; label: MessageLike }> = [
    { value: 'price', label: msg('drawing.position.unit.price', 'Price') },
    { value: 'ticks', label: msg('drawing.position.unit.ticks', 'Ticks') },
    { value: 'percent', label: msg('drawing.position.unit.percent', 'Percent') },
];

/** The trade a position describes, as a host needs it to open an order ticket. Prices are absolute;
 *  `x1` / `x2` are the left and right edge times. */
export interface PositionOrderRequest {
    id: string;
    side: 'buy' | 'sell';
    entry: number;
    tp: number;
    sl: number;
    x1: number;
    x2: number;
}

/** A price alert at a position's entry; `side` says which way the position trades. */
export interface PositionAlertRequest {
    id: string;
    side: 'buy' | 'sell';
    price: number;
    time: number;
}

/** Handle indices, in the order `handlePoints` returns them. */
export const POSITION_HANDLE = { move: 0, stop: 1, target: 2, width: 3 } as const;

/** Default zone fills carry their own opacity (an 8-digit hex), so the candles stay visible. */
const DEFAULT_PROFIT_FILL = `${VALID}33`;
const DEFAULT_LOSS_FILL = `${INVALID}33`;

/** Decimals a price step implies (`0.00001` → 5, `0.25` → 2, `5` → 0). */
function decimalsOf(step: number): number {
    if (!(step > 0) || !Number.isFinite(step)) return 0;
    const text = step.toString();
    const exp = /e-(\d+)$/.exec(text);
    if (exp) return Number(exp[1]);
    const dot = text.indexOf('.');
    return dot < 0 ? 0 : text.length - dot - 1;
}

/**
 * A trade plan on the chart: a profit zone (entry ↔ take profit) and a loss zone (entry ↔ stop
 * loss), stacked and sharing one width, split by the entry line. A Long keeps the profit zone
 * above the entry (TP > entry > SL); a Short keeps it below (SL > entry > TP) — the side is the
 * tool's identity and never flips.
 *
 * Anchors: `[entry, stop, target]`. The entry carries the left time; the stop and target share the
 * right time. Offsets and the R:R are always derived from the three prices.
 */
export abstract class PositionTool extends Drawing {
    abstract override readonly type: 'position' | 'shortposition';
    /** Which way the trade points. */
    abstract get side(): 'long' | 'short';

    /** A new position is sized to the plot: a fifth of its width and a tenth of its height per side, within sane bounds. */
    private static size(proj: Projector): { width: number; risk: number } {
        const clamp = (v: number, lo: number, hi: number): number => Math.min(Math.max(v, lo), hi);
        return { width: clamp(proj.width * 0.2, 80, 360), risk: clamp(proj.height * 0.1, 36, 140) };
    }

    // Declared with `!` so a field default never clobbers readProps (base constructor runs first).
    /** Price step of the symbol (0 = unknown). TP / SL snap to it and keep one step from the entry. */
    tick!: number;
    /** Fill of the profit zone, opacity included. */
    profitColor!: string;
    /** Fill of the loss zone, opacity included. */
    lossColor!: string;
    /** Master toggle for the TP / SL / R:R labels. */
    showText!: boolean;
    /** Unit of the TP / SL labels. */
    offsetUnit!: PositionOffsetUnit;

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        super(init);
        if (this.tick === undefined) this.tick = 0;
        if (this.profitColor === undefined) this.profitColor = DEFAULT_PROFIT_FILL;
        if (this.lossColor === undefined) this.lossColor = DEFAULT_LOSS_FILL;
        if (this.showText === undefined) this.showText = true;
        if (this.offsetUnit === undefined) this.offsetUnit = 'price';
        this.orient();
    }

    /** A position saved with its levels on the wrong side for its tool (the old single tool let the
     *  side float) is mirrored once, so the invariant holds from here on. */
    private orient(): void {
        const [entry, stop, target] = this.anchors;
        if (!entry || !stop || !target) return;
        const wantUp = this.side === 'long';
        if ((target.price > entry.price) !== wantUp && target.price !== entry.price) {
            [stop.price, target.price] = [target.price, stop.price];
        }
    }

    // ── levels ──

    private levels(): { entry: number; stop: number; target: number } | null {
        const [entry, stop, target] = this.anchors;
        if (!entry || !stop) return null;
        if (target) return { entry: entry.price, stop: stop.price, target: target.price };
        // A two-anchor legacy position: the second anchor is the target, the stop mirrors it.
        return { entry: entry.price, stop: 2 * entry.price - stop.price, target: stop.price };
    }

    /** The smallest distance TP / SL keep from the entry. */
    private gap(entry: number): number {
        return this.tick > 0 ? this.tick : Math.max(Math.abs(entry) * 1e-6, 1e-9);
    }

    private snap(price: number): number {
        if (!(this.tick > 0)) return price;
        return Number((Math.round(price / this.tick) * this.tick).toFixed(decimalsOf(this.tick) + 2));
    }

    /** Pull TP and SL back to their own side of the entry, one step away at the least. */
    private clamp(): void {
        const [entry, stop, target] = this.anchors;
        if (!entry || !stop || !target) return;
        const gap = this.gap(entry.price);
        const up = this.side === 'long';
        target.price = up ? Math.max(target.price, entry.price + gap) : Math.min(target.price, entry.price - gap);
        stop.price = up ? Math.min(stop.price, entry.price - gap) : Math.max(stop.price, entry.price + gap);
    }

    get entryPrice(): number {
        return this.anchors[0]?.price ?? 0;
    }
    set entryPrice(v: number) {
        const a = this.anchors[0];
        if (!a || !Number.isFinite(v)) return;
        const stop = this.anchors[1];
        const target = this.anchors[2];
        const dp = this.snap(v) - a.price;
        a.price += dp;
        if (stop && target) {
            stop.price += dp;
            target.price += dp;
        }
    }

    get stopPrice(): number {
        return this.anchors[1]?.price ?? 0;
    }
    set stopPrice(v: number) {
        const a = this.anchors[1];
        if (!a || !Number.isFinite(v)) return;
        a.price = this.snap(v);
        this.clamp();
    }

    get targetPrice(): number {
        return this.anchors[2]?.price ?? 0;
    }
    set targetPrice(v: number) {
        const a = this.anchors[2];
        if (!a || !Number.isFinite(v)) return;
        a.price = this.snap(v);
        this.clamp();
    }

    /** Distance from the entry to the take profit (always ≥ 0). */
    targetOffset(): number {
        const p = this.levels();
        return p ? Math.abs(p.target - p.entry) : 0;
    }

    /** Distance from the entry to the stop loss (always ≥ 0). */
    stopOffset(): number {
        const p = this.levels();
        return p ? Math.abs(p.entry - p.stop) : 0;
    }

    /** Reward ÷ risk (0 when the risk is degenerate). */
    rr(): number {
        const risk = this.stopOffset();
        return risk < 1e-12 ? 0 : this.targetOffset() / risk;
    }

    /** An offset as the label shows it, in the chosen unit and the symbol's decimals. */
    offsetText(offset: number, i18n?: Translator): string {
        const entry = this.levels()?.entry ?? 0;
        let text: string;
        if (this.offsetUnit === 'percent') text = `${entry !== 0 ? ((offset / Math.abs(entry)) * 100).toFixed(2) : '0.00'}%`;
        else if (this.offsetUnit === 'ticks' && this.tick > 0) text = String(Math.round(offset / this.tick));
        else {
            const decimals = this.tick > 0 ? decimalsOf(this.tick) : offset >= 100 ? 2 : offset >= 1 ? 3 : 5;
            text = offset.toFixed(decimals);
        }
        return localizeNumberText(text, i18n);
    }

    /** The plan for a limit order: buy for a Long, sell for a Short, entry as the limit price. */
    orderRequest(): PositionOrderRequest {
        const p = this.levels();
        return {
            id: this.id,
            side: this.side === 'long' ? 'buy' : 'sell',
            entry: p?.entry ?? 0,
            tp: p?.target ?? 0,
            sl: p?.stop ?? 0,
            x1: this.anchors[0]?.time ?? 0,
            x2: this.anchors[1]?.time ?? 0,
        };
    }

    /** An alert at the entry price. */
    alertRequest(): PositionAlertRequest {
        return { id: this.id, side: this.side === 'long' ? 'buy' : 'sell', price: this.levels()?.entry ?? 0, time: this.anchors[0]?.time ?? 0 };
    }

    targetLabel(i18n?: Translator): string {
        return this.offsetText(this.targetOffset(), i18n);
    }

    stopLabel(i18n?: Translator): string {
        return this.offsetText(this.stopOffset(), i18n);
    }

    ratioLabel(i18n?: Translator): string {
        return localizeNumberText(this.rr().toFixed(2), i18n);
    }

    // ── simulated outcome ──

    private simKey = '';
    private simValue: TradeSimulation | null = null;

    /** The trade this position would have made over the bars between its left and right edges: where it
     *  filled and where it left. Derived from the bars, never stored; recomputed when a level, an edge or the bars change. */
    simulate(proj: Projector): TradeSimulation | null {
        const p = this.levels();
        const left = this.anchors[0];
        const right = this.anchors[1];
        if (!p || !left || !right || !proj.barsInRange) return null;
        const signature = proj.barsSignature?.();
        const key = signature == null ? '' : `${p.entry}|${p.target}|${p.stop}|${left.time}|${right.time}|${signature}`;
        if (key !== '' && key === this.simKey) return this.simValue;
        const bars = proj.barsInRange(Math.min(left.time, right.time), Math.max(left.time, right.time));
        this.simValue = simulateTrade(this.side, p.entry, p.target, p.stop, bars);
        this.simKey = key;
        return this.simValue;
    }

    // ── placement + editing ──

    anchorSchema(): { min: number; max: number; slots: AnchorSlot[] } {
        // One click places the entry; onPlaced expands it into entry / stop / target.
        return {
            min: 1,
            max: 1,
            slots: [
                { role: 'entry', free: 'both' },
                { role: 'stop', free: 'y' },
                { role: 'target', free: 'y' },
            ],
        };
    }

    override onPlaced(proj: Projector): void {
        const e = this.anchors[0];
        if (!e) return;
        if (proj.tickSize && proj.tickSize > 0) this.tick = proj.tickSize;
        const ex = proj.xOf(e.time);
        const ey = proj.yOf(e.price, this.paneId);
        if (ey == null) return;
        const up = this.side === 'long' ? -1 : 1; // screen y grows downward
        const { width, risk } = PositionTool.size(proj);
        const endTime = proj.pxToPoint(ex + width, ey, this.paneId).time;
        const entry = this.snap(e.price);
        const target = this.snap(proj.pxToPoint(ex, ey + up * risk, this.paneId).price);
        const stop = this.snap(proj.pxToPoint(ex, ey - up * risk, this.paneId).price);
        this.anchors = [
            { time: e.time, price: entry },
            { time: endTime, price: stop },
            { time: endTime, price: target },
        ];
        this.clamp();
    }

    override dragHandle(index: number, pt: { time: number; price: number }, proj?: Projector): void {
        const [entry, stop, target] = this.anchors;
        if (!entry || !stop || !target) return;
        if (index === POSITION_HANDLE.move) {
            const dp = this.snap(pt.price) - entry.price;
            // Move by pixels, not by a time delta: a weekend gap is one bar wide, so a plain time shift
            // would stretch the position when its right edge sits across one.
            const dx = proj ? proj.xOf(pt.time) - proj.xOf(entry.time) : 0;
            const dt = pt.time - entry.time;
            for (const a of this.anchors) {
                const y = proj ? proj.yOf(a.price, this.paneId) : null;
                a.time = proj && y != null && a !== entry ? proj.pxToPoint(proj.xOf(a.time) + dx, y, this.paneId).time : a.time + dt;
                a.price += dp;
            }
        } else if (index === POSITION_HANDLE.stop) stop.price = this.snap(pt.price);
        else if (index === POSITION_HANDLE.target) target.price = this.snap(pt.price);
        else if (index === POSITION_HANDLE.width) {
            if (pt.time > entry.time) stop.time = target.time = pt.time; // the right edge stays right of the left
        }
        this.clamp();
    }

    /** A whole-body drag moves entry, stop and target by one tick-snapped price step. */
    override translateBody(dt: number, dp: number, orig: DrawingPoint[]): DrawingPoint[] {
        const entry = orig[0];
        const step = entry ? this.snap(entry.price + dp) - entry.price : dp;
        return super.translateBody(dt, step, orig);
    }

    /** The side handles slide vertically, the left circle moves the whole position, the right edge
     *  stretches it in time. */
    override handleCursor(index: number): string | null {
        if (index === POSITION_HANDLE.move) return 'move';
        if (index === POSITION_HANDLE.width) return 'ew-resize';
        return index >= 0 ? 'ns-resize' : null;
    }

    // ── geometry ──

    /** Pixel layout for the painter: the x-range and each level's y. */
    layout(proj: Projector): { x1: number; x2: number; ey: number; sy: number; ty: number } | null {
        const pts = this.handlePoints(proj);
        if (pts.length < 4) return null;
        return { x1: pts[0]![0], x2: pts[3]![0], ey: pts[0]![1], sy: pts[1]![1], ty: pts[2]![1] };
    }

    hitTest(px: number, py: number, proj: Projector, tol: number): boolean {
        const b = this.layout(proj);
        if (!b) return false;
        return pointInBox(px, py, b.x1, Math.min(b.ey, b.sy, b.ty), b.x2, Math.max(b.ey, b.sy, b.ty), tol);
    }

    handlePoints(proj: Projector): Array<[number, number]> {
        const p = this.levels();
        const entry = this.anchors[0];
        const right = this.anchors[1];
        if (!p || !entry || !right) return [];
        const ey = proj.yOf(p.entry, this.paneId);
        const sy = proj.yOf(p.stop, this.paneId);
        const ty = proj.yOf(p.target, this.paneId);
        if (ey == null || sy == null || ty == null) return [];
        const x1 = proj.xOf(entry.time);
        const x2 = proj.xOf(right.time);
        // Move (entry), stop and target share the left edge; the width handle sits on the right edge.
        return [[x1, ey], [x1, sy], [x1, ty], [x2, ey]];
    }

    hitHandle(px: number, py: number, proj: Projector, tol: number): number {
        return handleAt(px, py, this.handlePoints(proj), tol + 8);
    }

    bounds(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const b = this.layout(proj);
        if (!b) return null;
        const y = Math.min(b.ey, b.sy, b.ty);
        return { x: Math.min(b.x1, b.x2), y, w: Math.abs(b.x2 - b.x1), h: Math.max(b.ey, b.sy, b.ty) - y };
    }

    priceRange(): { min: number; max: number } | null {
        const p = this.levels();
        return p ? { min: Math.min(p.entry, p.stop, p.target), max: Math.max(p.entry, p.stop, p.target) } : null;
    }

    schema(): SettingsSchema {
        return {
            fields: [
                { path: 'entryPrice', label: msg('drawing.position.entryPrice', 'Entry price'), kind: 'number', group: 'behavior' },
                { path: 'targetPrice', label: msg('drawing.position.targetPrice', 'Take profit price'), kind: 'number', group: 'behavior' },
                { path: 'stopPrice', label: msg('drawing.position.stopPrice', 'Stop loss price'), kind: 'number', group: 'behavior' },
                { path: 'offsetUnit', label: msg('drawing.position.offsetUnit', 'Label unit'), kind: 'select', options: OFFSET_UNIT_OPTIONS, group: 'behavior' },
                { path: 'showText', label: msg('drawing.position.showLabels', 'Show labels'), kind: 'boolean', group: 'behavior' },
                { path: 'profitColor', label: msg('drawing.position.profitColor', 'Profit zone'), kind: 'color', group: 'fill' },
                { path: 'lossColor', label: msg('drawing.position.lossColor', 'Loss zone'), kind: 'color', group: 'fill' },
                { path: 'style.activeProfitFill', label: msg('drawing.position.activeProfitFill', 'Winning trade'), kind: 'color', group: 'fill' },
                { path: 'style.activeProfitOpacity', label: msg('drawing.position.activeProfitOpacity', 'Winning trade opacity'), kind: 'opacity', min: 0, max: 1, step: 0.05, group: 'fill' },
                { path: 'style.activeLossFill', label: msg('drawing.position.activeLossFill', 'Losing trade'), kind: 'color', group: 'fill' },
                { path: 'style.activeLossOpacity', label: msg('drawing.position.activeLossOpacity', 'Losing trade opacity'), kind: 'opacity', min: 0, max: 1, step: 0.05, group: 'fill' },
                { path: 'text.color', label: msg('drawing.position.textColor', 'Text color'), kind: 'color', group: 'text' },
                { path: 'text.size', label: msg('drawing.position.textSize', 'Text size'), kind: 'select', options: TEXT_SIZE_OPTIONS, group: 'text' },
            ],
        };
    }

    protected override writeProps(): Record<string, unknown> {
        return {
            tick: this.tick,
            fills: 2,
            profitColor: this.profitColor,
            lossColor: this.lossColor,
            showText: this.showText,
            offsetUnit: this.offsetUnit,
        };
    }

    protected override readProps(props: Record<string, unknown>): void {
        if (typeof props.tick === 'number' && Number.isFinite(props.tick) && props.tick >= 0) this.tick = props.tick;
        if (typeof props.showText === 'boolean') this.showText = props.showText;
        if (props.offsetUnit === 'price' || props.offsetUnit === 'ticks' || props.offsetUnit === 'percent') this.offsetUnit = props.offsetUnit;
        // Fills saved before `fills: 2` were opaque base colors painted at a fixed wash; give them
        // that opacity once so old positions look the same.
        const legacy = (c: string): string => (props.fills === 2 || !/^#[0-9a-f]{6}$/i.test(c) ? c : `${c}33`);
        if (typeof props.profitColor === 'string') this.profitColor = legacy(props.profitColor);
        if (typeof props.lossColor === 'string') this.lossColor = legacy(props.lossColor);
    }
}

/** Long: the profit zone sits above the entry. */
export class LongPosition extends PositionTool {
    override readonly type = 'position' as const;
    get side(): 'long' {
        return 'long';
    }
}

/** Short: the profit zone sits below the entry. */
export class ShortPosition extends PositionTool {
    override readonly type = 'shortposition' as const;
    get side(): 'short' {
        return 'short';
    }
}
