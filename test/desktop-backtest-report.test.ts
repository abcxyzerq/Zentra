import { describe, expect, it } from 'vitest';
import { backtestReport } from '../desktop/algo/backtest-report';
import type { BacktestResult } from '../desktop/algo/backtest';
import type { StrategyTrade } from '../src/plugin';

const H = 3_600_000;
const trade = (id: number, side: 'long' | 'short', open: number, close: number, pnl: number): StrategyTrade => ({
    id: String(id),
    side,
    qty: 0.1,
    entry: { id: `${id}-in`, time: open * H, price: 1.1 },
    exit: { id: `${id}-out`, time: close * H, price: 1.11, comment: 'tp' },
    open: false,
    pnl,
});

function result(trades: StrategyTrade[], equity: number[]): BacktestResult {
    return {
        stats: { trades: 0, wins: 0, losses: 0, winRate: null, profitFactor: null, expectancy: null, averageWin: null, averageLoss: null, netProfit: 0, maxDrawdown: 0, maxDrawdownPct: 0 },
        state: {} as BacktestResult['state'],
        executions: [],
        trades,
        equity,
        equityTime: equity.map((_, i) => i * H),
        refused: [],
        costs: 0,
    };
}

describe('backtest report', () => {
    it('sums the closed trades against the starting balance', () => {
        const r = backtestReport(result([trade(1, 'long', 0, 1, 100), trade(2, 'short', 2, 3, -50)], [10_000, 10_100, 10_100, 10_050]), 10_000, 'EURUSD');
        expect(r.stats).toMatchObject({ trades: 2, wins: 1, losses: 1, net: 50, winRate: 0.5, profitFactor: 2 });
        expect(r.netPct).toBeCloseTo(0.005);
        expect(r.grossProfit).toBe(100);
        expect(r.grossLoss).toBe(50);
        expect(r.trades[0]).toMatchObject({ symbol: 'EURUSD', direction: 'long', net: 100, openedAt: 0, closedAt: H });
        expect(r.equity).toEqual([
            { x: 0, y: 0 },
            { x: H, y: 100 },
            { x: 2 * H, y: 100 },
            { x: 3 * H, y: 50 },
        ]);
        expect(r.drawdown.map((p) => p.y)).toEqual([0, 0, 0, -50]);
        expect(r.maxDrawdown).toBe(50);
        expect(r.maxDrawdownPct).toBeCloseTo(50 / 10_100);
        expect(r.sides.map((s) => [s.key, s.trades, s.net])).toEqual([
            ['Long', 1, 100],
            ['Short', 1, -50],
        ]);
        // One bucket per sign at least: the loser and the winner never share a bar.
        expect(r.returns.filter((b) => b.value > 0).map((b) => b.tone)).toEqual(['loss', 'profit']);
    });

    it('reports the deepest fall in percent, which is not the largest in money once equity compounds', () => {
        // 20,000 -> 15,000 is 25 %; the later 30,000 -> 24,000 is more money but 20 %.
        const r = backtestReport(result([], [10_000, 20_000, 15_000, 30_000, 24_000]), 10_000, 'EURUSD');
        expect(r.maxDrawdown).toBe(6_000);
        expect(r.maxDrawdownPct).toBeCloseTo(0.25);
    });

    it('leaves out the trade still open', () => {
        const open = { ...trade(3, 'long', 0, 1, 20), exit: undefined, open: true };
        const r = backtestReport(result([open], [10_000, 10_020]), 10_000, 'EURUSD');
        expect(r.stats.trades).toBe(0);
        expect(r.equity[r.equity.length - 1]).toEqual({ x: H, y: 20 });
    });

    it('reads an empty run without NaN', () => {
        const r = backtestReport(result([], []), 10_000, 'EURUSD');
        expect(r.stats.trades).toBe(0);
        expect(r.netPct).toBe(0);
        expect(r.maxDrawdown).toBe(0);
        expect(r.maxDrawdownPct).toBe(0);
        expect(r.returns).toEqual([]);
        expect(r.sides).toEqual([]);
    });
});
