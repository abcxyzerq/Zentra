import { SHADE_ATTR } from '../shell/theme';
import { resolveTarget, TARGET_PROPS } from './target';
import type { AgentTool } from './types';

const DEFAULT_BARS = 500;
const MAX_BARS = 20_000;

const label = (m: { symbol?: string; timeframe?: string }): string => `${m.symbol ?? ''} · ${m.timeframe ?? ''}`;

export const readTools: AgentTool[] = [
    {
        name: 'get_state',
        description: 'List the tabs, their layouts and charts (symbol, timeframe, indicators, drawing count), the theme, the MT5 connection and the window state.',
        inputSchema: { type: 'object', properties: {} },
        async run(_params, env) {
            const front = env.front()?.id;
            return {
                tabs: env.tabs().map(({ id, workspace }) => ({
                    id,
                    front: id === front,
                    name: label(workspace.chart.market),
                    layout: workspace.layout,
                    cells: workspace.cells().map((c) => ({
                        id: c.id,
                        symbol: c.chart.market.symbol,
                        timeframe: c.chart.market.timeframe,
                        indicators: c.chart.indicators().map((i) => ({ id: i.id, name: i.title, inputs: i.inputValues() })),
                        drawings: c.chart.drawings.all().length,
                    })),
                    active: workspace.active.id,
                    maximized: workspace.maximizedCell,
                    // The dock opens one panel at a time.
                    panels: [workspace.getState().panels?.open ?? []].flat(),
                })),
                theme: document.documentElement.getAttribute(SHADE_ATTR) ?? 'dark',
                mt5: env.mt5Status?.() ?? null,
                window: { visible: document.visibilityState === 'visible', focused: document.hasFocus() },
            };
        },
    },
    {
        name: 'inspect_chart',
        description: 'Describe what a chart currently draws: panes, series and overlays.',
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS } },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            return { tab, cell, scene: chart.inspect() };
        },
    },
    {
        name: 'screenshot',
        description: 'Capture a chart as a PNG, or with whole: true the visible layout of the tab.',
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, whole: { type: 'boolean', description: 'Capture the whole layout instead of one chart.' } } },
        async run(params, env) {
            const { tab, cell, workspace, chart } = resolveTarget(env, params);
            const url = params.whole === true ? workspace.screenshot() : chart.renderer.screenshot();
            if (!url) throw new Error('nothing to capture');
            return {
                content: [
                    { type: 'text', text: JSON.stringify({ tab, cell }) },
                    { type: 'image', data: url.replace(/^data:[^,]*,/, ''), mimeType: 'image/png' },
                ],
            };
        },
    },
    {
        name: 'get_bars',
        description: `Read price bars from a data provider, for the chart's symbol and timeframe unless symbol or timeframe is given (the chart does not change). limit defaults to ${DEFAULT_BARS}, at most ${MAX_BARS}.`,
        inputSchema: {
            type: 'object',
            properties: {
                ...TARGET_PROPS,
                symbol: { type: 'string', description: "Symbol to read. Defaults to the chart's." },
                timeframe: { type: 'string', description: "Timeframe to read, such as 15, 60 or 1D. Defaults to the chart's." },
                from: { type: 'number', description: 'Start time, as the provider takes it.' },
                to: { type: 'number', description: 'End time, as the provider takes it.' },
                limit: { type: 'integer', description: `Bar count, default ${DEFAULT_BARS}, max ${MAX_BARS}.` },
            },
        },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            const symbol = typeof params.symbol === 'string' && params.symbol ? params.symbol : (chart.market.symbol ?? '');
            const timeframe = typeof params.timeframe === 'string' && params.timeframe ? params.timeframe : (chart.market.timeframe ?? '60');
            const resolved = chart.data.resolve(symbol);
            const provider = resolved && chart.data.providerInstance(resolved.provider);
            if (!resolved || !provider) throw new Error(`No data provider serves ${symbol}.`);
            const limit = Math.min(MAX_BARS, Math.max(1, typeof params.limit === 'number' ? params.limit : DEFAULT_BARS));
            const bars = await provider.getBars(resolved.ticker, timeframe, {
                limit,
                ...(typeof params.from === 'number' ? { from: params.from } : {}),
                ...(typeof params.to === 'number' ? { to: params.to } : {}),
            });
            return { tab, cell, symbol, timeframe, bars };
        },
    },
    {
        name: 'get_logs',
        description: 'Read the app\'s recent console errors and warnings.',
        inputSchema: {
            type: 'object',
            properties: {
                since: { type: 'number', description: 'Only entries at or after this epoch ms.' },
                level: { type: 'string', enum: ['error', 'warn'], description: 'Only this level.' },
            },
        },
        async run(params, env) {
            return {
                entries: env.log.entries({
                    ...(typeof params.since === 'number' ? { since: params.since } : {}),
                    ...(params.level === 'error' || params.level === 'warn' ? { level: params.level } : {}),
                }),
            };
        },
    },
];
