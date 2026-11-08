import type { DrawingPoint, Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { handleAt, pointInBox } from '../hittest';
import { FibRatios, type FibEntryLine, type FibLevel } from './FibRatios';
import { fibLevels, LEVEL_ANCHOR } from '../levelPalette';

const RATIOS = [0, 0.25, 0.382, 0.5, 0.618, 0.75, 1] as const;
const GANN_BOX_LEVELS = fibLevels(RATIOS.map((ratio) => ({
    ratio,
    label: String(ratio),
    enabled: ratio === 0 || ratio === 0.25 || ratio === 0.5 || ratio === 0.75 || ratio === 1,
}))).map((level) => ({ ...level, timeEnabled: level.ratio === 0 || level.ratio === 1 }));

/** A two-corner price/time grid, with the same eight selection handles as its anchors. */
export class GannBox extends FibRatios {
    readonly type = 'gannbox' as const;
    showLeftLabels = true;
    showRightLabels = true;
    showTopLabels = true;
    showBottomLabels = true;
    showAngles = false;

    constructor(init: ConstructorParameters<typeof FibRatios>[0]) {
        const props = init.props;
        super({ ...init, props: undefined });
        if (props) this.readProps(props);
    }

    defaultLevels(): readonly FibLevel[] {
        return GANN_BOX_LEVELS;
    }

    // TradingView places this tool with two clicks; Escape cancels the unfinished second point.

    private corners(proj: Projector): { c1: { time: number; price: number }; c2: { time: number; price: number }; left: number; right: number; top: number; bot: number } | null {
        const c1 = this.anchors[0];
        const c2 = this.anchors[1];
        if (!c1 || !c2) return null;
        const xa = proj.xOf(c1.time);
        const xb = proj.xOf(c2.time);
        const ya = proj.yOf(c1.price, this.paneId);
        const yb = proj.yOf(c2.price, this.paneId);
        if (ya == null || yb == null) return null;
        return { c1, c2, left: Math.min(xa, xb), right: Math.max(xa, xb), top: Math.min(ya, yb), bot: Math.max(ya, yb) };
    }

    entryLines(proj: Projector): FibEntryLine[] | null {
        const g = this.corners(proj);
        if (!g) return null;
        const { c1, c2, left, right, top, bot } = g;
        const out: FibEntryLine[] = [];
        for (const lv of this.levels) {
            const label = lv.label ?? String(lv.ratio);
            if (lv.enabled) {
                const py = proj.yOf(c1.price + lv.ratio * (c2.price - c1.price), this.paneId);
                if (py != null) out.push({
                    color: lv.color,
                    x1: left,
                    y1: py,
                    x2: right,
                    y2: py,
                    numberText: this.showLeftLabels ? label : '',
                    numberX: left - 5,
                    numberY: py,
                    numberAlign: 'right',
                    ...(this.showRightLabels ? { secondaryNumberText: label, secondaryNumberX: right + 5, secondaryNumberY: py, secondaryNumberAlign: 'left' as const } : {}),
                    labelX: left,
                    labelY: py,
                });
            }
            if (lv.timeEnabled) {
                const vx = proj.xOf(c1.time + lv.ratio * (c2.time - c1.time));
                out.push({
                    color: lv.color,
                    x1: vx,
                    y1: top,
                    x2: vx,
                    y2: bot,
                    numberText: this.showTopLabels ? label : '',
                    numberX: vx,
                    numberY: top - 5,
                    numberAlign: 'center',
                    ...(this.showBottomLabels ? { secondaryNumberText: label, secondaryNumberX: vx, secondaryNumberY: bot + 5, secondaryNumberAlign: 'center' as const } : {}),
                    labelX: vx,
                    labelY: top,
                });
            }
        }
        if (this.showAngles) {
            const color = this.levels.find((lv) => lv.ratio === 1)?.color ?? LEVEL_ANCHOR;
            out.push(
                { color, x1: left, y1: top, x2: right, y2: bot, numberText: '', numberX: 0, numberY: 0, numberAlign: 'left', labelX: 0, labelY: 0 },
                { color, x1: left, y1: bot, x2: right, y2: top, numberText: '', numberX: 0, numberY: 0, numberAlign: 'left', labelX: 0, labelY: 0 },
            );
        }
        return out;
    }

    override hitTest(px: number, py: number, proj: Projector, tol: number): boolean {
        const g = this.corners(proj);
        return g != null && pointInBox(px, py, g.left, g.top, g.right, g.bot, tol);
    }

    override handlePoints(proj: Projector): Array<[number, number]> {
        const c1 = this.anchors[0];
        const c2 = this.anchors[1];
        if (!c1 || !c2) return [];
        const y1 = proj.yOf(c1.price, this.paneId);
        const y2 = proj.yOf(c2.price, this.paneId);
        if (y1 == null || y2 == null) return [];
        const x1 = proj.xOf(c1.time);
        const x2 = proj.xOf(c2.time);
        return [[x1, y1], [x2, y2], [x2, y1], [x1, y2]];
    }

    override hitHandle(px: number, py: number, proj: Projector, tol: number): number {
        return handleAt(px, py, this.handlePoints(proj), tol + 3);
    }

    override dragHandle(index: number, pt: DrawingPoint): void {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return;
        if (index === 0) Object.assign(a, pt);
        else if (index === 1) Object.assign(b, pt);
        else if (index === 2) { b.time = pt.time; a.price = pt.price; }
        else if (index === 3) { a.time = pt.time; b.price = pt.price; }
    }

    override schema(): SettingsSchema {
        const fields = [
            ...super.schema().fields,
            ...this.levels.map((level, i) => ({ path: `levels.${i}.timeEnabled`, label: `Time level ${level.ratio}`, kind: 'boolean' as const, group: 'behavior' as const })),
            { path: 'showLeftLabels', label: 'Left labels', kind: 'boolean' as const, group: 'behavior' as const },
            { path: 'showRightLabels', label: 'Right labels', kind: 'boolean' as const, group: 'behavior' as const },
            { path: 'showTopLabels', label: 'Top labels', kind: 'boolean' as const, group: 'behavior' as const },
            { path: 'showBottomLabels', label: 'Bottom labels', kind: 'boolean' as const, group: 'behavior' as const },
            { path: 'showAngles', label: 'Angles', kind: 'boolean' as const, group: 'behavior' as const },
        ];
        return { ...super.schema(), fields };
    }

    priceRange(): { min: number; max: number } | null {
        const c1 = this.anchors[0];
        const c2 = this.anchors[1];
        if (!c1 || !c2) return null;
        return { min: Math.min(c1.price, c2.price), max: Math.max(c1.price, c2.price) };
    }

    protected override writeProps(): Record<string, unknown> {
        return {
            ...super.writeProps(),
            showLeftLabels: this.showLeftLabels,
            showRightLabels: this.showRightLabels,
            showTopLabels: this.showTopLabels,
            showBottomLabels: this.showBottomLabels,
            showAngles: this.showAngles,
        };
    }

    protected override readProps(props: Record<string, unknown>): void {
        super.readProps(props);
        if (typeof props.showLeftLabels === 'boolean') this.showLeftLabels = props.showLeftLabels;
        if (typeof props.showRightLabels === 'boolean') this.showRightLabels = props.showRightLabels;
        if (typeof props.showTopLabels === 'boolean') this.showTopLabels = props.showTopLabels;
        if (typeof props.showBottomLabels === 'boolean') this.showBottomLabels = props.showBottomLabels;
        if (typeof props.showAngles === 'boolean') this.showAngles = props.showAngles;
    }
}
