import { FibLevels } from './FibLevels';
import type { FibLevel } from './FibRatios';
import { FIB_PRESETS } from '../fibPresets';
import { msg } from '../../i18n/message';
import type { SettingsSchema } from '../schema';

/** The classic set: the standard pullback ratios on, the rest of the ladder off. */
const LEVELS = FIB_PRESETS[0]!.levels;

/**
 * Fibonacci retracement: horizontal levels between two swing anchors. Level 0 sits on the
 * second anchor and level 1 on the first, so the levels measure the pullback from the
 * point just placed; `reverse` puts level 0 on the first anchor instead.
 */
export class FibRetracement extends FibLevels {
    readonly type = 'fibretracement' as const;

    /** Level 0 on the first anchor (the layout drawings had before the default flipped). */
    declare reverse: boolean;
    /** Interpolate each level in log-price space when both anchors are positive. */
    declare logScale: boolean;
    /** A dashed line from one anchor to the other, under the levels. */
    declare trendLine: boolean;

    constructor(init: ConstructorParameters<typeof FibLevels>[0]) {
        super(init);
        if (this.reverse === undefined) this.reverse = false;
        if (this.logScale === undefined) this.logScale = false;
        if (this.trendLine === undefined) this.trendLine = true;
    }

    defaultLevels(): readonly FibLevel[] {
        return LEVELS;
    }

    protected override levelPrice(ratio: number, p1: number, p2: number): number {
        const startPrice = this.reverse ? p1 : p2;
        const endPrice = this.reverse ? p2 : p1;
        if (!this.logScale || p1 <= 0 || p2 <= 0) return startPrice + ratio * (endPrice - startPrice);
        if (ratio === 0) return startPrice;
        if (ratio === 1) return endPrice;
        const start = Math.log(startPrice);
        return Math.exp(start + ratio * (Math.log(endPrice) - start));
    }

    override schema(): SettingsSchema {
        const base = super.schema();
        return { fields: [...base.fields, { path: 'trendLine', label: msg('drawing.fibretracement.trendLine', 'Trend line'), kind: 'boolean', group: 'line' }] };
    }

    protected override writeProps(): Record<string, unknown> {
        return { ...super.writeProps(), reverse: this.reverse, logScale: this.logScale, trendLine: this.trendLine };
    }

    protected override readProps(props: Record<string, unknown>): void {
        super.readProps(props);
        // A document saved before the flag existed was laid out with level 0 on the first
        // anchor; keep it that way instead of letting it jump to the new default.
        this.reverse = typeof props.reverse === 'boolean' ? props.reverse : true;
        this.logScale = typeof props.logScale === 'boolean' ? props.logScale : false;
        // Drawings saved before the trend line existed keep their look.
        this.trendLine = typeof props.trendLine === 'boolean' ? props.trendLine : false;
    }
}
