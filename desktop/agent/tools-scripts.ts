import { compileScript, ScriptError } from '../indicators/script/runtime';
import { deletePreset, listPresets, savePreset, type PresetScore } from '../shell/backtest-presets';
import { runOnChart } from '../shell/script-library';
import { isStrategy, scriptIndicatorId, type SavedScript } from '../shell/script-store';
import { resolveTarget, TARGET_PROPS } from './target';
import type { Values } from '../shell/strategy-values';
import type { AgentTool, ToolEnv } from './types';

const kindOf = (source: string) => (isStrategy(source) ? 'strategy' : 'indicator');
const str = (v: unknown, name: string): string => {
    if (typeof v !== 'string' || v === '') throw new Error(`${name} is required`);
    return v;
};
const scriptOf = (env: ToolEnv, id: unknown): SavedScript => {
    const s = env.scripts.get(str(id, 'id'));
    if (!s) throw new Error(`no script ${String(id)}`);
    return s;
};
const idProp = { id: { type: 'string', description: 'Script id from list_scripts.' } } as const;

/** Whether the agent calling with `session` may update or delete `s` in place. */
export function canEdit(s: SavedScript, session: string | undefined): boolean {
    return s.author === 'agent' && (s.owner === undefined || s.owner === session);
}

export const scriptTools: AgentTool[] = [
    {
        name: 'list_scripts',
        description:
            'List the saved scripts: id, name, kind (indicator or strategy), author (user or agent), mine (true when this connection may update or delete it) and when each was last saved.',
        inputSchema: { type: 'object', properties: {} },
        async run(_params, env, session) {
            return env.scripts
                .list()
                .map((s) => ({ id: s.id, name: s.name, kind: kindOf(s.source), author: s.author ?? 'user', mine: canEdit(s, session), updatedAt: s.updatedAt }));
        },
    },
    {
        name: 'read_script',
        description: 'Read a saved script\'s name, kind and source.',
        inputSchema: { type: 'object', properties: idProp, required: ['id'] },
        async run(params, env) {
            const s = scriptOf(env, params.id);
            return { id: s.id, name: s.name, kind: kindOf(s.source), author: s.author ?? 'user', source: s.source };
        },
    },
    {
        name: 'save_script',
        description:
            'Save a script. Without id, creates a new one. With the id of a script this connection may edit (mine in list_scripts), updates it. With the id of any other script (the user\'s, another agent\'s, or one the user has an unsaved draft of), saves a copy named "<name> (agent)" and returns its id: the original stays as it is. Returns the id, the kind and a syntax check.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...idProp, name: { type: 'string' }, source: { type: 'string' } }, required: ['source'] },
        async run(params, env, session) {
            const source = str(params.source, 'source');
            const name = typeof params.name === 'string' && params.name !== '' ? params.name : undefined;
            const old = params.id === undefined ? undefined : scriptOf(env, params.id);
            const inPlace = !old || (canEdit(old, session) && env.scripts.draft(old.id) === undefined);
            const script: SavedScript = inPlace
                ? { id: old?.id ?? crypto.randomUUID(), name: name ?? old?.name ?? 'Untitled script', source }
                : { id: crypto.randomUUID(), name: name ?? `${old.name} (agent)`, source };
            // An update keeps the script's owner, so a script from before sessions stays shared.
            env.scripts.save(script, 'agent', inPlace && old ? old.owner : session);
            let syntax: { ok: true } | { ok: false; message: string; line?: number };
            try {
                compileScript(source);
                syntax = { ok: true };
            } catch (e) {
                if (!(e instanceof ScriptError)) throw e;
                syntax = { ok: false, message: e.message, ...(e.line ? { line: e.line } : {}) };
            }
            return { id: script.id, kind: kindOf(source), syntax };
        },
    },
    {
        name: 'save_preset',
        description:
            'Save a named preset of a strategy for the Backtest panel\'s preset menu, where the user applies it in one click. inputs are the script\'s input values by key; properties, if given, are strategy property values (order_size, order_size_type, leverage...) applied with it. score optionally records the run it came from: {symbol, timeframe, netPct, profitFactor, drawdownPct, trades}, with netPct and drawdownPct in percent of the starting capital (12.5 for 12.5 %). A preset of the same name on that strategy is replaced.',
        mutates: true,
        inputSchema: {
            type: 'object',
            properties: { ...idProp, name: { type: 'string' }, inputs: { type: 'object' }, properties: { type: 'object' }, score: { type: 'object' } },
            required: ['id', 'name', 'inputs'],
        },
        async run(params, env) {
            const s = scriptOf(env, params.id);
            if (!isStrategy(s.source)) throw new Error(`${s.name} is not a strategy`);
            const name = str(typeof params.name === 'string' ? params.name.trim() : params.name, 'name');
            const values = (v: unknown, key: string): Values => {
                if (typeof v !== 'object' || v === null || Array.isArray(v)) throw new Error(`${key} must be an object`);
                for (const [k, x] of Object.entries(v)) {
                    if (!(typeof x === 'string' || typeof x === 'boolean' || (typeof x === 'number' && Number.isFinite(x)))) throw new Error(`${key}.${k} must be a string, number or boolean`);
                }
                return v as Values;
            };
            const inputs = values(params.inputs, 'inputs');
            const props = params.properties === undefined ? undefined : values(params.properties, 'properties');
            const score = params.score === undefined ? undefined : (params.score as PresetScore);
            const saved = savePreset(s.id, { name, inputs, ...(props ? { props } : {}), ...(score ? { score } : {}) });
            return { strategy: s.id, preset: saved.id, name: saved.name };
        },
    },
    {
        name: 'delete_preset',
        description: 'Delete a strategy\'s preset by name. Returns the names of its presets left.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...idProp, name: { type: 'string' } }, required: ['id', 'name'] },
        async run(params, env) {
            const s = scriptOf(env, params.id);
            const name = str(params.name, 'name');
            const found = listPresets(s.id).find((p) => p.name === name);
            if (!found) throw new Error(`${s.name} has no preset "${name}"; its presets: ${listPresets(s.id).map((p) => p.name).join(', ') || 'none'}`);
            deletePreset(s.id, found.id);
            return { removed: name, left: listPresets(s.id).map((p) => p.name) };
        },
    },
    {
        name: 'delete_script',
        description: 'Delete a saved script. Only scripts this connection may edit (mine in list_scripts) can be deleted.',
        mutates: true,
        inputSchema: { type: 'object', properties: idProp, required: ['id'] },
        async run(params, env, session) {
            const s = scriptOf(env, params.id);
            if (s.author !== 'agent') throw new Error('only scripts an agent wrote can be deleted');
            if (!canEdit(s, session)) throw new Error('another agent wrote this script; it cannot be deleted');
            if (env.scripts.draft(s.id) !== undefined) throw new Error('the user is editing this script; it cannot be deleted');
            env.scripts.remove(s.id);
            return { removed: s.id };
        },
    },
    {
        name: 'run_script',
        description: `Add a saved script to a chart, or run its saved code where it already is. Makes the target cell the active one first. A strategy is not added to a chart: its card goes on the Strategies canvas instead and \`strategies\` is true; the user links it to a chart there to trade it. Returns the run's error (or null), the time it took in ms, and the script's indicator summary from the chart.`,
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, ...idProp }, required: ['id'] },
        async run(params, env) {
            const script = scriptOf(env, params.id);
            const { tab, cell, workspace, chart } = resolveTarget(env, params);
            workspace.setActiveCell(cell);
            const t0 = performance.now();
            const { error, strategies } = await runOnChart(workspace.context(), script);
            const ms = Math.round(performance.now() - t0);
            const line = error instanceof ScriptError ? error.line : undefined;
            const indicator = chart.inspect().indicators.find((i) => i.id === scriptIndicatorId(script.id)) ?? null;
            return { tab, cell, error: error ? { message: error.message, ...(line ? { line } : {}) } : null, ms, indicator, ...(strategies ? { strategies } : {}) };
        },
    },
];
