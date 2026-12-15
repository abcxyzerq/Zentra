import { describe, expect, it } from 'vitest';
import { runBacktest } from '../desktop/algo/backtest';
import { DEFAULT_PROPS, orderVolume, sharedProps, strategyPropSchema, strategyProps, type StrategyProps } from '../desktop/algo/properties';
import { runScript, type ScriptTarget } from '../desktop/indicators/script/runtime';
import type { PaperSpec } from '../desktop/replay/paper';
import type { OHLCV } from '../src/plugin';

const TICK = 0.00001;
const spec: PaperSpec = { symbol: 'EURUSD', digits: 5, tickSize: TICK, tickValueProfit: 1, tickValueLoss: 1, volumeMin: 0.01, volumeMax: 100, volumeStep: 0.01, currencyProfit: 'USD', spread: 0.0001 };
const bar = (i: number, open: number, high = open, low = open, close = open): OHLCV => ({ time: i * 3_600_000, open, high, low, close, volume: 1 });
const flat = (n: number) => Array.from({ length: n }, (_, i) => bar(i, 1.1));
/** A target sized by the properties: the script gave target() no volume. */
const unsized = (signal: Array<number | null>, sl: Array<number | null> = signal.map(() => null)): ScriptTarget => ({ signal, volume: signal.map(() => 0.1), sl, tp: signal.map(() => null), sized: false });
const props = (over: Partial<StrategyProps>): StrategyProps => ({ ...DEFAULT_PROPS, ...over });

describe('strategy properties', () => {
    it('lists the properties, the order size defaulting to the strategy volume', () => {
        const schema = strategyPropSchema(0.3);
        expect(schema.map((s) => s.key)).toEqual(['initial_capital', 'order_size', 'order_size_type', 'pyramiding', 'leverage', 'spread_type', 'spread', 'commission', 'commission_type', 'slippage']);
        expect(schema.find((s) => s.key === 'order_size')!.defval).toBe(0.3);
        expect(strategyProps({}, 0.3)).toEqual({ ...DEFAULT_PROPS, size: 0.3 });
    });

    it('reads saved values and drops ones out of range', () => {
        const p = strategyProps({ initial_capital: 5000, order_size_type: '% risk', pyramiding: 3, spread_type: 'Fixed', spread: 12, commission: -1, slippage: 2 }, 0.1);
        expect(p).toMatchObject({ capital: 5000, sizing: 'risk', pyramiding: 3, spread: 12, commission: 0, slippage: 2 });
        expect(strategyProps({ initial_capital: 0, pyramiding: 0, order_size_type: 'bogus' }, 0.1)).toMatchObject({ capital: 10_000, pyramiding: 1, sizing: 'lots' });
    });

    it('sizes a position by lots, by a share of the equity at account leverage, or by the risk to its stop', () => {
        expect(orderVolume(props({ size: 0.25 }), spec, 10_000, 1.1, 0)).toBe(0.25);
        // 10% of 10 000 = 1 000 margin; at 1:100 leverage a lot at 1.1 needs 1 100 margin -> 0.90 lots.
        expect(orderVolume(props({ sizing: 'equity', size: 10, leverage: 100 }), spec, 10_000, 1.1, 0)).toBe(0.9);
        // At 1:1 leverage, 10% of 10 000 = 1 000 notional is under 0.01 lots (1 100), while 100% of 100 000 is 0.90 lots.
        expect(() => orderVolume(props({ sizing: 'equity', size: 10, leverage: 1 }), spec, 10_000, 1.1, 0)).toThrow(/smallest/);
        expect(orderVolume(props({ sizing: 'equity', size: 100, leverage: 1 }), spec, 100_000, 1.1, 0)).toBe(0.9);
        // XAUUSD at 3 730 (100 oz/lot -> 373 000 notional, 3 730 margin at 1:100): 1% of 10 000 = 100 margin -> 0.02 lots.
        const xau: PaperSpec = { ...spec, symbol: 'XAUUSD', digits: 2, tickSize: 0.01, tickValueProfit: 1, tickValueLoss: 1 };
        expect(orderVolume(props({ sizing: 'equity', size: 1, leverage: 100 }), xau, 10_000, 3730, 0)).toBe(0.02);
        // 1% of 10 000 = 100 at risk over a 50-point stop: 2 lots; on XAUUSD over a $10 stop: 0.10 lots.
        expect(orderVolume(props({ sizing: 'risk', size: 1 }), spec, 10_000, 1.1, 1.0995)).toBe(2);
        expect(orderVolume(props({ sizing: 'risk', size: 1 }), xau, 10_000, 3730, 3720)).toBe(0.1);
        expect(() => orderVolume(props({ sizing: 'risk', size: 1 }), spec, 10_000, 1.1, 0)).toThrow(/stop loss/);
        expect(() => orderVolume(props({ sizing: 'risk', size: 1 }), spec, 10_000, 1.1, 1.1)).toThrow(/away from the entry/);
    });
});

