import { msg } from '../../i18n/message';
import type { DrawingPoint, Projector } from '../geometry';
import type { SettingsSchema } from '../schema';
import { LINE_FIELDS, TEXT_FIELDS } from '../schema';
import { PathDrawing } from './PathDrawing';

/** How far back from an end its arrowhead aims, so neighbouring samples a pixel apart don't swing it. */
const ARROW_REACH_PX = 8;

/**
 * Shared base for captured freehand strokes (brush, highlighter): press, drag to
 * capture the sampled path, release to finish. A stroke has too many points to edit
 * per-vertex, so the base exposes no handles and moves as a whole (its bounds come
 * from the captured path, for the settings-popup anchor). Brush adds endpoint handles.
 */
export abstract class BrushStroke extends PathDrawing {
    override placementMode(): 'click' | 'freehand' {
        return 'freehand';
    }

    override handlePoints(_proj: Projector): Array<[number, number]> {
        return []; // a captured stroke is moved as a whole, not edited per-point
    }

    override bounds(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const xs: number[] = [];
        const ys: number[] = [];
        for (const a of this.anchors) {
            const y = proj.yOf(a.price, this.paneId);
            if (y == null) continue;
            xs.push(proj.xOf(a.time));
            ys.push(y);
        }
        if (xs.length === 0) return null;
        const x = Math.min(...xs);
        const y = Math.min(...ys);
        return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
    }
}

/** A freehand brush stroke — a solid, thin captured line in the drawing's color. */
export class Freehand extends BrushStroke {
    readonly type = 'freehand' as const;

    override handlePoints(proj: Projector): Array<[number, number]> {
        const first = this.anchors[0];
        const last = this.anchors[this.anchors.length - 1];
        if (!first || !last || first === last) return [];
        const firstY = proj.yOf(first.price, this.paneId);
        const lastY = proj.yOf(last.price, this.paneId);
        if (firstY == null || lastY == null) return [];
        return [[proj.xOf(first.time), firstY], [proj.xOf(last.time), lastY]];
    }

    override dragHandle(index: number, pt: DrawingPoint): void {
        if (index === 0) super.dragHandle(0, pt);
        else if (index === 1) super.dragHandle(this.anchors.length - 1, pt);
    }

    /** The ends keep the plain arrow: a resize arrow there reads as a different tool. */
    override handleCursor(): string {
        return 'default';
    }

    /** `[from, to]` for the arrowhead at an end: `to` is the end, `from` the first sample at least
     *  {@link ARROW_REACH_PX} back along the stroke (or the far end when the stroke is shorter). */
    arrowAim(end: 'start' | 'end', proj: Projector): [[number, number], [number, number]] | null {
        const pts: Array<[number, number]> = [];
        for (const a of this.anchors) {
            const y = proj.yOf(a.price, this.paneId);
            if (y == null) return null;
            pts.push([proj.xOf(a.time), y]);
        }
        if (end === 'start') pts.reverse();
        const to = pts[pts.length - 1];
        if (!to || pts.length < 2) return null;
        for (let i = pts.length - 2; i >= 0; i -= 1) {
            const p = pts[i]!;
            if (Math.hypot(p[0] - to[0], p[1] - to[1]) >= ARROW_REACH_PX || i === 0) return [p, to];
        }
        return null;
    }

    override schema(): SettingsSchema {
        return {
            fields: [
                ...LINE_FIELDS,
                { path: 'style.arrowLeft', label: msg('drawing.arrow.arrowLeft', 'Head (start)'), kind: 'boolean', group: 'line' },
                { path: 'style.arrowRight', label: msg('drawing.arrow.arrowRight', 'Head (end)'), kind: 'boolean', group: 'line' },
                ...TEXT_FIELDS,
            ],
        };
    }
}
