import { compileScript, ScriptError } from '../indicators/script/runtime';
import { runOnChart } from '../shell/script-library';
import { isStrategy, scriptIndicatorId, type SavedScript } from '../shell/script-store';
import { resolveTarget, TARGET_PROPS } from './target';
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

export const scriptTools: AgentTool[] = [
    {
        name: 'list_scripts',
        description: 'List the saved scripts: id, name, kind (indicator or strategy), author (user or agent) and when each was last saved.',
        inputSchema: { type: 'object', properties: {} },
        async run(_params, env) {
            return env.scripts.list().map((s) => ({ id: s.id, name: s.name, kind: kindOf(s.source), author: s.author ?? 'user', updatedAt: s.updatedAt }));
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
            'Save a script. Without id, creates a new one. With the id of a script an agent wrote, updates it. With the id of a script the user wrote (or one the user has an unsaved draft of), saves a copy named "<name> (agent)" and returns its id: the original stays as it is. Returns the id, the kind and a syntax check.',
        mutates: true,
        inputSchema: { type: 'object', properties: { ...idProp, name: { type: 'string' }, source: { type: 'string' } }, required: ['source'] },
        async run(params, env) {
            const source = str(params.source, 'source');
            const name = typeof params.name === 'string' && params.name !== '' ? params.name : undefined;
            const old = params.id === undefined ? undefined : scriptOf(env, params.id);
            const inPlace = !old || (old.author === 'agent' && env.scripts.draft(old.id) === undefined);
            const script: SavedScript = inPlace
                ? { id: old?.id ?? crypto.randomUUID(), name: name ?? old?.name ?? 'Untitled script', source }
                : { id: crypto.randomUUID(), name: name ?? `${old.name} (agent)`, source };
            env.scripts.save(script, 'agent');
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
        name: 'delete_script',
        description: 'Delete a saved script. Only scripts an agent wrote can be deleted.',
        mutates: true,
        inputSchema: { type: 'object', properties: idProp, required: ['id'] },
        async run(params, env) {
            const s = scriptOf(env, params.id);
            if (s.author !== 'agent') throw new Error('only scripts an agent wrote can be deleted');
            if (env.scripts.draft(s.id) !== undefined) throw new Error('the user is editing this script; it cannot be deleted');
            env.scripts.remove(s.id);
            return { removed: s.id };
        },
    },
    {
        name: 'run_script',
        description: `Add a saved script to a chart, or run its saved code where it already is. Makes the target cell the active one first. A strategy added to a chart of the main window trades live, so the user is asked to confirm first; \`cancelled\` is true when they declined and nothing was added. Returns the run's error (or null), the time it took in ms, and the script's indicator summary from the chart.`,
        mutates: true,
        inputSchema: { type: 'object', properties: { ...TARGET_PROPS, ...idProp }, required: ['id'] },
        async run(params, env) {
            const script = scriptOf(env, params.id);
            const { tab, cell, workspace, chart } = resolveTarget(env, params);
            workspace.setActiveCell(cell);
            const t0 = performance.now();
            const { error, cancelled } = await runOnChart(workspace.context(), script);
            const ms = Math.round(performance.now() - t0);
            const line = error instanceof ScriptError ? error.line : undefined;
            const indicator = chart.inspect().indicators.find((i) => i.id === scriptIndicatorId(script.id)) ?? null;
            return { tab, cell, error: error ? { message: error.message, ...(line ? { line } : {}) } : null, ms, indicator, ...(cancelled ? { cancelled } : {}) };
        },
    },
];
