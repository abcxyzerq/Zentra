import { describe, expect, it } from 'vitest';
import { fingerprint, mergeSymbolDrawings, readSymbolDrawings, remember, symbolFileKey } from '../desktop/shell/symbol-drawings';

const d = (id: string, price = 1) => ({ id, type: 'trendline', price }) as never;

describe('symbol drawings', () => {
    it('seed a symbol from the first chart that brings drawings', () => {
        expect(mergeSymbolDrawings(null, [d('dw-1')])).toEqual({ drawings: [d('dw-1')], seen: [fingerprint(d('dw-1'))] });
    });

    it('never bring back a drawing removed or changed since a tab saved it', () => {
        // `dw-1` was drawn, then moved; `dw-2` was drawn, then removed.
        const file = { drawings: [d('dw-1', 5)], seen: remember([], [d('dw-1'), d('dw-2'), d('dw-1', 5)]) };
        expect(mergeSymbolDrawings(file, [d('dw-1'), d('dw-2')])).toBe(file);
    });

    it('join a tab drawing the symbol never held, under a free id when its id is taken', () => {
        const file = { drawings: [d('dw-1'), d('dw-4')], seen: remember([], [d('dw-1'), d('dw-4')]) };
        const merged = mergeSymbolDrawings(file, [d('dw-1', 9), d('dw-7', 3)]);
        expect(merged.drawings.map((x) => (x as { id: string }).id)).toEqual(['dw-1', 'dw-4', 'dw-8', 'dw-7']);
        expect(merged.drawings[2]).toEqual(d('dw-8', 9));
        // Merging the same tab again adds nothing.
        expect(mergeSymbolDrawings(merged, [d('dw-1', 9), d('dw-7', 3)])).toBe(merged);
    });

    it('read a stored file defensively', () => {
        expect(readSymbolDrawings(null)).toBeNull();
        expect(readSymbolDrawings('not json')).toBeNull();
        const read = readSymbolDrawings('{"drawings":[{"id":"x"},{"nope":1}]}');
        expect(read?.drawings).toEqual([{ id: 'x' }]);
        expect(read?.seen).toEqual([fingerprint({ id: 'x' } as never)]);
    });

    it('cap the remembered fingerprints', () => {
        const many = Array.from({ length: 2100 }, (_, i) => d(`dw-${i}`));
        expect(remember([], many)).toHaveLength(2000);
    });

    it('name one file per symbol, in the file-name characters only', () => {
        expect(symbolFileKey('EURUSDc')).toBe('vela-desktop-drawings-EURUSDc');
        expect(symbolFileKey('US30#')).not.toBe(symbolFileKey('US30'));
        expect(symbolFileKey('A/B_C')).not.toBe(symbolFileKey('A_2FB_C'));
        expect(symbolFileKey('US30#.cash/x_y')).toMatch(/^[A-Za-z0-9._-]+$/);
    });
});
