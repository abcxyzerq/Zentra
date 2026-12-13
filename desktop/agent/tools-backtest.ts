import { timeframeToMs } from '../../src/data/timeframe';
import type { InputValue } from '../../src/plugin';
import { backtestStrategy, type BarCache } from '../algo/run-backtest';
import { strategyPropSchema } from '../algo/properties';
import { createScriptRunner } from '../indicators/script/engine';
import { scriptIndicatorId } from '../shell/script-store';
import { resolveTarget, TARGET_PROPS } from './target';
import type { AgentTool } from './types';

const MAX_TRADES = 1000;
/** The span used when the chart does not say how many bars it holds. */
const DEFAULT_SPAN_BARS = 500;
const PROPERTY_KEYS = strategyPropSchema(0.1).map((p) => p.key);
const record = (v: unknown, name: string): Record<string, InputValue> => {
    if (v === undefined) return {};
    if (typeof v !== 'object' || v === null || Array.isArray(v)) throw new Error(`${name} must be an object`);
    return v as Record<string, InputValue>;
};

export function createBacktestTools(runner: ReturnType<typeof createScriptRunner>): AgentTool[] {
    const cache: { current: BarCache | null } = { current: null };
    return [
        {
            name: 'backtest',
            description:
                'Backtest a strategy over real bars. Give a saved script id, or source to run unsaved code. Uses the target chart\'s symbol and timeframe unless given, and its loaded span as the range unless from/to (epoch ms) are given. inputs override the script\'s inputs; properties override the strategy properties (' +
                `${PROPERTY_KEYS.join(', ')}); both default to the values on the chart, else the script's defaults. Returns the statistics, drawdown and the assumptions used. trades: true adds the trade list, at most ${MAX_TRADES}. Runs headless and changes nothing on the chart.`,
            inputSchema: {
                type: 'object',
                properties: {
                    ...TARGET_PROPS,
                    id: { type: 'string', description: 'Saved script id from list_scripts.' },
                    source: { type: 'string', description: 'Unsaved strategy source. Give id or source, not both.' },
                    symbol: { type: 'string' },
                    timeframe: { type: 'string' },
                    from: { type: 'number', description: 'Range start, epoch ms.' },
                    to: { type: 'number', description: 'Range end, epoch ms.' },
                    inputs: { type: 'object', description: 'Script input values by key.' },
                    properties: { type: 'object', description: 'Strategy property values by key.' },
                    trades: { type: 'boolean', description: `Include the trade list (at most ${MAX_TRADES}).` },
                },
            },
            async run(params, env) {
                const hasId = params.id !== undefined;
                const hasSource = params.source !== undefined;
                if (hasId === hasSource) throw new Error('give exactly one of id and source');
                const saved = hasId ? env.scripts.get(String(params.id)) : undefined;
                if (hasId && !saved) throw new Error(`no script ${String(params.id)}`);
                const source = saved ? saved.source : String(params.source);
                const { tab, cell, chart } = resolveTarget(env, params);
                const symbol = typeof params.symbol === 'string' && params.symbol ? params.symbol : (chart.market.symbol ?? '');
                const timeframe = typeof params.timeframe === 'string' && params.timeframe ? params.timeframe : (chart.market.timeframe ?? '60');
                const to = typeof params.to === 'number' ? params.to : Date.now();
                const from = typeof params.from === 'number' ? params.from : to - (chart.market.bars ?? DEFAULT_SPAN_BARS) * (timeframeToMs(timeframe) || 60_000);
                const handle = saved ? chart.indicators().find((h) => h.id === scriptIndicatorId(saved.id)) : undefined;
                const properties = record(params.properties, 'properties');
                const bad = Object.keys(properties).filter((k) => !PROPERTY_KEYS.includes(k));
                if (bad.length) throw new Error(`unknown properties ${bad.join(', ')}; known: ${PROPERTY_KEYS.join(', ')}`);
                const { result, props, report, bars, first } = await backtestStrategy({
                    source,
                    data: chart.data,
                    symbol,
                    timeframe,
                    from,
                    to,
                    inputs: { ...(handle?.inputValues() ?? {}), ...record(params.inputs, 'inputs') },
                    propValues: { ...(handle?.propValues() ?? {}), ...properties },
                    runner,
                    ...(env.specOf ? { specOf: env.specOf } : {}),
                    cache,
                    ...(saved?.name ? { name: saved.name } : {}),
                });
                const list = params.trades === true ? result.trades.slice(0, MAX_TRADES) : undefined;
                return {
                    tab,
                    cell,
                    symbol,
                    timeframe,
                    range: { from: first, to },
                    bars,
                    props,
                    stats: report.stats,
                    netPct: report.netPct,
                    grossProfit: report.grossProfit,
                    grossLoss: report.grossLoss,
                    maxDrawdown: report.maxDrawdown,
                    maxDrawdownPct: report.maxDrawdownPct,
                    costs: result.costs,
                    refused: result.refused.slice(0, 20),
                    ...(list ? { trades: list, tradesTruncated: result.trades.length > list.length } : {}),
                };
            },
        },
    ];
}

export const backtestTools: AgentTool[] = createBacktestTools(createScriptRunner());