describe('backtest with properties', () => {
    it('starts from the initial capital and sizes by the order size', () => {
        const r = runBacktest(flat(4), unsized([1, null, null, null]), { spec, props: props({ capital: 2000, size: 0.4 }) });
        expect(r.state.initialCapital).toBe(2000);
        expect(r.trades[0]!.qty).toBe(0.4);
    });

    it('keeps the volume a script gives target()', () => {
        const target: ScriptTarget = { ...unsized([1, null, null]), volume: [0.7, 0.7, 0.7], sized: true };
        expect(runBacktest(flat(3), target, { spec, props: props({ size: 0.4 }) }).trades[0]!.qty).toBe(0.7);
    });

    it('fills at a fixed spread and slips market fills and stops, not targets', () => {
        const bars = [bar(0, 1.1), bar(1, 1.1), bar(2, 1.1, 1.1, 1.09, 1.095)];
        const r = runBacktest(bars, unsized([1, null, null], [1.0950, 1.0950, 1.0950]), { spec, props: props({ spread: 20, slippage: 3 }) });
        // Ask = 1.1 + 20 points, plus 3 points of slippage.
        expect(r.trades[0]!.entry.price).toBeCloseTo(1.10023, 5);
        expect(r.trades[0]!.exit!.price).toBeCloseTo(1.09497, 5);
    });

    it('charges commission on both sides of each trade', () => {
        const bars = [bar(0, 1.1), bar(1, 1.1), bar(2, 1.1), bar(3, 1.1)];
        const target = unsized([1, null, 0, null]);
        const base = runBacktest(bars, target, { spec, props: props({ size: 1 }) }).trades[0]!.pnl!;
        expect(runBacktest(bars, target, { spec, props: props({ size: 1, commission: 3.5 }) }).trades[0]!.pnl).toBeCloseTo(base - 7, 6);
        expect(runBacktest(bars, target, { spec, props: props({ size: 1, commission: 2, commissionType: 'order' }) }).trades[0]!.pnl).toBeCloseTo(base - 4, 6);
        // 0.01% of 110 000 a side.
        expect(runBacktest(bars, target, { spec: { ...spec, spread: 0 }, props: props({ size: 1, commission: 0.01, commissionType: 'percent' }) }).trades[0]!.pnl).toBeCloseTo(-22, 6);
        expect(runBacktest(bars, target, { spec, props: props({ size: 1, commission: 3.5 }) }).costs).toBeCloseTo(7, 6);
    });

    it('adds a position on each new signal up to the pyramiding limit, and a reverse closes them all', () => {
        const r = runBacktest(flat(7), unsized([1, 1, 1, null, -1, null, null]), { spec, props: props({ pyramiding: 2 }) });
        const longs = r.trades.filter((t) => t.side === 'long');
        expect(longs.map((t) => t.entry.time)).toEqual([3_600_000, 7_200_000]);
        expect(longs.every((t) => !t.open && t.exit!.time === 5 * 3_600_000)).toBe(true);
        expect(r.trades.filter((t) => t.side === 'short')).toHaveLength(1);
        // One position at a time without pyramiding.
        expect(runBacktest(flat(7), unsized([1, 1, 1, null, -1, null, null]), { spec }).trades.filter((t) => t.side === 'long')).toHaveLength(1);
    });

    it('refuses a risk-sized entry without a stop', () => {
        const r = runBacktest(flat(3), unsized([1, null, null]), { spec, props: props({ sizing: 'risk', size: 1 }) });
        expect(r.trades).toHaveLength(0);
        expect(r.refused[0]!.reason).toMatch(/stop loss/);
    });

    it('marks a script target sized only when target() got a volume', () => {
        const bars = flat(3);
        expect(runScript(`strategy('S'); target([1, null, null]);`, bars).target!.sized).toBe(false);
        expect(runScript(`strategy('S'); target([1, null, null], { volume: 0.5 });`, bars).target!.sized).toBe(true);
    });
});

