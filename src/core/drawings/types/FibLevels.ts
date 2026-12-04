import { msg } from '../../i18n/message';
import type { Projector } from '../geometry';
import type { SerializedDrawing } from '../Drawing';
import type { SettingsSchema } from '../schema';
import { FibRatios, type FibEntryLine } from './FibRatios';
import { tickDecimals } from '../../format/numbers';

/** Which side of the levels their ratio and price text sits on. */
export type FibLabelSide = 'left' | 'right';

/** Space between the levels' end and the text set outside it. */
const LABEL_GAP = 6;
const FONT_PX = { small: 12, normal: 14, large: 18, huge: 28 } as const;

/** A resolved (enabled) level in pixels: its price, color, label, and line to stroke. */
export interface FibLevelLine {
    ratio: number;
    color: string;
    label?: string;
    price: number;
    x1: number;
    x2: number;
    y: number;
}

/**
 * Shared base for the horizontal Fibonacci level tools (retracement, extension): two
 * anchors define a price range; each level is a horizontal line at
 * `p1.price + ratio·(p2.price − p1.price)`, spanning the anchors' time range, with
 * fill bands between consecutive levels. Subclasses just declare the default ratio set.
 */
export abstract class FibLevels extends FibRatios {
    /** Show each level's ratio beside it. */
    declare showRatios: boolean;
    /** Show each level's price beside it. */
    declare showPrices: boolean;
    /** Where the ratio / price text sits. */
    declare labelSide: FibLabelSide;
    /** Tint the bands between levels. */
    declare background: boolean;

    // `declare`d: the base constructor reads saved props before these could be initialized.
    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        super(init);
        if (this.showRatios === undefined) this.showRatios = true;
        if (this.showPrices === undefined) this.showPrices = true;
        if (this.labelSide === undefined) this.labelSide = 'left';
        if (this.background === undefined) this.background = true;
    }

    /** Price of a level for the two anchor prices; subclasses override to change which anchor ratio 0 sits on. */
    protected levelPrice(ratio: number, p1: number, p2: number): number {
        return p1 + ratio * (p2 - p1);
    }

    /** Per-level pixel line + price for the ENABLED levels, spanning the anchors' time range. */
    levelLines(proj: Projector): FibLevelLine[] | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return null;
        const xa = proj.xOf(a.time);
        const xb = proj.xOf(b.time);
        // Extended levels run on to the chart's edge on that side.
        const x1 = this.style.extendLeft ? 0 : Math.min(xa, xb);
        const x2 = this.style.extendRight ? proj.width : Math.max(xa, xb);
        const out: FibLevelLine[] = [];
        for (const lv of this.levels) {
            if (!lv.enabled) continue;
            const price = this.levelPrice(lv.ratio, a.price, b.price);
            const y = proj.yOf(price, this.paneId);
            if (y == null) continue;
            out.push({ ratio: lv.ratio, color: lv.color, label: lv.label, price, x1, x2, y });
        }
        return out;
    }

    entryLines(proj: Projector): FibEntryLine[] | null {
        const lines = this.levelLines(proj);
        if (!lines) return null;
        const right = this.labelSide === 'right';
        // The text sits just past the levels' end on its side, centred on the level, unless the
        // levels run on to the chart's edge there and it has to come inside.
        const outside = right ? !this.style.extendRight : !this.style.extendLeft;
        return lines.map((l) => ({
            color: l.color,
            label: l.label,
            x1: l.x1,
            y1: l.y,
            x2: l.x2,
            y2: l.y,
            numberText: this.levelText(l.ratio, l.price.toFixed(tickDecimals(proj.tickSize ?? 0))),
            numberX: right ? (outside ? l.x2 + LABEL_GAP : l.x2 - 4) : outside ? l.x1 - LABEL_GAP : l.x1 + 4,
            numberY: outside ? l.y : l.y - 7,
            numberAlign: right === outside ? 'left' : 'right',
            labelX: (l.x1 + l.x2) / 2,
            labelY: l.y - 7,
        }));
    }

    /** A level's line or the text beside it. */
    override hitTest(px: number, py: number, proj: Projector, tol: number): boolean {
        if (super.hitTest(px, py, proj, tol)) return true;
        const size = FONT_PX[this.numbersSize];
        // shortcut: the text's width is estimated from its length (the core has no text metrics); measure it in the renderer if label edges need to be exact.
        return (this.entryLines(proj) ?? []).some((l) => {
            if (!l.numberText || Math.abs(py - l.numberY) > size / 2) return false;
            const w = l.numberText.length * size * 0.6;
            const x0 = l.numberAlign === 'right' ? l.numberX - w : l.numberAlign === 'center' ? l.numberX - w / 2 : l.numberX;
            return px >= x0 && px <= x0 + w;
        });
    }

    /** The text beside a level: its ratio, its price, both, or nothing. */
    private levelText(ratio: number, p: string): string {
        if (this.showRatios && this.showPrices) return `${ratio} (${p})`;
        if (this.showRatios) return String(ratio);
        return this.showPrices ? p : '';
    }

    override fillBands(proj: Projector): Array<{ color: string; x: number; y: number; w: number; h: number }> {
        if (!this.background) return [];
        // Bands join neighbouring levels by ratio, however the list is ordered.
        const lines = this.levelLines(proj)?.sort((p, q) => p.ratio - q.ratio);
        if (!lines) return [];
        const bands: Array<{ color: string; x: number; y: number; w: number; h: number }> = [];
        for (let i = 1; i < lines.length; i += 1) {
            const a = lines[i - 1]!;
            const b = lines[i]!;
            bands.push({ color: b.color, x: a.x1, y: Math.min(a.y, b.y), w: a.x2 - a.x1, h: Math.abs(b.y - a.y) });
        }
        return bands;
    }

    priceRange(): { min: number; max: number } | null {
        const a = this.anchors[0];
        const b = this.anchors[1];
        if (!a || !b) return null;
        const prices = this.levels.filter((l) => l.enabled).map((l) => this.levelPrice(l.ratio, a.price, b.price));
        if (prices.length === 0) return null;
        return { min: Math.min(...prices), max: Math.max(...prices) };
    }

    override schema(): SettingsSchema {
        const base = super.schema();
        return {
            fields: [
                ...base.fields,
                { path: 'style.extendLeft', label: msg('drawing.field.extendLeft', 'Extend left'), kind: 'boolean', group: 'line' },
                { path: 'style.extendRight', label: msg('drawing.field.extendRight', 'Extend right'), kind: 'boolean', group: 'line' },
            ],
        };
    }

    protected override writeProps(): Record<string, unknown> {
        return { ...super.writeProps(), showRatios: this.showRatios, showPrices: this.showPrices, labelSide: this.labelSide, background: this.background };
    }

    protected override readProps(props: Record<string, unknown>): void {
        super.readProps(props);
        if (typeof props.showRatios === 'boolean') this.showRatios = props.showRatios;
        if (typeof props.showPrices === 'boolean') this.showPrices = props.showPrices;
        if (props.labelSide === 'left' || props.labelSide === 'right') this.labelSide = props.labelSide;
        if (typeof props.background === 'boolean') this.background = props.background;
    }
}
