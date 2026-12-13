import type { AddInit } from '../../src/core/drawings/DrawingController';
import type { DrawingTypeKey } from '../../src/core/drawings/Drawing';
import type { InputValue } from '../../src/core/model/inputs';
import { nativeIndicatorDescriptors } from '../../src/core/native-indicators';
import { SCRIPT_LANGUAGE } from '../indicators/script/engine';
import { TRADE_PANEL_ID } from '../trading/trade-panel';
import { resolveTarget, TARGET_PROPS } from './target';
import type { AgentTool, ToolEnv } from './types';

/** Panels agents may not open: nothing an agent does reaches the order ticket. */
export const TRADE_PANEL_IDS: readonly string[] = [TRADE_PANEL_ID];

const SCRIPT_PREFIX = 'script:';
const str = (v: unknown, name: string): string => {
    if (typeof v !== 'string' || v === '') throw new Error(`${name} is required`);
    return v;
};
const record = (v: unknown): Record<string, InputValue> | undefined => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, InputValue>) : undefined);

const handleOf = (chart: ReturnType<typeof resolveTarget>['chart'], id: string) => {
    const h = chart.indicators().find((i) => i.id === id);
    if (!h) throw new Error(`no indicator ${id}`);
    return h;
};

type Handle = ReturnType<typeof handleOf>;
const NUMERIC = new Set(['int', 'float', 'price', 'time']);

/** Throws on the first key the indicator does not declare, or whose value has the wrong type. */
function checkInputs(handle: Handle, inputs: Record<string, InputValue>): void {
    for (const [key, value] of Object.entries(inputs)) {
        const schema = handle.inputs.find((i) => i.key === key);
        if (!schema) throw new Error(`unknown input ${key}`);
        const want = NUMERIC.has(schema.type) ? 'number' : schema.type === 'bool' ? 'boolean' : 'string';
        const ok = typeof value === want && (schema.type !== 'int' || Number.isInteger(value)) && (!schema.options?.length || schema.options.includes(value as string));
        if (!ok) throw new Error(`input ${key} must be ${schema.options?.length ? `one of ${schema.options.join(', ')}` : schema.type === 'int' ? 'an integer' : `a ${want}`}`);
    }
}

const inputsProp = { type: 'object', description: 'Input values by key.' } as const;
const ACTIVE_NOTE = ' Makes the target cell the active one first.';

