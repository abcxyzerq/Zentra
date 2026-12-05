// A right-clicked position offers Reverse; other drawings do not, and a locked position greys it out.
import { describe, expect, it } from 'vitest';
import { drawingItems } from '../src/widget/context-menu-model';

describe('drawing context menu', () => {
    const ids = (items: ReturnType<typeof drawingItems>): string[] => items.map((i) => i.id);

    it('offers Reverse to a position, after Copy and before Lock', () => {
        const items = drawingItems({ locked: false, templates: [], reversible: true });
        const at = ids(items).indexOf('drawing:reverse');
        expect(ids(items).slice(at - 1, at + 2)).toEqual(['drawing:copy', 'drawing:reverse', 'drawing:lock']);
        expect(items[at]!.label).toBe('Reverse');
        expect(drawingItems({ locked: true, templates: [], reversible: true })[at]!.disabled).toBe(true);
    });

    it('leaves Reverse out for other drawings', () => {
        expect(ids(drawingItems({ locked: false, templates: [] }))).not.toContain('drawing:reverse');
    });
});
