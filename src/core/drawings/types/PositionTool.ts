import { msg } from '../../i18n/message';
import type { MessageLike, Translator } from '../../i18n/types';
import { localizeNumberText, textOf } from '../../i18n/text';
import { formatSettingsOf } from '../../i18n/translator';
import { formatGrouped } from '../../format/numbers';
import { Drawing, type AnchorSlot, type SerializedDrawing } from '../Drawing';
import type { DrawingPoint, Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { TEXT_SIZE_OPTIONS } from '../schema';
import { pointInBox, handleAt } from '../hittest';
import { VALID, INVALID, NEUTRAL } from '../../palette';
import { simulateTrade, type TradeSimulation } from '../tradeSimulation';

/** The readouts a position's stats can show, in the order they read. */
export const POSITION_STATS = ['tpPrice', 'tpPercent', 'tpTicks', 'tpAmount', 'pl', 'qty', 'rr', 'slPrice', 'slPercent', 'slTicks', 'slAmount'] as const;
export type PositionStat = (typeof POSITION_STATS)[number];

export const POSITION_STAT_LABELS: Readonly<Record<PositionStat, MessageLike>> = {
    tpPrice: msg('drawing.position.stat.tpPrice', 'TP price offset'),
    tpPercent: msg('drawing.position.stat.tpPercent', 'TP percent offset'),
    tpTicks: msg('drawing.position.stat.tpTicks', 'TP tick offset'),
    tpAmount: msg('drawing.position.stat.tpAmount', 'TP amount'),
    pl: msg('drawing.position.stat.pl', 'Open/closed PnL'),
    qty: msg('drawing.position.stat.qty', 'Qty'),
    rr: msg('drawing.position.stat.rr', 'Risk/reward ratio'),
    slPrice: msg('drawing.position.stat.slPrice', 'SL price offset'),
    slPercent: msg('drawing.position.stat.slPercent', 'SL percent offset'),
    slTicks: msg('drawing.position.stat.slTicks', 'SL tick offset'),
    slAmount: msg('drawing.position.stat.slAmount', 'SL amount'),
};

/** Whether the risk is a share of the account or an amount of money. */
export type PositionRiskUnit = 'percent' | 'money';

export const RISK_UNIT_OPTIONS: ReadonlyArray<{ value: string; label: MessageLike }> = [
    { value: 'percent', label: msg('drawing.position.riskUnit.percent', '%') },
    { value: 'money', label: msg('drawing.position.riskUnit.money', 'Amount') },
];

/** Decimals of the quantity: `default` trims a 3-decimal reading, a digit fixes them. */
export const QTY_PRECISION_OPTIONS: ReadonlyArray<{ value: string; label: MessageLike }> = [
    { value: 'default', label: msg('drawing.position.qtyPrecision.default', 'Default') },
    ...['0', '1', '2', '3', '4', '5', '6', '7', '8'].map((v) => ({ value: v, label: v })),
];

const STAT_TEXT = {
    target: msg('drawing.position.label.target', 'Target: {value}'),
    stop: msg('drawing.position.label.stop', 'Stop: {value}'),
    amount: msg('drawing.position.label.amount', 'Amount: {value}'),
    openPnl: msg('drawing.position.label.openPnl', 'Open PnL: {value}'),
    closedPnl: msg('drawing.position.label.closedPnl', 'Closed PnL: {value}'),
    qty: msg('drawing.position.label.qty', 'Qty: {value}'),
    rr: msg('drawing.position.label.rr', 'Risk/reward ratio: {value}'),
};

/** The stats a position shows: one line by the target, one by the stop, and the trade's lines by the entry. */
export interface PositionStatsText {
    target: string | null;
    stop: string | null;
    middle: string[];
    /** The trade is losing (paint the entry lines in the loss color). */
    losing: boolean;
}

/** How far a dragged handle reaches, in pixels. */
const HANDLE_REACH = 7;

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
    const [mantissa, exp] = text.split('e');
    const decimals = mantissa!.split('.')[1]?.length ?? 0;
    return Math.max(0, decimals - Number(exp ?? 0)); // 1.5e-7: 1 + 7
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
    /** Money in the account the risk is taken from. */
    accountSize!: number;
    /** Units one lot holds: the quantity is counted in lots. */
    lotSize!: number;
    /** The risk: a percent of the account, or an amount (see `riskUnit`). */
    risk!: number;
    riskUnit!: PositionRiskUnit;
    /** `default`, or the number of decimals as text. */
    qtyPrecision!: string;
    /** Which readouts the stats show. */
    stats!: Record<PositionStat, boolean>;
    /** Stats without their names. */
    compact!: boolean;
    /** Stats stay on screen when the position is neither selected nor hovered. */
    alwaysShowStats!: boolean;
    /** Entry, target and stop marked on the price scale. */
    priceLabels!: boolean;

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        super(init);
        if (this.tick === undefined) this.tick = 0;
        if (this.profitColor === undefined) this.profitColor = DEFAULT_PROFIT_FILL;
        if (this.lossColor === undefined) this.lossColor = DEFAULT_LOSS_FILL;
        if (this.accountSize === undefined) this.accountSize = 1000;
        if (this.lotSize === undefined) this.lotSize = 1;
        if (this.risk === undefined) this.risk = 25;
        if (this.riskUnit === undefined) this.riskUnit = 'percent';
        if (this.qtyPrecision === undefined) this.qtyPrecision = 'default';
        if (this.stats === undefined) this.stats = Object.fromEntries(POSITION_STATS.map((k) => [k, true])) as Record<PositionStat, boolean>;
        if (this.compact === undefined) this.compact = false;
        if (this.alwaysShowStats === undefined) this.alwaysShowStats = false;
        if (this.priceLabels === undefined) this.priceLabels = true;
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
        a.price = this.snap(v);
        this.clamp();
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

    /** The target's distance from the entry in ticks (0 when the tick is unknown). */
    get targetTicks(): number {
        return this.tick > 0 ? Math.round(this.targetOffset() / this.tick) : 0;
    }
    set targetTicks(v: number) {
        if (!(this.tick > 0) || !Number.isFinite(v)) return;
        this.targetPrice = this.entryPrice + (this.side === 'long' ? 1 : -1) * Math.abs(v) * this.tick;
    }

    /** The stop's distance from the entry in ticks (0 when the tick is unknown). */
    get stopTicks(): number {
        return this.tick > 0 ? Math.round(this.stopOffset() / this.tick) : 0;
    }
    set stopTicks(v: number) {
        if (!(this.tick > 0) || !Number.isFinite(v)) return;
        this.stopPrice = this.entryPrice - (this.side === 'long' ? 1 : -1) * Math.abs(v) * this.tick;
    }

    // ── sizing ──

    /** The money the stop loses. */
    riskAmount(): number {
        return this.riskUnit === 'money' ? this.risk : (this.accountSize * this.risk) / 100;
    }

    /** Lots that lose `riskAmount` at the stop (0 when the stop is degenerate). */
    qty(): number {
        const risk = this.stopOffset() * this.lotSize;
        return risk > 1e-12 ? this.riskAmount() / risk : 0;
    }

    /** The account once the target is reached. */
    targetAmount(): number {
        return this.accountSize + this.riskAmount() * this.rr();
    }

    /** The account once the stop is hit. */
    stopAmount(): number {
        return this.accountSize - this.riskAmount();
    }

    /** Points won (positive) or lost on the simulated trade, at its exit; 0 when nothing filled. */
    pnl(sim: TradeSimulation | null): number {
        const entry = this.levels()?.entry;
        if (!sim || entry == null) return 0;
        return this.side === 'long' ? sim.exitPrice - entry : entry - sim.exitPrice;
    }

    /** A price offset in the symbol's decimals. */
    private priceText(offset: number): string {
        const decimals = this.tick > 0 ? decimalsOf(this.tick) : Math.abs(offset) >= 100 ? 2 : Math.abs(offset) >= 1 ? 3 : 5;
        return offset.toFixed(decimals);
    }

    /** The stats as they read, for the given simulated trade (see {@link simulate}). */
    statsText(sim: TradeSimulation | null, i18n?: Translator): PositionStatsText {
        const s = this.stats;
        const num = (text: string): string => localizeNumberText(text, i18n);
        const grouped = (v: number, decimals: number): string => formatGrouped(v, decimals, formatSettingsOf(i18n));
        const trim = (v: number, decimals: number): string => num(String(Number(v.toFixed(decimals))));
        const entry = Math.abs(this.levels()?.entry ?? 0);
        const side = (offset: number, ticks: number, amount: number, keys: readonly [PositionStat, PositionStat, PositionStat, PositionStat], name: MessageLike): string | null => {
            const head = [
                s[keys[0]] ? num(this.priceText(offset)) : '',
                s[keys[1]] ? `(${num(entry > 0 ? ((offset / entry) * 100).toFixed(3) : '0.000')}%)` : '',
                s[keys[2]] && this.tick > 0 ? grouped(ticks, 0) : '',
            ].filter(Boolean).join(' ');
            const money = s[keys[3]] ? trim(amount, 2) : '';
            if (!head && !money) return null;
            if (this.compact) return [head, money].filter(Boolean).join(' ');
            const body = [head, money ? textOf(i18n, STAT_TEXT.amount, { value: money }) : ''].filter(Boolean).join(', ');
            return textOf(i18n, name, { value: body });
        };
        const target = side(this.targetOffset(), this.targetTicks, this.targetAmount(), ['tpPrice', 'tpPercent', 'tpTicks', 'tpAmount'], STAT_TEXT.target);
        const stop = side(this.stopOffset(), this.stopTicks, this.stopAmount(), ['slPrice', 'slPercent', 'slTicks', 'slAmount'], STAT_TEXT.stop);
        const pnl = this.pnl(sim);
        const qtyDigits = this.qtyPrecision === 'default' ? null : Number(this.qtyPrecision);
        const qtyText = qtyDigits == null ? trim(this.qty(), 3) : num(this.qty().toFixed(qtyDigits));
        const pnlText = num(this.priceText(pnl));
        const rr = Number(this.rr().toFixed(2));
        const rrText = grouped(rr, String(rr).split('.')[1]?.length ?? 0);
        const closed = sim != null && sim.reason !== 'OPEN';
        const trade = this.compact
            ? [s.pl ? pnlText : '', s.qty ? qtyText : ''].filter(Boolean).join(' - ')
            : [s.pl ? textOf(i18n, closed ? STAT_TEXT.closedPnl : STAT_TEXT.openPnl, { value: pnlText }) : '', s.qty ? textOf(i18n, STAT_TEXT.qty, { value: qtyText }) : ''].filter(Boolean).join(', ');
        const ratio = s.rr ? (this.compact ? rrText : textOf(i18n, STAT_TEXT.rr, { value: rrText })) : '';
        return { target, stop, middle: [trade, ratio].filter(Boolean), losing: pnl < 0 };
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
            // The entry moves its price and the left edge alone: the right edge, the stop and the
            // target stay where they are. The left edge never passes the right one.
            if (pt.time < stop.time) entry.time = pt.time;
            entry.price = this.snap(pt.price);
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

    /** The side handles slide vertically, the right edge stretches the position in time, and the
     *  entry circle, which moves both ways, keeps the plain arrow. */
    override handleCursor(index: number): string | null {
        if (index === POSITION_HANDLE.move) return 'default';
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
        return handleAt(px, py, this.handlePoints(proj), Math.max(tol, HANDLE_REACH));
    }

    /** Target, entry and stop, while price labels are on. */
    override axisPrices(): number[] {
        const p = this.levels();
        return p && this.priceLabels ? [p.target, p.entry, p.stop] : [];
    }

    override axisPriceColor(i: number): string | undefined {
        return [this.profitColor, NEUTRAL, this.lossColor][i];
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
                { path: 'targetTicks', label: msg('drawing.position.targetTicks', 'Take profit ticks'), kind: 'number', min: 1, step: 1, group: 'behavior' },
                { path: 'stopTicks', label: msg('drawing.position.stopTicks', 'Stop loss ticks'), kind: 'number', min: 1, step: 1, group: 'behavior' },
                { path: 'accountSize', label: msg('drawing.position.accountSize', 'Account size'), kind: 'number', min: 0, group: 'behavior' },
                { path: 'lotSize', label: msg('drawing.position.lotSize', 'Lot size'), kind: 'number', min: 0, group: 'behavior' },
                { path: 'risk', label: msg('drawing.position.risk', 'Risk'), kind: 'number', min: 0, group: 'behavior' },
                { path: 'riskUnit', label: msg('drawing.position.riskUnit', 'Risk unit'), kind: 'select', options: RISK_UNIT_OPTIONS, group: 'behavior' },
                { path: 'qtyPrecision', label: msg('drawing.position.qtyPrecision', 'Qty precision'), kind: 'select', options: QTY_PRECISION_OPTIONS, group: 'behavior' },
                ...POSITION_STATS.map((k) => ({ path: `stats.${k}`, label: POSITION_STAT_LABELS[k], kind: 'boolean' as const, group: 'text' as const })),
                { path: 'compact', label: msg('drawing.position.compact', 'Compact stats mode'), kind: 'boolean', group: 'text' },
                { path: 'alwaysShowStats', label: msg('drawing.position.alwaysShowStats', 'Always show stats'), kind: 'boolean', group: 'text' },
                { path: 'priceLabels', label: msg('drawing.position.priceLabels', 'Price labels'), kind: 'boolean', group: 'text' },
                { path: 'profitColor', label: msg('drawing.position.profitColor', 'Profit zone'), kind: 'color', group: 'fill' },
                { path: 'lossColor', label: msg('drawing.position.lossColor', 'Loss zone'), kind: 'color', group: 'fill' },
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
            accountSize: this.accountSize,
            lotSize: this.lotSize,
            risk: this.risk,
            riskUnit: this.riskUnit,
            qtyPrecision: this.qtyPrecision,
            stats: { ...this.stats },
            compact: this.compact,
            alwaysShowStats: this.alwaysShowStats,
            priceLabels: this.priceLabels,
        };
    }

    protected override readProps(props: Record<string, unknown>): void {
        const nonNegative = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v) && v >= 0;
        if (nonNegative(props.tick)) this.tick = props.tick;
        if (nonNegative(props.accountSize)) this.accountSize = props.accountSize;
        if (nonNegative(props.lotSize)) this.lotSize = props.lotSize;
        if (nonNegative(props.risk)) this.risk = props.risk;
        if (props.riskUnit === 'percent' || props.riskUnit === 'money') this.riskUnit = props.riskUnit;
        if (QTY_PRECISION_OPTIONS.some((o) => o.value === props.qtyPrecision)) this.qtyPrecision = props.qtyPrecision as string;
        if (props.stats && typeof props.stats === 'object') {
            const saved = props.stats as Record<string, unknown>;
            this.stats = Object.fromEntries(POSITION_STATS.map((k) => [k, typeof saved[k] === 'boolean' ? saved[k] : (this.stats?.[k] ?? true)])) as Record<PositionStat, boolean>;
        } else if (props.showText === false) {
            // Saved before stats existed, with its labels hidden.
            this.stats = Object.fromEntries(POSITION_STATS.map((k) => [k, false])) as Record<PositionStat, boolean>;
        }
        if (typeof props.compact === 'boolean') this.compact = props.compact;
        if (typeof props.alwaysShowStats === 'boolean') this.alwaysShowStats = props.alwaysShowStats;
        if (typeof props.priceLabels === 'boolean') this.priceLabels = props.priceLabels;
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

/** The patch that turns a position to the other side: a Long becomes a Short and back, its
 *  target and stop mirrored through the entry, so each keeps its distance and the R:R holds. */
export function reversePosition(doc: SerializedDrawing): Partial<SerializedDrawing> | null {
    const [entry, stop, target] = doc.anchors;
    if ((doc.type !== 'position' && doc.type !== 'shortposition') || !entry || !stop || !target) return null;
    return {
        type: doc.type === 'position' ? 'shortposition' : 'position',
        anchors: [
            { ...entry },
            { time: stop.time, price: 2 * entry.price - stop.price },
            { time: target.time, price: 2 * entry.price - target.price },
        ],
    };
}
