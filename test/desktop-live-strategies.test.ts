import { beforeEach, describe, expect, it, vi } from 'vitest';
import { statePersistenceHandlers } from '../src/plugin';
import { canvasStore } from '../desktop/algo/strategy-links';
import { runOnChart } from '../desktop/shell/script-library';
import { registerScriptPanel } from '../desktop/shell/script-panel';
import { STRATEGY_PANEL_ID } from '../desktop/shell/live-strategies';

const strategy = { id: 's1', name: 'MA cross', source: 'strategy("x"); target([]);', updatedAt: 0 };

describe('strategies leave charts for the Strategies canvas', () => {
    beforeEach(() => canvasStore.reset());

    it('puts a strategy on the canvas once and opens it instead of adding it to the chart', async () => {
        const ctx = { addIndicator: vi.fn(), togglePanel: vi.fn(), chart: { indicators: () => [] } };
        const first = await runOnChart(ctx as never, strategy as never);
        await runOnChart(ctx as never, strategy as never);

        expect(first).toEqual({ error: null, updated: false, strategies: true });
        expect(canvasStore.get().strategies.map((s) => s.id)).toEqual(['s1']);
        expect(ctx.togglePanel).toHaveBeenCalledWith(STRATEGY_PANEL_ID, true);
        expect(ctx.addIndicator).not.toHaveBeenCalled();
    });

    it('moves a strategy saved on a chart layout onto the canvas as a paused link, and keeps indicators on the chart', () => {
        registerScriptPanel();
        const handler = statePersistenceHandlers('cell').find((h) => h.key === 'zentra.scripts');
        const ctx = { cellId: 'c1', chart: { market: { symbol: 'mt5:EURUSD', timeframe: '15' } }, addIndicator: vi.fn(), addNativeIndicator: vi.fn() };
        handler!.restore(
            [
                { id: 'script:s1', name: 'MA cross', script: strategy.source, inputs: { fast: 5 } },
                { id: 'script:i1', name: 'My EMA', script: "indicator('My EMA'); plot([]);" },
            ],
            ctx as never,
        );

        expect(ctx.addIndicator).toHaveBeenCalledTimes(1);
        expect(ctx.addIndicator.mock.calls[0]![0].id).toBe('script:i1');
        const c = canvasStore.get();
        expect(c.charts.map((n) => [n.symbol, n.timeframe])).toEqual([['mt5:EURUSD', '15']]);
        expect(c.links).toEqual([expect.objectContaining({ strategyId: 's1', chartId: c.charts[0]!.id, inputs: { fast: 5 } })]);
    });
});
