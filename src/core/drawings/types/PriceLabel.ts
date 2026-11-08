import type { SettingsSchema } from '../schema';
import { LINE_FIELDS, FILL_FIELDS, TEXT_FIELDS } from '../schema';
import type { Projector } from '../geometry';
import { PinnedLabel } from './PinnedLabel';

const PRICE_LABEL_SIZE_OPTIONS = [8, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 40].map((size) => ({
    value: String(size),
    label: String(size),
}));

/**
 * A price tag pinned to a bar/price: the painter auto-renders the anchor's price value (the text is
 * computed, not typed — so it tracks the level), with a left-pointing tag at the exact pixel.
 */
export class PriceLabel extends PinnedLabel {
    readonly type = 'pricelabel' as const;

    /** Sized from the (approximate) price string — the painter formats it precisely. */
    protected override labelText(): string {
        const p = this.anchors[0]?.price;
        if (p == null) return '0.00';
        const a = Math.abs(p);
        const decimals = a >= 100 ? 0 : a >= 1 ? 2 : a >= 0.01 ? 4 : 6;
        return p.toFixed(decimals).replace(/\B(?=(\d{3})+(?:\.|$))/g, ',');
    }

    /** The hit box includes the pointer, vertical padding, and centered tag body. */
    protected override box(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const box = super.box(proj);
        if (!box) return null;
        const h = box.h + 4;
        return { x: box.x, y: box.y - h / 2, w: box.w + 14, h };
    }

    /** The label value is auto (the price), so expose only styling — not a `text.value` field. */
    schema(): SettingsSchema {
        const fields = [...LINE_FIELDS, ...FILL_FIELDS, ...TEXT_FIELDS.filter((f) => f.path !== 'text.value')];
        return { fields: fields.map((field) => field.path === 'text.size' ? { ...field, options: PRICE_LABEL_SIZE_OPTIONS } : field) };
    }
}
