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
 * Measuring costs a layout read, so only a genuine stack is measured — the common case, where no
 * two lines are close, just clears the inline offsets and returns.
 */
export function stackTags(rows: readonly StackRow[], baseRight = 12): void {
    for (const r of rows) r.el.style.right = '';
    if (rows.length < 2) return;
    const byY = [...rows].sort((a, b) => a.y - b.y);
    for (let i = 0; i < byY.length; ) {
        let j = i + 1;
        while (j < byY.length && byY[j]!.y - byY[j - 1]!.y < TAG_ROW_PX) j += 1;
        if (j - i > 1) {
            let right = baseRight;
            for (const row of byY.slice(i, j).sort((a, b) => a.rank - b.rank)) {
                row.el.style.right = `${right}px`;
                right += row.el.offsetWidth + TAG_GAP_PX;
            }
        }
        i = j;
    }
}