export const uiTools: AgentTool[] = [
    {
        name: 'set_symbol',
        description: 'Change a chart\'s symbol, as the symbol picker does (the layout saves it).',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, symbol: { type: 'string' } }, required: ['symbol'] },
        async run(params, env) {
            const { tab, cell, workspace } = resolveTarget(env, params);
            const c = workspace.cell(cell)!;
            c.setSymbol(str(params.symbol, 'symbol'));
            return { tab, cell, symbol: c.symbol, timeframe: c.timeframe };
        },
    },
    {
        name: 'set_timeframe',
        description: 'Change a chart\'s timeframe, as the timeframe menu does (for example "15", "60", "1D").',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, timeframe: { type: 'string' } }, required: ['timeframe'] },
        async run(params, env) {
            const { tab, cell, workspace } = resolveTarget(env, params);
            const c = workspace.cell(cell)!;
            c.setTimeframe(str(params.timeframe, 'timeframe'));
            return { tab, cell, symbol: c.symbol, timeframe: c.timeframe };
        },
    },
    {
        name: 'set_layout',
        description: 'Set the tab\'s chart layout by id, such as "1", "2x1" or "2x2".',
        mutates: true,
        inputSchema: { type: 'object', properties: { tab: TARGET_PROPS.tab!, layout: { type: 'string' } }, required: ['layout'] },
        async run(params, env) {
            const { tab, workspace } = resolveTarget(env, { tab: params.tab });
            workspace.setLayout(str(params.layout, 'layout'));
            return { tab, layout: workspace.layout };
        },
    },
    {
        name: 'set_active_cell',
        description: 'Make a chart the tab\'s active one.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS } },
        async run(params, env) {
            const { tab, cell, workspace } = resolveTarget(env, params);
            workspace.setActiveCell(cell);
            return { tab, cell };
        },
    },
    {
        name: 'maximize_cell',
        description: 'Maximize a chart within its tab. With restore: true, restore the layout instead.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, restore: { type: 'boolean' } } },
        async run(params, env) {
            const { tab, cell, workspace } = resolveTarget(env, params);
            workspace.maximizeCell(params.restore === true ? null : cell);
            return { tab, cell, maximized: workspace.maximizedCell };
        },
    },
    {
        name: 'set_active_tab',
        description: 'Bring a tab to the front.',
        mutates: true,
        inputSchema: { type: 'object', properties: { id: { type: 'string', description: 'Tab id from get_state.' } }, required: ['id'] },
        async run(params, env) {
            const id = str(params.id, 'id');
            if (!env.selectTab(id)) throw new Error(`no tab ${id}`);
            return { tab: id };
        },
    },
    {
        name: 'list_indicator_types',
        description: 'List the built-in indicator types and the saved scripts that add_indicator takes.',
        inputSchema: { type: 'object', properties: {} },
        async run(_params, env) {
            return {
                builtin: nativeIndicatorDescriptors().map((d) => ({ type: d.type, name: d.title, multiInstance: d.multiInstance === true })),
                scripts: env.scripts.list().map((s) => ({ type: `${SCRIPT_PREFIX}${s.id}`, name: s.name })),
            };
        },
    },
    {
        name: 'add_indicator',
        description: `Add an indicator by type from list_indicator_types, with optional inputs. Goes through the app, so the user can undo it.${ACTIVE_NOTE} Returns the new indicator's id and input schema.`,
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, type: { type: 'string' }, inputs: inputsProp }, required: ['type'] },
        async run(params, env: ToolEnv) {
            const type = str(params.type, 'type');
            const { tab, cell, workspace, chart } = resolveTarget(env, params);
            const script = type.startsWith(SCRIPT_PREFIX) ? env.scripts.list().find((s) => s.id === type.slice(SCRIPT_PREFIX.length)) : undefined;
            const known = script || nativeIndicatorDescriptors().some((d) => d.type === type);
            if (!known) throw new Error(`unknown indicator type ${type}`);
            const before = new Set(chart.indicators().map((i) => i.id));
            workspace.setActiveCell(cell);
            const ctx = workspace.context();
            if (script) ctx.addIndicator({ id: type, name: script.name, script: script.source, language: SCRIPT_LANGUAGE });
            else ctx.addNativeIndicator(type);
            // Only an indicator that was not there before is ours to configure or remove.
            const handle = chart.indicators().find((i) => !before.has(i.id));
            if (!handle) throw new Error(before.has(type) ? `${type} is already on the chart; use update_indicator` : `the chart did not take ${type}`);
            const inputs = record(params.inputs);
            if (inputs) {
                try {
                    checkInputs(handle, inputs);
                    handle.setInputs(inputs);
                } catch (e) {
                    handle.remove(); // a failed call leaves the chart as it was
                    throw e;
                }
            }
            return { tab, cell, id: handle.id, name: handle.title, inputs: handle.inputs };
        },
    },
    {
        name: 'update_indicator',
        description: 'Change an indicator\'s input values.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, id: { type: 'string' }, inputs: inputsProp }, required: ['id', 'inputs'] },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            const handle = handleOf(chart, str(params.id, 'id'));
            const inputs = record(params.inputs) ?? {};
            checkInputs(handle, inputs);
            handle.setInputs(inputs);
            return { tab, cell, id: handle.id, inputs: handle.inputValues() };
        },
    },
    {
        name: 'remove_indicator',
        description: 'Remove an indicator from a chart.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, id: { type: 'string' } }, required: ['id'] },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            const handle = handleOf(chart, str(params.id, 'id'));
            handle.remove();
            return { tab, cell, removed: handle.id };
        },
    },
    {
        name: 'add_drawing',
        description: 'Add a drawing. points are {time (epoch ms), price} anchors; style is a partial drawing style (for example color, width). Returns the drawing id.',
        mutates: true,
        inputSchema: {
            type: 'object',
            properties: { ...TARGET_PROPS, type: { type: 'string', description: 'Drawing type, such as trendline, hline, vline, rect.' }, points: { type: 'array' }, style: { type: 'object' } },
            required: ['type', 'points'],
        },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            if (!Array.isArray(params.points)) throw new Error('points is required');
            const init: AddInit = { anchors: params.points as AddInit['anchors'] };
            if (record(params.style)) init.style = params.style as AddInit['style'];
            const d = chart.drawings.add(str(params.type, 'type') as DrawingTypeKey, init);
            if (!d) throw new Error('the chart did not take the drawing');
            return { tab, cell, id: d.id };
        },
    },
    {
        name: 'remove_drawing',
        description: 'Remove a drawing by id.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, id: { type: 'string' } }, required: ['id'] },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            const id = str(params.id, 'id');
            if (!chart.drawings.all().some((d) => d.id === id)) throw new Error(`no drawing ${id}`);
            chart.drawings.remove(id);
            return { tab, cell, removed: id };
        },
    },
    {
        name: 'list_drawings',
        description: 'List a chart\'s drawings (id, type, anchors, style).',
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS } },
        async run(params, env) {
            const { tab, cell, chart } = resolveTarget(env, params);
            return { tab, cell, drawings: chart.drawings.all() };
        },
    },
    {
        name: 'toggle_panel',
        description: 'Open or close a side panel by id (get_state lists the open one). The Trade panel is refused.',
        mutates: true,
        inputSchema: { type: 'object', properties: { tab: TARGET_PROPS.tab!, id: { type: 'string' }, open: { type: 'boolean', description: 'Omit to flip it.' } }, required: ['id'] },
        async run(params, env) {
            const id = str(params.id, 'id');
            if (TRADE_PANEL_IDS.includes(id)) throw new Error('the Trade panel is not available to agents');
            const { tab, workspace } = resolveTarget(env, { tab: params.tab });
            workspace.context().togglePanel(id, typeof params.open === 'boolean' ? params.open : undefined);
            return { tab, panel: id };
        },
    },
];
