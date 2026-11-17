import { describe, it, expect } from 'vitest';
import { positionsChanged } from '../desktop/fill-sound';
import type { Mt5Snapshot } from '../src/data/providers/mt5';

const snap = (positions: Array<[number, number]>, login = 1): Mt5Snapshot =>
    ({
        account: { login, server: 'Demo' },
        positions: positions.map(([ticket, volume]) => ({ ticket, volume })),
        orders: [],
    }) as unknown as Mt5Snapshot;

describe('order-filled sound trigger', () => {
    it('sounds when a position opens, closes or changes volume', () => {
        expect(positionsChanged(snap([[1, 0.1]]), snap([[1, 0.1], [2, 0.05]]))).toBe(true); // filled
        expect(positionsChanged(snap([[1, 0.1], [2, 0.05]]), snap([[1, 0.1]]))).toBe(true); // TP or SL hit
        expect(positionsChanged(snap([[1, 0.1]]), snap([[2, 0.1]]))).toBe(true); // one closed, one opened
        expect(positionsChanged(snap([[1, 0.1]]), snap([[1, 0.05]]))).toBe(true); // partial close
    });

    it('stays quiet for unchanged positions, a missing snapshot, or another account', () => {
        expect(positionsChanged(snap([[1, 0.1]]), snap([[1, 0.1]]))).toBe(false);
        expect(positionsChanged(null, snap([[1, 0.1]]))).toBe(false);
        expect(positionsChanged(snap([[1, 0.1]]), null)).toBe(false);
        expect(positionsChanged(snap([[1, 0.1]], 1), snap([[7, 0.1]], 2))).toBe(false);
    });
});
