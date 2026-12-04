import type { SettingsSchema } from '../schema';
import { LINE_FIELDS, FILL_FIELDS, TEXT_FIELDS } from '../schema';
import type { Projector } from '../geometry';
import { PinnedLabel } from './PinnedLabel';

const PRICE_LABEL_SIZE_OPTIONS = [8, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 40].map((size) => ({
    value: String(size),
    label: String(size),
}));

/** Where the tag sits from its anchor: this far right of it, with its bottom this far above. */
export const PRICE_LABEL_GAP = { x: 7, y: 15 } as const;

/**
 * A price tag pinned to a bar/price: the painter auto-renders the anchor's price value (the text is
 * computed, not typed — so it tracks the level), in a tag up and to the right of the anchor with a
 * short tail down to it.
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

    /** The tag alone: its tail and the anchor under it don't take the pointer. */
    protected override box(proj: Projector): { x: number; y: number; w: number; h: number } | null {
        const box = super.box(proj);
        if (!box) return null;
        const h = box.h + 4;
        return { x: box.x + PRICE_LABEL_GAP.x, y: box.y - PRICE_LABEL_GAP.y - h, w: box.w + 8, h };
    }

    /** Its anchor moves the tag rather than resizing anything. */
    override handleCursor(): string {
        return 'default';
    }

    /** The label value is auto (the price), so expose only styling — not a `text.value` field. */
    schema(): SettingsSchema {
        const fields = [...LINE_FIELDS, ...FILL_FIELDS, ...TEXT_FIELDS.filter((f) => f.path !== 'text.value')];
        return { fields: fields.map((field) => field.path === 'text.size' ? { ...field, options: PRICE_LABEL_SIZE_OPTIONS } : field) };
    }
}
