import { describe, expect, it } from 'vitest';
import {
    addChart,
    addStrategy,
    canLink,
    effectiveSizing,
    emptyCanvas,
    freeMagic,
    migrate,
    readCanvas,
    removeNode,
    clearSpot,
    type ChartStrategy,
} from '../desktop/algo/strategy-links';
import type { LiveStrategy } from '../desktop/algo/runner';

const run = (over: Partial<LiveStrategy> = {}): LiveStrategy => ({
    key: 's1',
    id: 's1',
    name: 'MA',
    source: 'x',
    symbol: 'EURUSDc',
    timeframe: '60',
    magic: 770_000,
    inputs: { fast: 5 },
    since: 0,
    ...over,
});

describe('strategies canvas', () => {
    it('reads a broken save as an empty canvas and drops links to missing nodes', () => {
        expect(readCanvas('nope')).toEqual(emptyCanvas());
        const c = readCanvas({
            charts: [{ id: 'c1', symbol: 'mt5:EURUSD', timeframe: '60', x: 1, y: 2 }, { id: 'bad' }],
            strategies: [{ id: 's1', x: 3, y: 4 }],
            links: [
                { id: 'l1', strategyId: 's1', chartId: 'c1', magic: 770_000, inputs: { a: 1 } },
                { id: 'l2', strategyId: 's1', chartId: 'c1', magic: 770_001 },
                { id: 'l3', strategyId: 'gone', chartId: 'c1', magic: 770_002 },
            ],
            shared: { size: 2, sizing: 'risk', pyramiding: 99 },
        });
        expect(c.charts).toHaveLength(1);
        expect(c.links.map((l) => l.id)).toEqual(['l1']);
        expect(c.links[0]!.sizing).toBeNull();
        expect(c.shared).toEqual({ size: 2, sizing: 'risk', pyramiding: 50, fromScript: true });
    });

    it('links strategies and charts many to many, each pair once', () => {
        const c = emptyCanvas();
        addStrategy(c, 's1');
        addStrategy(c, 's2');
        const a = addChart(c, 'mt5:EURUSD', '60');
        const b = addChart(c, 'mt5:US30', '15');
        expect(canLink(c, 's1', a.id)).toBe(true);
        c.links.push({ id: 'l1', strategyId: 's1', chartId: a.id, magic: freeMagic(c), inputs: {}, sizing: null });
        expect(canLink(c, 's2', a.id)).toBe(true);
        expect(canLink(c, 's1', a.id)).toBe(false);
        expect(canLink(c, 's1', b.id)).toBe(true);
        expect(canLink(c, 'missing', b.id)).toBe(false);
        expect(freeMagic(c, [770_001])).toBe(770_002);
        expect(b.y).toBeGreaterThan(a.y);
    });

    it('uses the shared sizing unless the link has its own', () => {
        const c = emptyCanvas();
        const custom = { size: 1, sizing: 'equity' as const, pyramiding: 3, fromScript: false };
        expect(effectiveSizing(c, { id: 'l', strategyId: 's', chartId: 'c', magic: 1, inputs: {}, sizing: null })).toBe(c.shared);
        expect(effectiveSizing(c, { id: 'l', strategyId: 's', chartId: 'c', magic: 1, inputs: {}, sizing: custom })).toBe(custom);
    });

    it('removing a node returns its links so their runs stop', () => {
        const c = emptyCanvas();
        addStrategy(c, 's1');
        const a = addChart(c, 'mt5:EURUSD', '60');
        c.links.push({ id: 'l1', strategyId: 's1', chartId: a.id, magic: 770_000, inputs: {}, sizing: null });
        expect(removeNode(c, 'strategy', 's1').map((l) => l.id)).toEqual(['l1']);
        expect(c.links).toEqual([]);
        expect(c.charts).toHaveLength(1);
    });

    it('brings old live runs and chart strategies onto the canvas once', () => {
        const c = emptyCanvas();
        const runs = [run(), run({ key: 's2', id: 's2', symbol: 'US30', magic: 770_003 })];
        const onCharts: ChartStrategy[] = [
            { scriptId: 's1', symbol: 'mt5:EURUSDc', timeframe: '60', inputs: {} },
            { scriptId: 's3', symbol: 'mt5:GBPUSD', timeframe: '15', inputs: { k: 2 } },
        ];
        expect(migrate(c, runs, onCharts)).toBe(true);
        expect(c.links.map((l) => [l.strategyId, l.magic])).toEqual([
            ['s1', 770_000],
            ['s2', 770_003],
            ['s3', 770_001],
        ]);
        expect(c.links[0]!.id).toBe('s1');
        expect(c.charts.map((n) => n.symbol)).toEqual(['mt5:EURUSDc', 'mt5:US30', 'mt5:GBPUSD']);
        expect(migrate(c, runs, onCharts)).toBe(false);
    });

    it('finds a free spot under the boxes a new node would cover', () => {
        const boxes = [
            { x: 0, y: 0, w: 200, h: 100 },
            { x: 0, y: 116, w: 200, h: 100 },
            { x: 400, y: 0, w: 200, h: 100 },
        ];
        expect(clearSpot(boxes, { x: 50, y: 20 }, 200, 100)).toEqual({ x: 50, y: 232 });
        expect(clearSpot(boxes, { x: 220, y: 0 }, 100, 100)).toEqual({ x: 220, y: 0 });
    });
});
