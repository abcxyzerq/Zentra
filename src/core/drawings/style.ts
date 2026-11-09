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
    /** A position's simulated trade, when it ends in profit: the solid zone's fill color (default: the profit zone's)… */
    activeProfitFill?: string;
    /** …and its opacity 0..1 (default 0.5). */
    activeProfitOpacity?: number;
    /** The same for a trade that ends in a loss. */
    activeLossFill?: string;
    activeLossOpacity?: number;
}

/** A drawing's editable text/annotation block. */
export interface DrawingText {
    value: string;
    /** `undefined` ⇒ auto-contrast against the fill/background. */
    color?: string;
    size: DrawingTextSize;
    hAlign: 'left' | 'center' | 'right';
    vAlign: 'top' | 'center' | 'bottom';
    bold?: boolean;
    italic?: boolean;
    /** Where a line's label sits along it (line tools); absent = the middle. */
    place?: 'start' | 'middle' | 'end';
    /** Which side of the line its label sits on (line tools); absent = above. */
    side?: 'above' | 'below';
}

/** The default drawing accent — the Vela logo blue. */
export const DEFAULT_DRAWING_COLOR = ACCENT_BRIGHT;

/** A neutral default style — concrete tools override via their `defaultStyle`. */
export function defaultStyle(): DrawingStyle {
    return { lineColor: DEFAULT_DRAWING_COLOR, lineWidth: 2, lineStyle: 'solid' };
}

/** A neutral default text block (used when a drawing first gains text). */
export function defaultText(value = ''): DrawingText {
    return { value, size: 'normal', hAlign: 'left', vAlign: 'top' };
}