describe('script engine properties', () => {
    // The engine runs scripts in a worker; here the "worker" runs them in the test's own thread.
    class InlineWorker {
        onmessage: ((e: { data: unknown }) => void) | null = null;
        postMessage(req: { id: number; source: string; bars: OHLCV[]; inputs: Record<string, number>; tolerant: boolean }): void {
            queueMicrotask(() => this.onmessage?.({ data: { id: req.id, result: runScript(req.source, req.bars, req.inputs, req.tolerant) } }));
        }
        terminate(): void {}
    }

    it('gives a strategy a Properties tab and runs its backtest with the values set there', async () => {
        const saved = globalThis.Worker;
        globalThis.Worker = InlineWorker as unknown as typeof Worker;
        try {
            const { ScriptEngine } = await import('../desktop/indicators/script/engine');
            const engine = new ScriptEngine(() => Promise.resolve(spec));
            expect((await engine.prepare(`indicator('I'); plot(close);`, 'i')).props).toBeUndefined();
            const prepared = await engine.prepare(`strategy('S', { volume: 0.3 }); target(close.map(() => 1));`, 's');
            expect(prepared.props!.find((p) => p.key === 'order_size')!.defval).toBe(0.3);
            const models: unknown[] = [];
            const session = engine.execute(
                { prepared, market: { symbol: 'EURUSD', timeframe: '60' }, bars: flat(5), props: { initial_capital: 2000 }, mode: 'static' },
                { onModel: (m) => models.push(m) },
            );
            const capital = async () => {
                await new Promise((r) => setTimeout(r, 0));
                return (await session.getContext!(['strategy']))!.strategy!.initialCapital;
            };
            expect(await capital()).toBe(2000);
            session.update({}, { initial_capital: 3000 });
            expect(await capital()).toBe(3000);
            expect(models).toHaveLength(2);
            // The settings dialog keeps its Properties tab after a run.
            expect(models[1]).toMatchObject({ props: prepared.props, propValues: { initial_capital: 3000, order_size: 0.3 } });
        } finally {
            globalThis.Worker = saved;
        }
    });
});

describe('sharedProps', () => {
    it('keeps the shared properties a newer save holds', () => {
        const saved = { capital: 5_000 };
        const out = sharedProps(saved, { a: { props: { capital: 1 } } }, ['a']);
        expect(out).toEqual({ capital: 5_000 });
        expect(out).not.toBe(saved);
    });

    it('takes an older save\'s properties from the first picked strategy that has any', () => {
        const legacy = { a: {}, b: { props: {} }, c: { props: { capital: 2_000, leverage: 50 } }, d: { props: { capital: 9 } } };
        const out = sharedProps(undefined, legacy, ['x', 'a', 'b', 'c', 'd']);
        expect(out).toEqual({ capital: 2_000, leverage: 50 });
        expect(out).not.toBe(legacy.c.props);
    });

    it('falls back to the defaults on a missing or broken save', () => {
        expect(sharedProps(null, {}, ['a'])).toEqual({});
        expect(sharedProps([1], { a: { props: [] as never } }, ['a'])).toEqual({});
    });
});
