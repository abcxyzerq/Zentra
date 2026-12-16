import { timeframeToMs } from '../../src/data/timeframe';
import type { InputSchema, InputValue } from '../../src/plugin';
import type { BacktestRunner } from '../algo/backtest-runner';
import { backtestStrategy, loadStrategyBars, type BarCache } from '../algo/run-backtest';
import { strategyPropSchema } from '../algo/properties';
import { axisLength, rankRuns, rankedFigures, TOP_K_PER_METRIC, type RankBy, type SweepAxis } from '../algo/sweep';
import { createScriptRunner, fallbackSpec } from '../indicators/script/engine';
import { scriptIndicatorId } from '../shell/script-store';
import { resolveTarget, TARGET_PROPS } from './target';
import type { AgentTool, ToolEnv } from './types';

const MAX_TRADES = 1000;
/** Runs a sweep returns by default; at most {@link TOP_K_PER_METRIC}. */
const DEFAULT_TOP = 10;
/** Report curve points for the sweep's best run; the tool returns no curve, so keep it small. */
const SWEEP_CURVE_POINTS = 200;
const RANK_BY: readonly RankBy[] = ['net', 'profitFactor', 'winRate', 'drawdown'];
/** The span used when the chart does not say how many bars it holds. */
const DEFAULT_SPAN_BARS = 500;
const PROPERTY_KEYS = strategyPropSchema(0.1).map((p) => p.key);
const record = (v: unknown, name: string): Record<string, InputValue> => {
    if (v === undefined) return {};
    if (typeof v !== 'object' || v === null || Array.isArray(v)) throw new Error(`${name} must be an object`);
    return v as Record<string, InputValue>;
};

const STRATEGY_PROPS = {
    ...TARGET_PROPS,
    id: { type: 'string', description: 'Saved script id from list_scripts.' },
    source: { type: 'string', description: 'Unsaved strategy source. Give id or source, not both.' },
    symbol: { type: 'string' },
    timeframe: { type: 'string' },
    from: { type: 'number', description: 'Range start, epoch ms.' },
    to: { type: 'number', description: 'Range end, epoch ms.' },
    inputs: { type: 'object', description: 'Script input values by key.' },
    properties: { type: 'object', description: 'Strategy property values by key.' },
} as const;

/** The strategy, market, range and values one backtest call names, with the chart's as defaults. */
function prepare(params: Record<string, unknown>, env: ToolEnv) {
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
    const inputs = { ...(handle?.inputValues() ?? {}), ...record(params.inputs, 'inputs') };
    const propValues = { ...(handle?.propValues() ?? {}), ...properties };
    return { tab, cell, chart, saved, source, symbol, timeframe, from, to, inputs, propValues };
}

/** Turn the agent's axis list into sweep axes, checked against the script's inputs. */
function parseAxes(raw: unknown, schema: readonly InputSchema[]): SweepAxis[] {
    if (!Array.isArray(raw) || !raw.length) throw new Error('axes must be a non-empty array');
    return raw.map((a: unknown, i): SweepAxis => {
        if (typeof a !== 'object' || a === null) throw new Error(`axes[${i}] must be an object`);
        const { key, from, to, step, values } = a as Record<string, unknown>;
        const input = schema.find((s) => s.key === key);
        if (!input) throw new Error(`axes[${i}]: no input ${String(key)}; inputs: ${schema.map((s) => s.key).join(', ')}`);
        if (Array.isArray(values)) {
            if (!values.length) throw new Error(`axes[${i}]: values is empty`);
            return { kind: 'choices', key: input.key, values: values as InputValue[] };
        }
        if (input.type !== 'int' && input.type !== 'float') throw new Error(`axes[${i}]: ${input.key} is not a number; give values instead`);
        if (typeof from !== 'number' || typeof to !== 'number' || typeof step !== 'number' || ![from, to, step].every(Number.isFinite) || !(step > 0)) {
            throw new Error(`axes[${i}]: give numbers from, to and a step above 0`);
        }
        return { kind: 'range', key: input.key, from, to, step, type: input.type };
    });
}

/**
 * `sweeper` runs sweeps on the Backtest panel's worker pool code (a pool of its own), so an agent's
 * sweep uses several threads under the same duty cycle and efficiency mode as one started in the panel.
 */
