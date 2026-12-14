import { describe, expect, it, vi } from 'vitest';
import type { AlgoRunner, LiveState } from '../desktop/algo/runner';
import { liveOn, registerLiveStrategies, setLiveRunner, startLive, updateLive } from '../desktop/shell/live-strategies';

type Handler = (payload: { id: string }) => void;

/** A chart on `symbol` holding indicators with these inputs; `emit` fires a chart event. */
function fakeChart(symbol: string, inputs: Record<string, Record<string, number>>) {
    const handlers = new Map<string, Handler[]>();
    const chart = {
        market: { symbol, timeframe: '60' },
        data: { resolve: () => undefined },
        indicators: () => Object.entries(inputs).map(([id, values]) => ({ id, inputValues: () => values })),
        on: (event: string, h: Handler) => {
            handlers.set(event, [...(handlers.get(event) ?? []), h]);
            return () => {};
        },
    };
    const emit = (event: string, id: string) => handlers.get(event)?.forEach((h) => h({ id }));
    return { chart, emit };
}

function fakeRunner(): AlgoRunner & { states: LiveState[] } {
    const states: LiveState[] = [];
    return {
        states,
        connected: true,
        list: () => states,
        start: vi.fn((strategy) => {
            states.splice(0, states.length, ...states.filter((s) => s.strategy.id !== strategy.id), { strategy, sent: null, error: null });
        }),
        update: vi.fn(),
        stop: vi.fn((id: string) => states.splice(0, states.length, ...states.filter((s) => s.strategy.id !== id))),
        freeMagic: () => 770_001,
        on: () => () => {},
    };
}

const strategy = { id: 's1', name: 'MA cross', source: 'strategy("x"); target([]);' };

describe('live strategies on charts', () => {
    it('starts with the chart market and inputs, follows input and code edits, and stops on removal', () => {
        const runner = fakeRunner();
        setLiveRunner(runner);
        const { chart, emit } = fakeChart('EURUSD', { 'script:s1': { fast: 9 } });
        const toast = vi.fn();
        const workspace = { cells: () => [{ chart }], on: () => () => {}, cell: () => undefined };
        registerLiveStrategies(workspace as never, toast);

        startLive(chart as never, strategy);
        expect(runner.start).toHaveBeenCalledWith({ ...strategy, symbol: 'EURUSD', timeframe: '60', magic: 770_001, inputs: { fast: 9 } });
        expect(liveOn(chart as never, 's1')).toBeDefined();

        emit('indicator:inputs', 'script:s1');
        expect(runner.update).toHaveBeenCalledWith('s1', { inputs: { fast: 9 } });
        updateLive(chart as never, { ...strategy, source: 'strategy("y"); target([]);' });
        expect(runner.update).toHaveBeenLastCalledWith('s1', { source: 'strategy("y"); target([]);', name: 'MA cross' });

        emit('indicator:removed', 'other');
        expect(runner.stop).not.toHaveBeenCalled();
        emit('indicator:removed', 'script:s1');
        expect(runner.stop).toHaveBeenCalledWith('s1');
        expect(toast).toHaveBeenCalledOnce();
        setLiveRunner(undefined);
    });

    it('leaves a run on another market alone', () => {
        const runner = fakeRunner();
        setLiveRunner(runner);
        const eur = fakeChart('EURUSD', { 'script:s1': {} });
        const gold = fakeChart('XAUUSD', { 'script:s1': {} });
        registerLiveStrategies({ cells: () => [{ chart: eur.chart }, { chart: gold.chart }], on: () => () => {}, cell: () => undefined } as never, vi.fn());
        startLive(eur.chart as never, strategy);
        gold.emit('indicator:inputs', 'script:s1');
        gold.emit('indicator:removed', 'script:s1');
        expect(runner.update).not.toHaveBeenCalled();
        expect(runner.stop).not.toHaveBeenCalled();
        setLiveRunner(undefined);
    });
});
