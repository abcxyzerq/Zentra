import { msg } from '../../i18n/message';
import { Drawing, type AnchorSlot, type SerializedDrawing } from '../Drawing';
import type { DrawingPoint, Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { LINE_FIELDS, TEXT_ALIGN_FIELDS, TEXT_FIELDS } from '../schema';
import { distToSegment, extendRay, handleAt } from '../hittest';

/** A two-point trend line. Both endpoints move freely on time + price; either end can run on
 *  to the chart edge. */
export class TrendLine extends Drawing {
    readonly type = 'trendline' as const;
    /** A third handle halfway along the line; dragging it moves the whole line. */
    middlePoint = false;
    /** Both ends' prices stay marked on the price scale, selected or not. */
    priceLabels = false;
    /** The readouts the stats box lists, in this order. */
    statPrice = false;
    statPercent = false;
    statBars = false;
    statTime = false;
    statAngle = false;
    /** Where the stats box sits: beside the first end, the middle, or the second end. */
    statsPosition: TrendStatsPosition = 'right';
    /** Show the stats box while the line is not selected too. */
    alwaysShowStats = false;

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        const props = init.props;
        super({ ...init, props: undefined });
        if (props) this.readProps(props);
    }

    anchorSchema(): { min: number; max: number; slots: AnchorSlot[] } {
        return { min: 2, max: 2, slots: [{ role: 'p1', free: 'both' }, { role: 'p2', free: 'both' }] };
    }

    private pixels(proj: Projector): [number, number, number, number] | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return null;
        const y1 = proj.yOf(a.price, this.paneId);
        const y2 = proj.yOf(b.price, this.paneId);
        if (y1 == null || y2 == null) return null;
        return [proj.xOf(a.time), y1, proj.xOf(b.time), y2];
    }

    /** Which ends run on past the anchors. */
    extension(): 'none' | 'left' | 'right' | 'both' {
        const { extendLeft: l, extendRight: r } = this.style;
        return l && r ? 'both' : l ? 'left' : r ? 'right' : 'none';
    }

    hitTest(px: number, py: number, proj: Projector, tol: number): boolean {
        const p = this.pixels(proj);
        if (!p) return false;
        const [x1, y1, x2, y2] = extendRay(p[0], p[1], p[2], p[3], this.extension(), proj.width, proj.height);
        return distToSegment(px, py, x1, y1, x2, y2) <= tol;
    }

    handlePoints(proj: Projector): Array<[number, number]> {
        const p = this.pixels(proj);
        if (!p) return [];
        const ends: Array<[number, number]> = [[p[0], p[1]], [p[2], p[3]]];
        return this.middlePoint ? [...ends, [(p[0] + p[2]) / 2, (p[1] + p[3]) / 2]] : ends;
    }

    /** The middle handle carries the whole line along; an end moves on its own. */
    override dragHandle(index: number, pt: DrawingPoint, proj?: Projector): void {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (index !== 2 || !a || !b) {
            super.dragHandle(index, pt, proj);
            return;
        }
        const dt = pt.time - (a.time + b.time) / 2;
        const dp = pt.price - (a.price + b.price) / 2;
        for (const x of [a, b]) {
            x.time += dt;
            x.price += dp;
        }
    }

    /** The stats this line lists, in display order. */
    stats(): TrendStat[] {
        const on: Array<[TrendStat, boolean]> = [['price', this.statPrice], ['percent', this.statPercent], ['bars', this.statBars], ['time', this.statTime], ['angle', this.statAngle]];
        return on.filter(([, v]) => v).map(([k]) => k);
    }

    override axisPrices(): number[] {
        return this.priceLabels ? this.anchors.map((a) => a.price) : [];
    }

    /** The ends keep the plain arrow: a resize arrow there reads as a different tool. */
    override handleCursor(): string {
        return 'default';
    }

    hitHandle(px: number, py: number, proj: Projector, tol: number): number {
        return handleAt(px, py, this.handlePoints(proj), tol + 3);
    }

    bounds(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const p = this.pixels(proj);
        if (!p) return null;
        const x = Math.min(p[0], p[2]);
        const y = Math.min(p[1], p[3]);
        return { x, y, w: Math.abs(p[2] - p[0]), h: Math.abs(p[3] - p[1]) };
    }

    priceRange(): { min: number; max: number } | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return null;
        return { min: Math.min(a.price, b.price), max: Math.max(a.price, b.price) };
    }

    schema(): SettingsSchema {
        return {
            fields: [
                ...LINE_FIELDS,
                { path: 'style.arrowRight', label: msg('drawing.trendline.arrowRight', 'Arrow'), kind: 'boolean', group: 'line' },
                { path: 'style.extendLeft', label: msg('drawing.trendline.extendLeft', 'Extend left'), kind: 'boolean', group: 'line' },
                { path: 'style.extendRight', label: msg('drawing.trendline.extendRight', 'Extend right'), kind: 'boolean', group: 'line' },
                { path: 'middlePoint', label: msg('drawing.trendline.middlePoint', 'Middle point'), kind: 'boolean', group: 'behavior' },
                { path: 'priceLabels', label: msg('drawing.trendline.priceLabels', 'Price labels'), kind: 'boolean', group: 'behavior' },
                { path: 'statPrice', label: msg('drawing.trendline.statPrice', 'Price range'), kind: 'boolean', group: 'behavior' },
                { path: 'statPercent', label: msg('drawing.trendline.statPercent', 'Percent change'), kind: 'boolean', group: 'behavior' },
                { path: 'statBars', label: msg('drawing.trendline.statBars', 'Bars range'), kind: 'boolean', group: 'behavior' },
                { path: 'statTime', label: msg('drawing.trendline.statTime', 'Date/time range'), kind: 'boolean', group: 'behavior' },
                { path: 'statAngle', label: msg('drawing.trendline.statAngle', 'Angle'), kind: 'boolean', group: 'behavior' },
                { path: 'statsPosition', label: msg('drawing.trendline.statsPosition', 'Stats position'), kind: 'select', options: STATS_POSITIONS, group: 'behavior' },
                { path: 'alwaysShowStats', label: msg('drawing.trendline.alwaysShowStats', 'Always show stats'), kind: 'boolean', group: 'behavior' },
                ...TEXT_FIELDS,
                ...TEXT_ALIGN_FIELDS,
            ],
        };
    }

    protected override writeProps(): Record<string, unknown> {
        return {
            middlePoint: this.middlePoint,
            priceLabels: this.priceLabels,
            statPrice: this.statPrice,
            statPercent: this.statPercent,
            statBars: this.statBars,
            statTime: this.statTime,
            statAngle: this.statAngle,
            statsPosition: this.statsPosition,
            alwaysShowStats: this.alwaysShowStats,
        };
    }

    protected override readProps(props: Record<string, unknown>): void {
        for (const k of ['middlePoint', 'priceLabels', 'statPrice', 'statPercent', 'statBars', 'statTime', 'statAngle', 'alwaysShowStats'] as const) {
            if (typeof props[k] === 'boolean') this[k] = props[k];
        }
        if (STATS_POSITIONS.some((o) => o.value === props.statsPosition)) this.statsPosition = props.statsPosition as TrendStatsPosition;
    }
}

export type TrendStat = 'price' | 'percent' | 'bars' | 'time' | 'angle';
export type TrendStatsPosition = 'left' | 'center' | 'right';

const STATS_POSITIONS: ReadonlyArray<{ value: TrendStatsPosition; label: ReturnType<typeof msg> }> = [
    { value: 'left', label: msg('drawing.trendline.statsLeft', 'Left') },
    { value: 'center', label: msg('drawing.trendline.statsCenter', 'Center') },
    { value: 'right', label: msg('drawing.trendline.statsRight', 'Right') },
];