export function createBacktestTools(runner: ReturnType<typeof createScriptRunner>, sweeper?: Pick<BacktestRunner, 'schema' | 'sweep'>): AgentTool[] {
    const cache: { current: BarCache | null } = { current: null };
    const tools: AgentTool[] = [
        {
            name: 'backtest',
            description:
                'Backtest a strategy over real bars. Give a saved script id, or source to run unsaved code. Uses the target chart\'s symbol and timeframe unless given, and its loaded span as the range unless from/to (epoch ms) are given. inputs override the script\'s inputs; properties override the strategy properties (' +
                `${PROPERTY_KEYS.join(', ')}); both default to the values on the chart, else the script's defaults. Returns the statistics, drawdown and the assumptions used. trades: true adds the trade list, at most ${MAX_TRADES}. Runs headless and changes nothing on the chart.`,
            inputSchema: {
                type: 'object',
                properties: {
                    ...STRATEGY_PROPS,
                    trades: { type: 'boolean', description: `Include the trade list (at most ${MAX_TRADES}).` },
                },
            },
            async run(params, env) {
                const { tab, cell, chart, saved, source, symbol, timeframe, from, to, inputs, propValues } = prepare(params, env);
                const { result, props, report, bars, first } = await backtestStrategy({
                    source,
                    data: chart.data,
                    symbol,
                    timeframe,
                    from,
                    to,
                    inputs,
                    propValues,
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
    if (!sweeper) return tools;
    tools.push({
        name: 'backtest_sweep',
        description:
            'Backtest a strategy over every combination of the given input values, on several worker threads, and rank the runs. Strategy, market, range, inputs and properties work as in backtest; inputs set the values the axes do not vary. ' +
            'axes: [{ key, from, to, step }] for a number input, or [{ key, values: [...] }] for any input. rankBy: net (default), profitFactor, winRate or drawdown. ' +
            `split (epoch ms) holds the trades after it back as out-of-sample: runs rank by the trades before it and each run reports both. Returns the number of combinations tested, the top runs (top, default ${DEFAULT_TOP}, at most ${TOP_K_PER_METRIC}) and the best run's full statistics. Runs headless and changes nothing on the chart.`,
        inputSchema: {
            type: 'object',
            properties: {
                ...STRATEGY_PROPS,
                axes: { type: 'array', description: 'The inputs to vary: { key, from, to, step } or { key, values }.' },
                rankBy: { type: 'string', enum: RANK_BY },
                top: { type: 'integer', description: `Runs to return, 1 to ${TOP_K_PER_METRIC}.` },
                split: { type: 'number', description: 'Out-of-sample split time, epoch ms, inside the range.' },
            },
            required: ['axes'],
        },
        async run(params, env) {
            const { tab, cell, chart, saved, source, symbol: asked, timeframe, from, to, inputs, propValues } = prepare(params, env);
            const top = typeof params.top === 'number' ? Math.round(params.top) : DEFAULT_TOP;
            if (!(top >= 1 && top <= TOP_K_PER_METRIC)) throw new Error(`top must be 1 to ${TOP_K_PER_METRIC}`);
            const split = typeof params.split === 'number' ? params.split : undefined;
            if (split !== undefined && !(split > from && split < to)) throw new Error('split must fall inside the range');
            const rankBy = (params.rankBy as RankBy | undefined) ?? 'net';
            const schema = await sweeper.schema(source);
            const axes = parseAxes(params.axes, schema);
            const base = { ...Object.fromEntries(schema.map((i) => [i.key, i.defval])), ...inputs };
            const { loaded, traded, comparisons, symbol: served } = await loadStrategyBars({ source, data: chart.data, symbol: asked, timeframe, from, to, inputs: base, cache }, async () => schema);
            const symbol = served;
            const spec = (await env.specOf?.(symbol).catch(() => undefined)) ?? fallbackSpec(symbol, loaded);
            let workers = 1;
            const res = await sweeper.sweep(
                {
                    source,
                    name: saved?.name ?? 'Strategy',
                    // Workers keep the bars they were sent under this key: other bars need another key.
                    barsKey: `agent|${symbol}|${timeframe}|${loaded[0]!.time}|${loaded[loaded.length - 1]!.time}|${loaded.length}|${comparisons ? Object.keys(comparisons).join(',') : ''}`,
                    bars: loaded,
                    ...(comparisons ? { comparisons } : {}),
                    base,
                    axes,
                    topK: TOP_K_PER_METRIC,
                    spec,
                    propValues,
                    start: from,
                    symbol,
                    rankBy,
                    curvePoints: SWEEP_CURVE_POINTS,
                    ...(split === undefined ? {} : { split }),
                },
                (_done, _total, w) => {
                    workers = Math.max(workers, w);
                },
            );
            const ranked = rankRuns(res.runs, (r) => rankedFigures(r.figures), rankBy).slice(0, top);
            const best = res.detail;
            return {
                tab,
                cell,
                symbol,
                timeframe,
                range: { from: Math.max(from, loaded[0]!.time), to },
                bars: traded,
                combinations: axes.reduce((n, a) => n * axisLength(a), 1),
                tested: res.totalTested,
                workers,
                rankBy,
                props: res.props,
                runs: ranked.map((r) => ({ inputs: r.inputs, ...r.figures })),
                ...(best
                    ? {
                          best: {
                              inputs: res.runs.find((r) => r.index === best.index)?.inputs,
                              stats: best.report.stats,
                              netPct: best.report.netPct,
                              maxDrawdown: best.report.maxDrawdown,
                              maxDrawdownPct: best.report.maxDrawdownPct,
                              costs: best.costs,
                          },
                      }
                    : {}),
            };
        },
    });
    return tools;
}
