/** A tag row is this tall, so two lines closer than this would cover each other. */
const TAG_ROW_PX = 22;
/** The gap left between two tags pushed apart. */
const TAG_GAP_PX = 3;

/** One price line's tag strip: where it sits, and which tag keeps the place of honour. */
export interface StackRow {
    el: HTMLElement;
    /** The line's y in the plot, in px. */
    y: number;
    /** Lower wins the rightmost slot — the entry's live profit stays where the eye expects it. */
    rank: number;
}

/**
 * Spread the tags of price lines that sit on top of each other. Tags hang at the right edge of
 * the plot, so a stop loss dragged to break even lands on the entry's tag and hides its running
 * profit. Lines closer together than a tag is tall are treated as one stack: the lowest `rank`
 * keeps the right edge and the rest are laid out to its left, so every tag stays readable.
 *
 * Runs on every chart frame. Only a genuine stack is measured, every width is read before any
 * offset is written (a tag's width does not depend on its offset), and an unchanged offset is
 * not written again — so a frame forces one layout at most instead of one per stacked tag.
 */
export function stackTags(rows: readonly StackRow[], baseRight = 12): void {
    const offsets = new Map<HTMLElement, string>();
    const byY = [...rows].sort((a, b) => a.y - b.y);
    for (let i = 0; i < byY.length; ) {
        let j = i + 1;
        while (j < byY.length && byY[j]!.y - byY[j - 1]!.y < TAG_ROW_PX) j += 1;
        if (j - i > 1) {
            let right = baseRight;
            for (const row of byY.slice(i, j).sort((a, b) => a.rank - b.rank)) {
                offsets.set(row.el, `${right}px`);
                right += row.el.offsetWidth + TAG_GAP_PX;
            }
        }
        i = j;
    }
    for (const r of rows) {
        const next = offsets.get(r.el) ?? '';
        if (r.el.style.right !== next) r.el.style.right = next;
    }
}
