import type { LineStyle } from '../model/series';
import type { DrawingTextSize } from '../model/drawings';
import { ACCENT_BRIGHT } from '../palette';

/**
 * The cosmetic payload shared by every drawing (the "settings" a user edits).
 * Reuses the Pine {@link LineStyle} so dash patterns resolve through the same
 * `dashPattern()` helper the renderer already uses.
 */
export interface DrawingStyle {
    lineColor: string;
    lineWidth: number;
    lineStyle: LineStyle;
    /** Fill (box / closed path); `undefined` ⇒ no fill. */
    fillColor?: string;
    /** Fill opacity 0..1 (applied over `fillColor`). */
    fillOpacity?: number;
    arrowLeft?: boolean;
    arrowRight?: boolean;
    /** Run the line past its first anchor to the chart edge (trend line). */
    extendLeft?: boolean;
    /** Run the line past its second anchor to the chart edge (trend line). */
    extendRight?: boolean;
}

/** A drawing's editable text/annotation block. */
export interface DrawingText {
    value: string;
    /** `undefined` ⇒ auto-contrast against the fill/background. */
    color?: string;
    size: DrawingTextSize;
    /** Where the text sits on the shape. Absent = the tool's own placement (a box centers
     *  its label, a line writes above its middle). A box's top/bottom sit outside it. */
    hAlign?: 'left' | 'center' | 'right';
    vAlign?: 'top' | 'center' | 'bottom';
    bold?: boolean;
    italic?: boolean;
    /** Where a line's label sits along it (line tools); absent = the middle. */
    place?: 'start' | 'middle' | 'end';
    /** Which side of the line its label sits on (line tools); absent = above. */
    side?: 'above' | 'below';
}

/** Where a label sits inside its shape, once the tool's own placement has filled the gaps.
 *  A line tool with no alignment reads the older `place` / `side` pair, so drawings saved
 *  before the alignment existed keep looking the way they were left. */
export function textAlignOf(text: DrawingText | undefined, type: string): { h: 'left' | 'center' | 'right'; v: 'top' | 'center' | 'bottom' } {
    // A box has room for the text inside it, so its label sits in the middle; a line writes above it.
    const fallback = type === 'box' ? ({ h: 'center', v: 'center' } as const) : ({ h: 'center', v: 'top' } as const);
    return {
        h: text?.hAlign ?? (text?.place === 'start' ? 'left' : text?.place === 'end' ? 'right' : fallback.h),
        v: text?.vAlign ?? (text?.side === 'below' ? 'bottom' : text?.side === 'above' ? 'top' : fallback.v),
    };
}

/** The default drawing accent — the Vela logo blue. */
export const DEFAULT_DRAWING_COLOR = ACCENT_BRIGHT;

/** A neutral default style — concrete tools override via their `defaultStyle`. */
export function defaultStyle(): DrawingStyle {
    return { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' };
}

/** A neutral default text block (used when a drawing first gains text). */
export function defaultText(value = ''): DrawingText {
    return { value, size: 'normal' };
}
