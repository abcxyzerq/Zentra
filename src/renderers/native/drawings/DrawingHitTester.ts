import type { Drawing, Projector } from '../../../core/drawings';

/** Pixel tolerance for grabbing a drawing's outline: 3 px either side of the stroke. */
export const HIT_TOLERANCE = 3;

/** The tolerance handed to `hitHandle`: drawings add 3 px to it, so a handle grabs within
 *  8 px of its center, wider than the outline so a handle wins near a corner. */
export const HANDLE_TOLERANCE = 5;

/**
 * The topmost drawing whose body is within `tol` px of (x,y), searching front→back
 * (highest z first). Hidden drawings are skipped. `drawings` is expected in ascending
 * paint order (the store's `all()`), so we iterate from the end. A drawing in `selected`
 * also answers anywhere inside its filled area.
 */
export function topDrawingAt(
    drawings: readonly Drawing[],
    x: number,
    y: number,
    proj: Projector,
    tol = HIT_TOLERANCE,
    selected?: ReadonlySet<string>,
): Drawing | null {
    for (let i = drawings.length - 1; i >= 0; i -= 1) {
        const d = drawings[i]!;
        if (!d.visible || !inOwnPane(d, y, proj)) continue;
        if (d.hitTest(x, y, proj, tol) || (selected?.has(d.id) && d.hitInterior(x, y, proj))) return d;
    }
    return null;
}

/**
 * Whether pixel row `y` lies inside the pane `d` is painted in. The painter clips each drawing to
 * its pane, and paints nothing on a hidden one (collapsed / zeroed by a maximize) — so an invisible
 * body or handle (one on a hidden pane, or priced past its pane's edge into the next) must not
 * swallow presses meant for what IS visible there.
 */
export function inOwnPane(d: Drawing, y: number, proj: Projector): boolean {
    if (!proj.paneRect) return true; // no pane geometry → painted unclipped
    const rect = proj.paneRect(d.paneId);
    return rect != null && rect.height > 0 && y >= rect.top && y <= rect.top + rect.height;
}

/**
 * What a selection-wide delete removes: a lone selected drawing goes regardless, but inside a
 * multi-selection a LOCKED drawing is protected — the others go and it stays (selected).
 */
export function deletableSelection(selected: Iterable<string>, drawings: readonly Drawing[]): string[] {
    const ids = [...selected];
    if (ids.length < 2) return ids;
    return ids.filter((id) => !drawings.find((d) => d.id === id)?.locked);
}

/**
 * What a delete-at-cursor press removes when `hit` is the drawing under it. A hit on a member of
 * a multi-selection (with `withSelection`) takes the selection's deletable members — even when
 * the hit itself is locked, so a middle-click on the locked one still clears the rest of the
 * group. Any other locked hit is protected and nothing is removed.
 */
export function deleteTargets(hit: Drawing, selected: ReadonlySet<string>, drawings: readonly Drawing[], withSelection: boolean): string[] {
    if (withSelection && selected.size >= 2 && selected.has(hit.id)) return deletableSelection(selected, drawings);
    return hit.locked ? [] : [hit.id];
}
