import { describe, expect, it } from 'vitest';
import { plan, wantAt } from '../desktop/algo/reconcile';
import { runBacktest } from '../desktop/algo/backtest';
import { runScript, type ScriptTarget } from '../desktop/indicators/script/runtime';
import type { PaperSpec } from '../desktop/replay/paper';
import type { OHLCV } from '../src/plugin';

const TICK = 0.00001;
const want = (side: 'long' | 'short' | 'flat', sl = 0, tp = 0, volume = 0.1) => ({ side, volume, sl, tp, since: 0 });
const held = (side: 'long' | 'short', sl = 0, tp = 0) => ({ side, volume: 0.1, sl, tp });

describe('reconcile plan', () => {
    it('opens, closes and reverses', () => {
        expect(plan(null, want('long', 1.09), TICK)).toEqual([{ kind: 'open', side: 'long', volume: 0.1, sl: 1.09, tp: 0 }]);
        expect(plan(null, want('flat'), TICK)).toEqual([]);
        expect(plan(held('long'), want('flat'), TICK)).toEqual([{ kind: 'close' }]);
        expect(plan(held('long'), want('short'), TICK)).toEqual([{ kind: 'close' }, { kind: 'open', side: 'short', volume: 0.1, sl: 0, tp: 0 }]);
    });

    it('is idempotent and only moves stops while held', () => {
        expect(plan(held('long', 1.09, 1.2), want('long', 1.09, 1.2), TICK)).toEqual([]);
        expect(plan(held('long', 1.09, 1.2), want('long', 1.09 + TICK / 4, 1.2), TICK)).toEqual([]);
        expect(plan(held('long', 1.09, 1.2), want('long', 1.095, 1.2), TICK)).toEqual([{ kind: 'modify', sl: 1.095, tp: 1.2 }]);
    });

    it('keeps the side on a null signal and the entry volume while held', () => {
        const t: ScriptTarget = { signal: [1, null, null, 0], volume: [0.1, 0.5, 0.5, 0.5], sl: [1, 2, 3, 4], tp: [0, 0, 0, 0] };
        const w0 = wantAt(t, 0, null);
        const w1 = wantAt(t, 1, w0);
        expect(w1).toEqual({ side: 'long', volume: 0.1, sl: 2, tp: 0, since: 0 });
        expect(wantAt(t, 3, w1).side).toBe('flat');
        const gaps: ScriptTarget = { signal: [1, null], volume: [0.1, 0.1], sl: [1, null], tp: [null, null] };
        expect(wantAt(gaps, 1, wantAt(gaps, 0, null))).toMatchObject({ sl: 1, tp: 0 });
    });
});

const spec: PaperSpec = {
    symbol: 'EURUSD',
    digits: 5,
    tickSize: TICK,
    tickValueProfit: 1,
    tickValueLoss: 1,
    volumeMin: 0.01,
    volumeMax: 100,
    volumeStep: 0.01,
    currencyProfit: 'USD',
    spread: 0,
};
const bar = (i: number, open: number, high: number, low: number, close: number): OHLCV => ({ time: i * 3_600_000, open, high, low, close, volume: 1 });

describe('backtest', () => {
    it('trades a decision at the next bar open, never on the bar that made it', () => {
        const bars = [bar(0, 1.1, 1.101, 1.099, 1.1), bar(1, 1.102, 1.103, 1.101, 1.102), bar(2, 1.105, 1.106, 1.104, 1.105)];
        const target: ScriptTarget = { signal: [1, null, 0], volume: [0.1, 0.1, 0.1], sl: [0, 0, 0], tp: [0, 0, 0] };
        const r = runBacktest(bars, target, { spec });
        expect(r.trades).toHaveLength(1);
        expect(r.trades[0]!.entry).toMatchObject({ time: bars[1]!.time, price: 1.102 });
        // The flat wish of bar 2 is only traded at bar 3's open, which does not exist: still open.
        expect(r.trades[0]!.open).toBe(true);
    });

    it('only warms up before the start: no trade on a signal from before it, equity from it on', () => {
        const bars = [0, 1, 2, 3, 4, 5].map((i) => bar(i, 1.1, 1.1, 1.1, 1.1));
        const target: ScriptTarget = { signal: [1, null, null, null, -1, null], volume: Array(6).fill(0.1), sl: Array(6).fill(0), tp: Array(6).fill(0) };
        const r = runBacktest(bars, target, { spec, start: bars[3]!.time });
        expect(r.trades).toHaveLength(1);
        expect(r.trades[0]).toMatchObject({ side: 'short', entry: { time: bars[5]!.time } });
        expect(r.equity).toHaveLength(3);
        expect(r.equityTime).toEqual([bars[3]!.time, bars[4]!.time, bars[5]!.time]);
    });

    it('takes the stop loss inside a bar, and the stop when both levels are hit', () => {
        const bars = [bar(0, 1.1, 1.1, 1.1, 1.1), bar(1, 1.1, 1.1, 1.1, 1.1), bar(2, 1.1, 1.12, 1.08, 1.1)];
        const target: ScriptTarget = { signal: [1, null, null], volume: [0.1, 0.1, 0.1], sl: [1.09, 1.09, 1.09], tp: [1.11, 1.11, 1.11] };
        const r = runBacktest(bars, target, { spec });
        expect(r.trades[0]).toMatchObject({ open: false, exit: { price: 1.09, comment: 'sl' } });
        expect(r.stats.losses).toBe(1);
        expect(r.executions.map((e) => e.kind)).toEqual(['entry', 'exit']);
    });

    it('stays flat after a stop until the next signal', () => {
        const flatBar = (i: number) => bar(i, 1.1, 1.1, 1.1, 1.1);
        const bars = [flatBar(0), flatBar(1), bar(2, 1.1, 1.1, 1.08, 1.09), flatBar(3), flatBar(4), flatBar(5), flatBar(6)];
        const target: ScriptTarget = { signal: [1, null, null, null, 1, null, null], volume: bars.map(() => 0.1), sl: bars.map(() => 1.09), tp: bars.map(() => null) };
        const r = runBacktest(bars, target, { spec });
        // Stopped out at bar 2, still long by the standing wish, but reopened only after the signal of bar 4.
        expect(r.trades.map((t) => [t.entry.time, t.exit?.comment ?? 'open'])).toEqual([
            [bars[1]!.time, 'sl'],
            [bars[5]!.time, 'open'],
        ]);
    });

    it('runs a script strategy end to end', () => {
        const closes = [1, 1, 1, 2, 3, 4, 3, 2, 1, 1];
        const bars = closes.map((c, i) => bar(i, c, c, c, c));
        const src = `strategy('Cross', { volume: 0.2 });
const sig = close.map((c, i) => (ta.crossover(close, 1.5)[i] ? 1 : ta.crossunder(close, 2.5)[i] ? -1 : null));
target(sig);`;
        const out = runScript(src, bars);
        expect(out.strategy).toEqual({ volume: 0.2 });
        const r = runBacktest(bars, out.target!, { spec: { ...spec, symbol: 'X', tickSize: 0.01, digits: 2 } });
        expect(r.trades.map((t) => [t.side, t.entry.price, t.qty])).toEqual([
            ['long', 3, 0.2],
            ['short', 1, 0.2],
        ]);
    });
});
