// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { stackTags, type StackRow } from '../desktop/trading/tag-stack';

/** A tag strip of a fixed width (jsdom lays nothing out, so the width is declared). */
function tag(width: number): HTMLElement {
    const el = document.createElement('div');
    Object.defineProperty(el, 'offsetWidth', { value: width });
    return el;
}

const row = (y: number, rank: number, width = 60): StackRow => ({ el: tag(width), y, rank });

describe('price-line tag stacking', () => {
    it('leaves tags alone while their lines are far enough apart', () => {
        const rows = [row(100, 0), row(300, 2), row(50, 1)];
        stackTags(rows);
        expect(rows.map((r) => r.el.style.right)).toEqual(['', '', '']);
    });

    it('a stop loss at break even moves off the entry tag, which keeps its place', () => {
        const entry = row(200, 0, 90);
        const sl = row(201, 2, 60);
        stackTags([entry, sl]);
        expect(entry.el.style.right).toBe('12px'); // the live profit stays where it was
        expect(sl.el.style.right).toBe('105px'); // 12 + 90 + 3, clear to its left
    });

    it('stacks three touching lines in rank order and keeps separate groups apart', () => {
        const entry = row(200, 0, 50);
        const tp = row(205, 1, 40);
        const sl = row(210, 2, 30);
        const far = row(400, 0, 70);
        stackTags([sl, far, tp, entry]);
        expect([entry, tp, sl].map((r) => r.el.style.right)).toEqual(['12px', '65px', '108px']);
        expect(far.el.style.right).toBe('');
    });

    it('reads every width before writing any offset, and leaves unchanged offsets alone', () => {
        // Each frame runs this: a write between two reads forces a layout per stacked tag.
        const log: string[] = [];
        const spy = (width: number): HTMLElement => {
            const el = document.createElement('div');
            let right = '';
            Object.defineProperty(el, 'offsetWidth', { get: () => (log.push('read'), width) });
            Object.defineProperty(el, 'style', { value: { get right() { return right; }, set right(v: string) { log.push('write'); right = v; } } });
            return el;
        };
        const rows: StackRow[] = [{ el: spy(50), y: 200, rank: 0 }, { el: spy(40), y: 205, rank: 1 }, { el: spy(30), y: 210, rank: 2 }];
        stackTags(rows);
        expect(log.lastIndexOf('read')).toBeLessThan(log.indexOf('write'));
        log.length = 0;
        stackTags(rows);
        expect(log.filter((e) => e === 'write')).toEqual([]);
    });

    it('clears an offset once the lines move apart again', () => {
        const a = row(200, 0, 50);
        const b = row(205, 1, 40);
        stackTags([a, b]);
        expect(b.el.style.right).toBe('65px');
        b.y = 400;
        stackTags([a, b]);
        expect([a.el.style.right, b.el.style.right]).toEqual(['', '']);
    });
});
