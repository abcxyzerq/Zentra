import type { Vela } from '../../src/Vela';
import type { VelaWorkspace } from '../../src/workspace';
import type { AlgoRunner, LiveState } from '../algo/runner';
import { el } from '../lib/dom';
import { modal } from '../lib/modal';
import { chartSymbol } from '../trading/trade-feed';
import { scriptIndicatorId } from './script-store';

// A strategy on a chart of the main window trades live: adding it asks first and starts it, its
// inputs and code reach the live run at once, and removing it stops the run. Pop-outs have no
// runner, so their strategies only draw (one runner, or every wish would be sent twice).

let runner: AlgoRunner | undefined;

export function setLiveRunner(next: AlgoRunner | undefined): void {
    runner = next;
}

const SCRIPT_PREFIX = scriptIndicatorId('');
const timeframeOf = (chart: Vela): string => chart.market.timeframe ?? '60';

/** The live run of `strategyId` that `chart` shows: the same strategy on the chart's symbol and timeframe. */
export function liveOn(chart: Vela, strategyId: string): LiveState | undefined {
    const symbol = chartSymbol(chart);
    const timeframe = timeframeOf(chart);
    return runner?.list().find((l) => l.strategy.id === strategyId && l.strategy.symbol === symbol && l.strategy.timeframe === timeframe);
}

/** Whether adding a strategy to a chart starts live trading here. */
export const tradesLive = (): boolean => runner !== undefined;

/** Ask before a strategy starts trading real money on `chart`. Resolves true on Start. */
export function confirmLive(host: HTMLElement, strategy: { id: string; name: string }, chart: Vela): Promise<boolean> {
    const { name } = strategy;
    // One run per strategy: starting it here ends the run it has on another market.
    const running = liveOn(chart, strategy.id) ? undefined : runner?.list().find((l) => l.strategy.id === strategy.id);
    const lines = [
        `“${name}” will trade live on ${chartSymbol(chart)} ${timeframeOf(chart)} through ZentraAlgo, with real orders on the account in MetaTrader 5.`,
        'Change its inputs on the chart at any time: the live run follows them at once. Remove it from the chart to stop it; its open position stays open.',
        ...(running ? [`It now trades on ${running.strategy.symbol} ${running.strategy.timeframe}: that run stops.`] : []),
        ...(runner?.connected ? [] : ['ZentraAlgo is not connected in MetaTrader 5 yet: trading starts once it connects.']),
    ];
    return new Promise((resolve) => {
        let ok = false;
        modal(
            host,
            'Trade this strategy live?',
            lines.map((text) => el('div', { textContent: text })),
            {
                text: 'Start live',
                destructive: true,
                run: () => {
                    ok = true;
                },
                onClose: () => resolve(ok),
            },
        );
    });
}

/** Start `strategyId` live on `chart` with the inputs it has there, under its own magic number. */
export function startLive(chart: Vela, strategy: { id: string; name: string; source: string }): void {
    if (!runner) return;
    const handle = chart.indicators().find((h) => h.id === scriptIndicatorId(strategy.id));
    const magic = runner.list().find((l) => l.strategy.id === strategy.id)?.strategy.magic ?? runner.freeMagic();
    runner.start({ ...strategy, symbol: chartSymbol(chart), timeframe: timeframeOf(chart), magic, inputs: handle?.inputValues() ?? {} });
}

/** Send new code to the live run `chart` shows, if there is one. */
export function updateLive(chart: Vela, strategy: { id: string; name: string; source: string }): void {
    if (liveOn(chart, strategy.id)) runner?.update(strategy.id, { source: strategy.source, name: strategy.name });
}

/** Follow every chart of `workspace`: input edits reach the live run, and removing the strategy stops it. */
export function registerLiveStrategies(workspace: VelaWorkspace, toast: VelaWorkspace['toast']): void {
    if (!runner) return;
    const bound = new WeakSet<Vela>();
    const bind = (chart: Vela): void => {
        if (bound.has(chart)) return;
        bound.add(chart);
        chart.on('indicator:inputs', ({ id }) => {
            if (!id.startsWith(SCRIPT_PREFIX)) return;
            const strategyId = id.slice(SCRIPT_PREFIX.length);
            const handle = chart.indicators().find((h) => h.id === id);
            if (handle && liveOn(chart, strategyId)) runner?.update(strategyId, { inputs: handle.inputValues() });
        });
        chart.on('indicator:removed', ({ id }) => {
            if (!id.startsWith(SCRIPT_PREFIX)) return;
            const state = liveOn(chart, id.slice(SCRIPT_PREFIX.length));
            if (!state) return;
            runner?.stop(state.strategy.id);
            toast(`${state.strategy.name} stopped trading live on ${state.strategy.symbol}. Its open position stays open.`, 'info', 8000);
        });
    };
    for (const cell of workspace.cells()) bind(cell.chart);
    workspace.on('cell:created', ({ id }) => {
        const cell = workspace.cell(id);
        if (cell) bind(cell.chart);
    });
}
