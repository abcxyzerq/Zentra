import { describe, it, expect, vi } from 'vitest';
import { sliceAt, timeframeItems, toolItems } from '../desktop/shell/quick-wheel';
import type { VelaWorkspace } from '../src/workspace';

function fakeWorkspace(favorites: string[], timeframeFavorites: string[] = [], tool: string | null = null) {
    const setTool = vi.fn();
    const setTimeframe = vi.fn();
    const ws = {
        active: { timeframe: '60', chart: { drawings: { favorites: () => favorites, getTool: () => tool, setTool } } },
        getState: () => ({ timeframeFavorites }),
        context: () => ({ setTimeframe }),
    } as unknown as VelaWorkspace;
    return { ws, setTool, setTimeframe };
}

describe('quick wheel', () => {
    it('reads the slice from the direction past the center, clockwise from the top', () => {
        expect(sliceAt(0, -20, 8)).toBe(-1);
        expect(sliceAt(0, -100, 8)).toBe(0);
        expect(sliceAt(100, 0, 8)).toBe(2);
        expect(sliceAt(0, 100, 8)).toBe(4);
        expect(sliceAt(-100, 0, 8)).toBe(6);
        // Just left of the top still belongs to the first slice, which is centered there.
        expect(sliceAt(-10, -100, 8)).toBe(0);
        // Far past the ring still reads by direction.
        expect(sliceAt(0, 900, 8)).toBe(4);
    });

    it('rings the starred tools with the cursor, and arms the one picked', () => {
        const { ws, setTool } = fakeWorkspace(['trendline', 'box', 'nope']);
        const items = toolItems(ws);
        expect(items.map((i) => i.id)).toEqual(['trendline', 'cursor', 'box']);
        expect(items.find((i) => i.id === 'cursor')?.current).toBe(true);
        items[2]!.run();
        expect(setTool).toHaveBeenCalledWith('box');
        items[1]!.run();
        expect(setTool).toHaveBeenLastCalledWith(null);
    });

    it('starts from a starter set before anything is starred', () => {
        const ids = toolItems(fakeWorkspace([]).ws).map((i) => i.id);
        expect(ids).toContain('trendline');
        expect(ids).toContain('cursor');
    });

    it('lists the starred timeframes by duration and switches the chart', () => {
        const { ws, setTimeframe } = fakeWorkspace([], ['D', '5', '60']);
        const items = timeframeItems(ws);
        expect(items.map((i) => [i.label, i.current])).toEqual([['5m', false], ['1h', true], ['1D', false]]);
        items[2]!.run();
        expect(setTimeframe).toHaveBeenCalledWith('D');
    });
});
