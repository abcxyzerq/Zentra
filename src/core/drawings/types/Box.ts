import { msg } from '../../i18n/message';
import { Drawing, type AnchorSlot, type SerializedDrawing } from '../Drawing';
import type { DrawingPoint, Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { TEXT_ALIGN_FIELDS, TEXT_FIELDS, BORDER_FIELDS, LINE_STYLE_OPTIONS } from '../schema';
import type { LineStyle } from '../../model/series';
import { distToSegment, handleAt, pointInBox } from '../hittest';

/**
 * A rectangle defined by two opposite corners. Optional fill + border.
 *
 * Eight handles: the two anchor corners (0, 1), the other two corners (2, 3), then the edge
 * midpoints (4–7). Corners resize both ways; an edge handle moves only its own side.
 */
export class Box extends Drawing {
    readonly type = 'box' as const;
    midline = true;
    /** The middle line's own color and dash: hiding or recoloring the border leaves it as it is.
     *  A box saved before it had its own takes the border color it was drawn with. */
    midColor = '';
    /** Its own width too: a thick border keeps a hairline middle. */
    midWidth = 1;
    midStyle: LineStyle = 'dashed';

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        const props = init.props;
        super({ ...init, props: undefined });
        if (props) this.readProps(props);
        if (!this.midColor) this.midColor = this.style.lineColor;
    }

    anchorSchema(): { min: number; max: number; slots: AnchorSlot[] } {
        return { min: 2, max: 2, slots: [{ role: 'c1', free: 'both' }, { role: 'c2', free: 'both' }] };
    }

    override placementMode(): 'click' | 'drag' | 'freehand' {
        return 'drag';
    }

    private rect(proj: Projector): { x1: number; y1: number; x2: number; y2: number } | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return null;
        const ya = proj.yOf(a.price, this.paneId);
        const yb = proj.yOf(b.price, this.paneId);
        if (ya == null || yb == null) return null;
        return { x1: proj.xOf(a.time), y1: ya, x2: proj.xOf(b.time), y2: yb };
    }

    visualRect(proj: Projector): { x1: number; y1: number; x2: number; y2: number } | null {
        const r = this.rect(proj);
        if (!r) return null;
        return {
            x1: this.style.extendLeft ? 0 : Math.min(r.x1, r.x2),
            y1: r.y1,
            x2: this.style.extendRight ? proj.width : Math.max(r.x1, r.x2),
            y2: r.y2,
        };
    }

    hitTest(px: number, py: number, proj: Projector, tol: number): boolean {
        const r = this.visualRect(proj);
        if (!r) return false;
        const edges: Array<[number, number, number, number]> = [
            [r.x1, r.y1, r.x2, r.y1],
            [r.x2, r.y1, r.x2, r.y2],
            [r.x2, r.y2, r.x1, r.y2],
            [r.x1, r.y2, r.x1, r.y1],
        ];
        return edges.some((e) => distToSegment(px, py, e[0], e[1], e[2], e[3]) <= tol);
    }

    handlePoints(proj: Projector): Array<[number, number]> {
        const r = this.rect(proj);
        if (!r) return [];
        const mx = (r.x1 + r.x2) / 2;
        const my = (r.y1 + r.y2) / 2;
        // The anchor corners stay first: the painter and the label read the box from points 0 and 1.
        return [
            [r.x1, r.y1],
            [r.x2, r.y2],
            [r.x2, r.y1],
            [r.x1, r.y2],
            [mx, r.y1],
            [r.x2, my],
            [mx, r.y2],
            [r.x1, my],
        ];
    }

    override dragHandle(index: number, pt: DrawingPoint): void {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return;
        // Which anchor supplies each handle's x (time) and y (price); null = that axis stays put.
        const map: Array<[DrawingPoint | null, DrawingPoint | null]> = [
            [a, a],
            [b, b],
            [b, a],
            [a, b],
            [null, a],
            [b, null],
            [null, b],
            [a, null],
        ];
        const [tx, ty] = map[index] ?? [null, null];
        if (tx) tx.time = pt.time;
        if (ty) ty.price = pt.price;
    }

    hitHandle(px: number, py: number, proj: Projector, tol: number): number {
        return handleAt(px, py, this.handlePoints(proj), tol + 3);
    }

    override hitInterior(px: number, py: number, proj: Projector): boolean {
        const r = this.visualRect(proj);
        const fill = this.style.fillColor?.trim().toLowerCase();
        if (!r || !fill || /^#[0-9a-f]{6}00$/.test(fill) || /,\s*0(\.0*)?\s*\)$/.test(fill)) return false;
        return pointInBox(px, py, r.x1, r.y1, r.x2, r.y2);
    }

    bounds(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const r = this.visualRect(proj);
        if (!r) return null;
        return { x: Math.min(r.x1, r.x2), y: Math.min(r.y1, r.y2), w: Math.abs(r.x2 - r.x1), h: Math.abs(r.y2 - r.y1) };
    }

    override timeExtent(): { min: number; max: number } | null {
        return this.style.extendLeft || this.style.extendRight ? null : super.timeExtent();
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
                ...BORDER_FIELDS,
                { path: 'style.extendLeft', label: msg('drawing.settings.extendLeft', 'Extend left'), kind: 'boolean', group: 'line' },
                { path: 'style.extendRight', label: msg('drawing.settings.extendRight', 'Extend right'), kind: 'boolean', group: 'line' },
                { path: 'midline', label: msg('drawing.box.midline', 'Middle line'), kind: 'boolean', group: 'line' },
                { path: 'midColor', label: msg('drawing.box.midColor', 'Middle line color'), rowLabel: msg('drawing.box.midline', 'Middle line'), kind: 'color', group: 'line' },
                { path: 'midWidth', label: msg('drawing.box.midWidth', 'Middle line width'), kind: 'lineWidth', group: 'line' },
                { path: 'midStyle', label: msg('drawing.box.midStyle', 'Middle line style'), kind: 'lineStyle', options: LINE_STYLE_OPTIONS, group: 'line' },
                { path: 'style.fillColor', label: msg('drawing.box.fillColor', 'Fill color'), kind: 'color', group: 'fill' },
                ...TEXT_FIELDS,
                ...TEXT_ALIGN_FIELDS,
            ],
        };
    }

    protected override writeProps(): Record<string, unknown> {
        return { midline: this.midline, midColor: this.midColor, midWidth: this.midWidth, midStyle: this.midStyle };
    }

    protected override readProps(props: Record<string, unknown>): void {
        this.midline = typeof props.midline === 'boolean' ? props.midline : true;
        if (typeof props.midColor === 'string' && props.midColor) this.midColor = props.midColor;
        if (typeof props.midWidth === 'number' && props.midWidth >= 1 && props.midWidth <= 4) this.midWidth = Math.round(props.midWidth);
        if (LINE_STYLE_OPTIONS.some((o) => o.value === props.midStyle)) this.midStyle = props.midStyle as LineStyle;
    }
}
